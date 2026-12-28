use crate::ai::orchestrator::{RoutingDecision, TaskKind, classify_task, plan_route_order};
use crate::ai::providers::{InferenceRequest, custom_base_url, stream_provider_response};
use crate::ai::sanitizer::{AnswerPrefix, FinalAnswer, StreamSanitizer};
use crate::ai::usage;
use crate::config::secrets::{load_api_key, redact_sensitive_tokens};
use crate::config::settings::{LlmProviderId, ProviderRoute};
use serde::Serialize;
use std::time::{Duration, Instant};

const WEB_RESEARCH_BUDGET: Duration = Duration::from_secs(18);
const PROVIDER_RESPONSE_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamDelta {
    pub request_id: String,
    pub kind: &'static str,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub text: Option<String>,
    pub error: Option<String>,
    pub latency_ms: Option<u64>,
}

pub(crate) fn provider_name(id: LlmProviderId) -> &'static str {
    match id {
        LlmProviderId::Gemini => "gemini",
        LlmProviderId::Groq => "groq",
        LlmProviderId::Openrouter => "openrouter",
        LlmProviderId::Openai => "openai",
        LlmProviderId::Anthropic => "anthropic",
        LlmProviderId::Ollama => "ollama",
        LlmProviderId::Custom => "custom",
    }
}

fn provider_label(id: LlmProviderId) -> &'static str {
    match id {
        LlmProviderId::Gemini => "Gemini",
        LlmProviderId::Groq => "Groq",
        LlmProviderId::Openrouter => "OpenRouter",
        LlmProviderId::Openai => "OpenAI",
        LlmProviderId::Anthropic => "Anthropic",
        LlmProviderId::Ollama => "Ollama",
        LlmProviderId::Custom => "Custom",
    }
}

/// True when the route has what it needs to run: a stored key for a cloud provider, or a real
/// Base URL for Custom (never the placeholder). Ollama needs nothing.
fn route_is_usable<F>(route: &ProviderRoute, has_key: &F) -> bool
where
    F: Fn(LlmProviderId) -> bool,
{
    match route.provider {
        LlmProviderId::Ollama => true,
        LlmProviderId::Custom => custom_base_url(route.base_url.as_deref()).is_some(),
        other => has_key(other),
    }
}

/// Only routes explicitly enabled by the user may receive request data.
pub fn select_candidate_routes_with<F>(routes: &[ProviderRoute], has_key: F) -> Vec<ProviderRoute>
where
    F: Fn(LlmProviderId) -> bool,
{
    let mut active = Vec::new();
    for route in routes
        .iter()
        .filter(|r| r.enabled && route_is_usable(r, &has_key))
    {
        if !active.iter().any(|other: &ProviderRoute| {
            other.provider == route.provider
                && other.model == route.model
                && other.base_url == route.base_url
        }) {
            active.push(route.clone());
        }
    }
    active
}

pub fn ai_routes_readiness_error_with<F>(routes: &[ProviderRoute], has_key: F) -> Option<String>
where
    F: Fn(LlmProviderId) -> bool,
{
    if !routes.iter().any(|route| route.enabled) {
        return Some(
            "No AI provider enabled. Enable a model in Settings -> AI Models.".to_string(),
        );
    }
    if routes
        .iter()
        .any(|route| route.enabled && route_is_usable(route, &has_key))
    {
        return None;
    }
    let primary_route = routes.iter().find(|r| r.enabled).unwrap_or(&routes[0]);
    let primary = provider_label(primary_route.provider);
    Some(format!(
        "AI API key not set ({primary}). Open Settings -> AI Models to add a key or enable Ollama."
    ))
}

/// Returns an actionable setup error when no enabled route can run.
pub fn ai_routes_readiness_error(routes: &[ProviderRoute]) -> Option<String> {
    ai_routes_readiness_error_with(routes, |p| load_api_key(provider_name(p)).is_some())
}

/// Runs streaming inference across enabled routes in priority order with pre-token failover.
pub async fn run_with_failover<F>(
    client: &reqwest::Client,
    routes: &[ProviderRoute],
    request_id: &str,
    req: &InferenceRequest,
    groq_reasoning_enabled: bool,
    mut emit: F,
) -> Result<(), String>
where
    F: FnMut(StreamDelta),
{
    let mut raw_candidates =
        select_candidate_routes_with(routes, |p| load_api_key(provider_name(p)).is_some());
    if raw_candidates.is_empty() {
        return Err("No AI providers configured".to_string());
    }
    let (mut task, modality) = classify_task(&req.user_prompt, !req.images_jpeg.is_empty());
    if req.mcq && req.images_jpeg.is_empty() {
        task = TaskKind::FastText;
    }
    if groq_reasoning_enabled
        && task == TaskKind::ComplexReasoning
        && let Some(groq) = raw_candidates.iter().find(|route| {
            route.provider == LlmProviderId::Groq
                && matches!(
                    route.model.as_str(),
                    "qwen/qwen3.8-27b" | "openai/gpt-oss-20b"
                )
        })
        && !raw_candidates.iter().any(|route| {
            route.provider == LlmProviderId::Groq && route.model == "openai/gpt-oss-120b"
        })
    {
        raw_candidates.push(ProviderRoute {
            model: "openai/gpt-oss-120b".into(),
            ..groq.clone()
        });
    }
    let (candidates, mut selection_reason) =
        plan_route_order(task, modality, raw_candidates, false)?;
    let candidates = screenshot_route_order(candidates, req.screenshot_set, req.images_jpeg.len())?;
    if req.screenshot_set
        && candidates
            .first()
            .is_some_and(|route| route.provider == LlmProviderId::Groq)
    {
        selection_reason =
            "Selected Groq vision for a screenshot set within its image limit".into();
    }
    let ungrounded_request = req.web_search.then(|| InferenceRequest {
        web_search: false,
        ..req.clone()
    });
    let mut attempts = Vec::new();
    if req.web_search {
        if let Some(route) = candidates
            .iter()
            .find(|route| route.provider == LlmProviderId::Groq)
        {
            attempts.push((
                ProviderRoute {
                    model: crate::ai::providers::GROQ_RESEARCH_MODEL.into(),
                    ..route.clone()
                },
                req,
            ));
        }
        attempts.extend(
            candidates
                .iter()
                .filter(|route| route.provider == LlmProviderId::Gemini)
                .map(|route| (route.clone(), req)),
        );
        if !attempts.is_empty() {
            selection_reason =
                "Web research requested; try an enabled provider's web search tool".into();
        }
    }
    let plain_request = ungrounded_request.as_ref().unwrap_or(req);
    attempts.extend(candidates.into_iter().map(|route| (route, plain_request)));
    let candidate_count = attempts.len();
    let research_deadline = Instant::now() + WEB_RESEARCH_BUDGET;

    let mut errors = Vec::new();

    for (attempt_idx, (route, attempt_request)) in attempts.into_iter().enumerate() {
        let p_name = provider_name(route.provider);
        if usage::is_in_cooldown(p_name) {
            errors.push(format!(
                "{p_name}: temporarily skipped after an earlier provider failure"
            ));
            continue;
        }
        let key = load_api_key(p_name);
        if key.is_none()
            && route.provider != LlmProviderId::Ollama
            && route.provider != LlmProviderId::Custom
        {
            errors.push(format!("{p_name}: no API key stored"));
            continue;
        }

        let timeout = if attempt_request.web_search {
            research_deadline.saturating_duration_since(Instant::now())
        } else {
            PROVIDER_RESPONSE_TIMEOUT
        };
        if timeout.is_zero() {
            errors.push(format!("{p_name}: web research time budget reached"));
            continue;
        }

        usage::record_routing_decision(RoutingDecision {
            task,
            modality,
            selected_provider: p_name.to_string(),
            selected_model: route.model.clone(),
            selection_reason: if attempt_idx == 0 {
                selection_reason.clone()
            } else {
                format!("Trying enabled fallback {p_name} after an unavailable route")
            },
            fallback_used: attempt_idx > 0,
            candidate_count,
        });
        let started = Instant::now();
        usage::record_request(p_name);
        let mut sanitizer = StreamSanitizer::default();
        let mut final_answer = FinalAnswer::default();
        let mut answer_prefix = AnswerPrefix::new(req.mcq);
        let mut emitted_any = false;
        let mut first_token_ms: Option<u64> = None;

        emit(StreamDelta {
            request_id: request_id.to_string(),
            kind: "start",
            provider: Some(p_name.to_string()),
            model: Some(route.model.clone()),
            text: None,
            error: None,
            latency_ms: None,
        });

        let result = tokio::time::timeout(
            timeout,
            stream_provider_response(
                client,
                route.provider,
                &route.model,
                route.base_url.as_deref(),
                key.as_deref(),
                attempt_request,
                |raw| {
                    let clean = answer_prefix.push(final_answer.push(sanitizer.push(raw)));
                    if !clean.is_empty() {
                        emitted_any = true;
                        if first_token_ms.is_none() {
                            first_token_ms = Some(started.elapsed().as_millis() as u64);
                        }
                        emit(StreamDelta {
                            request_id: request_id.to_string(),
                            kind: "chunk",
                            provider: Some(p_name.to_string()),
                            model: Some(route.model.clone()),
                            text: Some(clean),
                            error: None,
                            latency_ms: first_token_ms,
                        });
                    }
                },
            ),
        )
        .await
        .unwrap_or_else(|_| Err(format!("{p_name} response timed out")));

        match result {
            Ok(()) => {
                let mut tail = answer_prefix.push(final_answer.push(sanitizer.flush()));
                tail.push_str(&answer_prefix.push(final_answer.flush()));
                tail.push_str(&answer_prefix.flush());
                if !emitted_any && tail.trim().is_empty() {
                    let error = "The model did not return a final answer";
                    usage::record_failure(p_name, error, false);
                    errors.push(format!("{p_name}: {error}"));
                    continue;
                }
                if req.web_search && !attempt_request.web_search {
                    tail.push_str("\n\n*Web verification unavailable for this answer.*");
                }
                if !tail.is_empty() {
                    emit(StreamDelta {
                        request_id: request_id.to_string(),
                        kind: "chunk",
                        provider: Some(p_name.to_string()),
                        model: Some(route.model.clone()),
                        text: Some(tail),
                        error: None,
                        latency_ms: Some(
                            first_token_ms.unwrap_or_else(|| started.elapsed().as_millis() as u64),
                        ),
                    });
                }
                let elapsed =
                    first_token_ms.unwrap_or_else(|| started.elapsed().as_millis() as u64);
                usage::record_success(p_name, elapsed);
                emit(StreamDelta {
                    request_id: request_id.to_string(),
                    kind: "done",
                    provider: Some(p_name.to_string()),
                    model: Some(route.model.clone()),
                    text: None,
                    error: None,
                    latency_ms: Some(elapsed),
                });
                return Ok(());
            }
            Err(err) => {
                let safe_err = redact_sensitive_tokens(&err);
                let rate_limited =
                    !attempt_request.web_search && usage::is_rate_limit_error(&safe_err);
                usage::record_failure(p_name, &safe_err, rate_limited);
                if emitted_any {
                    emit(StreamDelta {
                        request_id: request_id.to_string(),
                        kind: "error",
                        provider: Some(p_name.to_string()),
                        model: Some(route.model.clone()),
                        text: None,
                        error: Some(safe_err.clone()),
                        latency_ms: first_token_ms,
                    });
                    return Err(safe_err);
                }
                errors.push(format!("{p_name}: {safe_err}"));
            }
        }
    }

    let combined = format!("All AI routes failed: {}", errors.join(" | "));
    emit(StreamDelta {
        request_id: request_id.to_string(),
        kind: "error",
        provider: None,
        model: None,
        text: None,
        error: Some(combined.clone()),
        latency_ms: None,
    });
    Err(combined)
}

fn screenshot_route_order(
    mut routes: Vec<ProviderRoute>,
    screenshot_set: bool,
    image_count: usize,
) -> Result<Vec<ProviderRoute>, String> {
    if !screenshot_set {
        return Ok(routes);
    }
    let is_groq_qwen = |route: &ProviderRoute| {
        route.provider == LlmProviderId::Groq && route.model == "qwen/qwen3.8-27b"
    };
    if image_count > 3 {
        routes.retain(|route| !is_groq_qwen(route));
        if routes.is_empty() {
            return Err("Groq Qwen supports up to three images per request. Enable Gemini vision to send this complete screenshot set.".into());
        }
    } else if let Some(index) = routes.iter().position(is_groq_qwen) {
        let groq = routes.remove(index);
        routes.insert(0, groq);
    }
    Ok(routes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_routing_prefers_groq_only_when_all_images_fit() {
        let gemini = ProviderRoute {
            model: "gemini-3.5-flash-lite".into(),
            ..route(LlmProviderId::Gemini, None, true)
        };
        let groq = ProviderRoute {
            model: "qwen/qwen3.8-27b".into(),
            ..route(LlmProviderId::Groq, None, true)
        };
        let routes = vec![gemini, groq.clone()];
        assert_eq!(
            screenshot_route_order(routes.clone(), true, 3).unwrap()[0].provider,
            LlmProviderId::Groq
        );
        let large = screenshot_route_order(routes.clone(), true, 4).unwrap();
        assert_eq!(large.len(), 1);
        assert_eq!(large[0].provider, LlmProviderId::Gemini);
        assert!(screenshot_route_order(vec![groq], true, 4).is_err());
        assert_eq!(
            screenshot_route_order(routes, false, 1).unwrap()[0].provider,
            LlmProviderId::Gemini
        );
    }

    fn route(provider: LlmProviderId, base_url: Option<&str>, enabled: bool) -> ProviderRoute {
        ProviderRoute {
            provider,
            model: "model".to_string(),
            base_url: base_url.map(str::to_string),
            enabled,
        }
    }

    #[test]
    fn select_candidate_routes_uses_only_active_routes_that_can_run() {
        let routes = vec![
            route(LlmProviderId::Gemini, None, false),
            route(LlmProviderId::Groq, None, true),
        ];
        // Both keys stored: the inactive Gemini route must not get the prompt.
        let picked = select_candidate_routes_with(&routes, |_| true);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].provider, LlmProviderId::Groq);
    }

    #[test]
    fn disabled_route_is_not_a_fallback_even_with_a_stored_key() {
        let routes = vec![
            route(LlmProviderId::Gemini, None, false),
            route(LlmProviderId::Groq, None, true),
        ];
        let picked = select_candidate_routes_with(&routes, |p| p == LlmProviderId::Gemini);
        assert!(picked.is_empty());
    }

    #[test]
    fn inactive_or_placeholder_local_routes_never_get_prompts() {
        let defaults = crate::config::settings::AppSettings::default().routes;
        let mut all_off = defaults.clone();
        for r in &mut all_off {
            r.enabled = false;
        }
        // No route active and no key: nothing may run (before, every route was tried,
        // including the Custom placeholder https://api.example.com/v1).
        assert!(select_candidate_routes_with(&all_off, |_| false).is_empty());
        let picked = select_candidate_routes_with(&all_off, |p| p == LlmProviderId::Openai);
        assert!(picked.is_empty());

        // An active Custom route with the placeholder or an empty URL is skipped.
        let routes = vec![
            route(
                LlmProviderId::Custom,
                Some("https://api.example.com/v1"),
                true,
            ),
            route(LlmProviderId::Custom, Some("  "), true),
            route(LlmProviderId::Custom, None, true),
            route(LlmProviderId::Gemini, None, true),
        ];
        let picked = select_candidate_routes_with(&routes, |_| true);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].provider, LlmProviderId::Gemini);

        // A real Custom URL and an active Ollama route run without a key.
        let routes = vec![
            route(LlmProviderId::Custom, Some("https://llm.internal/v1"), true),
            route(LlmProviderId::Ollama, Some("http://127.0.0.1:11434"), true),
        ];
        assert_eq!(select_candidate_routes_with(&routes, |_| false).len(), 2);
    }

    #[test]
    fn readiness_error_allows_ollama_without_key() {
        let routes = vec![ProviderRoute {
            provider: LlmProviderId::Ollama,
            model: "qwen2.5-coder:7b".to_string(),
            base_url: Some("http://127.0.0.1:11434".to_string()),
            enabled: true,
        }];
        assert_eq!(ai_routes_readiness_error_with(&routes, |_| false), None);
    }

    #[test]
    fn readiness_requires_credentials_for_an_enabled_route() {
        let routes = vec![
            ProviderRoute {
                provider: LlmProviderId::Gemini,
                model: "gemini-2.5-flash".to_string(),
                base_url: None,
                enabled: false,
            },
            ProviderRoute {
                provider: LlmProviderId::Groq,
                model: "llama-3.3-70b-versatile".to_string(),
                base_url: None,
                enabled: true,
            },
        ];
        assert!(ai_routes_readiness_error_with(&routes, |p| p == LlmProviderId::Gemini).is_some());
    }

    #[test]
    fn readiness_error_flags_placeholder_custom_route() {
        let routes = vec![ProviderRoute {
            provider: LlmProviderId::Custom,
            model: "llama-3.3-70b-instruct".to_string(),
            base_url: Some("https://api.example.com/v1".to_string()),
            enabled: true,
        }];
        let err = ai_routes_readiness_error_with(&routes, |_| false)
            .expect("missing endpoint/key should fail");
        assert!(err.contains("Custom"));

        // Storing a custom key while leaving placeholder URL should still be flagged.
        let err_with_key = ai_routes_readiness_error_with(&routes, |p| p == LlmProviderId::Custom)
            .expect("placeholder custom URL should fail even with key");
        assert!(err_with_key.contains("Custom"));
    }

    #[test]
    fn select_candidate_routes_with_does_not_duplicate_when_all_disabled() {
        let routes = vec![ProviderRoute {
            provider: LlmProviderId::Gemini,
            model: "gemini-2.5-flash".to_string(),
            base_url: None,
            enabled: false,
        }];
        let picked = select_candidate_routes_with(&routes, |p| p == LlmProviderId::Gemini);
        assert!(picked.is_empty());
    }

    #[test]
    fn plan_excludes_text_only_models_for_images() {
        let routes = vec![
            ProviderRoute {
                provider: LlmProviderId::Groq,
                model: "openai/gpt-oss-20b".to_string(),
                base_url: None,
                enabled: true,
            },
            ProviderRoute {
                provider: LlmProviderId::Gemini,
                model: "gemini-3.5-flash-lite".to_string(),
                base_url: None,
                enabled: true,
            },
        ];
        use crate::ai::orchestrator::{Modality, TaskKind};
        let (ordered, _) =
            plan_route_order(TaskKind::Vision, Modality::Image, routes, false).unwrap();
        assert_eq!(ordered[0].provider, LlmProviderId::Gemini);
        assert_eq!(ordered.len(), 1);
    }
}
