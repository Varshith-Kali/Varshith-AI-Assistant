//! Hybrid Gemini + Groq AI orchestration engine for OpenCluely V2.
//!
//! Responsibilities:
//! - Model catalog with documented modalities and historical samples.
//! - Local task and modality classification without an extra LLM call.
//! - Modality-aware fallback across enabled routes.
//! - Transparent `RoutingDecision` records for the Provider Dashboard.

use crate::ai::router::provider_name;
use crate::ai::usage;
use crate::config::settings::{LlmProviderId, ProviderRoute};
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Vision,
    Multimodal,
    ComplexReasoning,
    FastText,
    BackgroundSummary,
    AudioTranscription,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Modality {
    Text,
    Image,
    TextAndImage,
    Audio,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QuotaSource {
    ProviderReported,
    LocallyEstimated,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSpec {
    pub provider: LlmProviderId,
    pub model_id: &'static str,
    pub display_name: &'static str,
    pub free_tier_verified: bool,
    pub paid_only: bool,
    pub available_for_new_accounts: bool,
    pub supports_vision: bool,
    pub supports_audio: bool,
    pub supports_streaming: bool,
    pub context_window: u32,
    pub measured_ttft_ms: Option<u64>,
    pub quota_source: QuotaSource,
    pub rate_limit_note: &'static str,
    pub primary_use: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingDecision {
    pub task: TaskKind,
    pub modality: Modality,
    pub selected_provider: String,
    pub selected_model: String,
    pub selection_reason: String,
    pub fallback_used: bool,
    pub candidate_count: usize,
}

/// Model catalog. Account permissions and current quotas are checked separately.
pub fn verified_model_registry() -> Vec<ModelSpec> {
    MODEL_REGISTRY.to_vec()
}

const MODEL_REGISTRY: &[ModelSpec] = &[
    ModelSpec {
        provider: LlmProviderId::Groq,
        model_id: "qwen/qwen3.8-27b",
        display_name: "Qwen 3.8 27B (Groq)",
        free_tier_verified: true,
        paid_only: false,
        available_for_new_accounts: true,
        supports_vision: true,
        supports_audio: false,
        supports_streaming: true,
        context_window: 131_072,
        measured_ttft_ms: Some(204),
        quota_source: QuotaSource::ProviderReported,
        rate_limit_note: "100 RPD / 8,000 TPM (x-ratelimit headers)",
        primary_use: "Fastest text, coding & multimodal fallback",
    },
    ModelSpec {
        provider: LlmProviderId::Groq,
        model_id: "openai/gpt-oss-120b",
        display_name: "OpenAI GPT-OSS 120B (Groq)",
        free_tier_verified: true,
        paid_only: false,
        available_for_new_accounts: true,
        supports_vision: false,
        supports_audio: false,
        supports_streaming: true,
        context_window: 131_072,
        measured_ttft_ms: Some(436),
        quota_source: QuotaSource::ProviderReported,
        rate_limit_note: "100 RPD / 8,000 TPM (x-ratelimit headers)",
        primary_use: "Deep technical reasoning, cybersecurity & architecture",
    },
    ModelSpec {
        provider: LlmProviderId::Groq,
        model_id: "openai/gpt-oss-20b",
        display_name: "OpenAI GPT-OSS 20B (Groq)",
        free_tier_verified: true,
        paid_only: false,
        available_for_new_accounts: true,
        supports_vision: false,
        supports_audio: false,
        supports_streaming: true,
        context_window: 131_072,
        measured_ttft_ms: None,
        quota_source: QuotaSource::ProviderReported,
        rate_limit_note: "100 RPD / 8,000 TPM (uses thinking tokens before output)",
        primary_use: "Optional lightweight text reasoning (with >=300 max tokens)",
    },
    ModelSpec {
        provider: LlmProviderId::Groq,
        model_id: "whisper-large-v3-turbo",
        display_name: "Whisper Large V3 Turbo (Groq)",
        free_tier_verified: true,
        paid_only: false,
        available_for_new_accounts: true,
        supports_vision: false,
        supports_audio: true,
        supports_streaming: false,
        context_window: 448,
        measured_ttft_ms: None,
        quota_source: QuotaSource::Unknown,
        rate_limit_note: "Free-tier audio-second caps apply",
        primary_use: "Primary cloud speech-to-text transcription",
    },
    ModelSpec {
        provider: LlmProviderId::Groq,
        model_id: "whisper-large-v3",
        display_name: "Whisper Large V3 (Groq)",
        free_tier_verified: true,
        paid_only: false,
        available_for_new_accounts: true,
        supports_vision: false,
        supports_audio: true,
        supports_streaming: false,
        context_window: 448,
        measured_ttft_ms: None,
        quota_source: QuotaSource::Unknown,
        rate_limit_note: "Free-tier audio-second caps apply",
        primary_use: "Fallback cloud speech-to-text transcription",
    },
    ModelSpec {
        provider: LlmProviderId::Gemini,
        model_id: "gemini-3.1-flash-lite",
        display_name: "Gemini 3.1 Flash-Lite",
        free_tier_verified: true,
        paid_only: false,
        available_for_new_accounts: true,
        supports_vision: true,
        supports_audio: true,
        supports_streaming: true,
        context_window: 1_048_576,
        measured_ttft_ms: Some(997),
        quota_source: QuotaSource::LocallyEstimated,
        rate_limit_note: "Free-tier RPM/TPM/RPD enforced per AI Studio project",
        primary_use: "Reliable multimodal, vision & text fallback",
    },
    ModelSpec {
        provider: LlmProviderId::Gemini,
        model_id: "gemini-3.5-flash-lite",
        display_name: "Gemini 3.5 Flash-Lite",
        free_tier_verified: true,
        paid_only: false,
        available_for_new_accounts: true,
        supports_vision: true,
        supports_audio: true,
        supports_streaming: true,
        context_window: 1_048_576,
        measured_ttft_ms: Some(1148),
        quota_source: QuotaSource::LocallyEstimated,
        rate_limit_note: "Free-tier RPM/TPM/RPD; measured vision 2,447 ms",
        primary_use: "Fastest measured screenshot/image understanding",
    },
    ModelSpec {
        provider: LlmProviderId::Gemini,
        model_id: "gemini-2.5-flash",
        display_name: "Gemini 2.5 Flash (Retired for New Users)",
        free_tier_verified: false,
        paid_only: false,
        available_for_new_accounts: false,
        supports_vision: true,
        supports_audio: true,
        supports_streaming: true,
        context_window: 1_048_576,
        measured_ttft_ms: None,
        quota_source: QuotaSource::Unknown,
        rate_limit_note: "HTTP 404 observed live Dec 2026 on new AI Studio accounts",
        primary_use: "Deprecated; saved defaults migrate to gemini-3.5-flash-lite",
    },
];

/// Classifies the current request locally for provider routing.
pub fn classify_task(prompt: &str, has_image: bool) -> (TaskKind, Modality) {
    let trimmed = prompt.trim();
    if has_image {
        if trimmed.len() <= 24 {
            return (TaskKind::Vision, Modality::Image);
        }
        return (TaskKind::Multimodal, Modality::TextAndImage);
    }

    if crate::skills::loader::looks_like_mcq(trimmed) {
        return (TaskKind::FastText, Modality::Text);
    }

    let lower = trimmed.to_ascii_lowercase();
    let is_summary = lower.starts_with("summarize")
        || lower.contains("tldr")
        || lower.contains("tl;dr")
        || lower.contains("in short")
        || lower.contains("brief summary");
    if is_summary && trimmed.len() < 280 {
        return (TaskKind::BackgroundSummary, Modality::Text);
    }

    const REASONING_SIGNALS: &[&str] = &[
        "architect",
        "threat model",
        "stride",
        "mitre",
        "debug",
        "algorithm",
        "complexity",
        "optimize",
        "compare",
        "trade-off",
        "tradeoff",
        "system design",
        "vulnerability",
        "security",
        "prompt injection",
        "sql",
        "interview",
        "explain why",
        "prove",
        "```",
    ];
    let has_reasoning_signal = REASONING_SIGNALS.iter().any(|kw| lower.contains(kw));
    if trimmed.len() > 260
        || has_reasoning_signal
        || crate::skills::loader::looks_like_coding(trimmed)
    {
        return (TaskKind::ComplexReasoning, Modality::Text);
    }

    (TaskKind::FastText, Modality::Text)
}

pub fn lookup_model(provider: LlmProviderId, model_id: &str) -> Option<&'static ModelSpec> {
    MODEL_REGISTRY
        .iter()
        .find(|m| m.provider == provider && m.model_id == model_id)
}

pub fn is_route_vision_capable(route: &ProviderRoute) -> bool {
    if let Some(spec) = lookup_model(route.provider, &route.model) {
        return spec.supports_vision && spec.available_for_new_accounts;
    }
    let model_l = route.model.to_ascii_lowercase();
    match route.provider {
        LlmProviderId::Gemini | LlmProviderId::Anthropic | LlmProviderId::Openai => true,
        LlmProviderId::Groq => model_l.contains("qwen3.8") || model_l.contains("vision"),
        LlmProviderId::Openrouter | LlmProviderId::Ollama | LlmProviderId::Custom => {
            !model_l.contains("gpt-oss")
        }
    }
}

/// Orders usable candidate routes by task suitability, modality safety, availability, and 429
/// cooldown state. Strictly refuses paid-only registry models unless `allow_paid` is true.
/// For image requests, text-only routes are **filtered out** rather than silently losing vision.
pub fn plan_route_order(
    task: TaskKind,
    modality: Modality,
    candidates: Vec<ProviderRoute>,
    allow_paid: bool,
) -> Result<(Vec<ProviderRoute>, String), String> {
    let needs_vision = matches!(modality, Modality::Image | Modality::TextAndImage);

    let mut filtered: Vec<ProviderRoute> = candidates
        .into_iter()
        .filter(|r| {
            if !super::model_list::is_chat_model(&r.model) {
                return false;
            }
            if let Some(spec) = lookup_model(r.provider, &r.model) {
                if !spec.available_for_new_accounts || !spec.supports_streaming {
                    return false;
                }
                if spec.paid_only && !allow_paid {
                    return false;
                }
            }
            !needs_vision || is_route_vision_capable(r)
        })
        .collect();

    if filtered.is_empty() {
        return Err(if needs_vision {
            "Vision inference unavailable: no vision-capable route is enabled (enable Gemini gemini-3.1-flash-lite or gemini-3.5-flash-lite).".to_string()
        } else {
            "No eligible free-tier AI routes are available for this request.".to_string()
        });
    }

    filtered.sort_by_key(|r| {
        let cooldown = u8::from(usage::is_in_cooldown(provider_name(r.provider)));
        let task_rank: u8 = match task {
            TaskKind::Vision | TaskKind::Multimodal => match (r.provider, r.model.as_str()) {
                (LlmProviderId::Gemini, "gemini-3.5-flash-lite") => 0,
                (LlmProviderId::Gemini, "gemini-3.1-flash-lite") => 1,
                (LlmProviderId::Gemini, _) => 2,
                (LlmProviderId::Groq, "qwen/qwen3.8-27b") => 3,
                _ => 4,
            },
            TaskKind::ComplexReasoning => match (r.provider, r.model.as_str()) {
                (LlmProviderId::Groq, "openai/gpt-oss-120b") => 0,
                (LlmProviderId::Groq, "qwen/qwen3.8-27b") => 1,
                (LlmProviderId::Gemini, "gemini-3.1-flash-lite") => 2,
                (LlmProviderId::Gemini, "gemini-3.5-flash-lite") => 3,
                _ => 4,
            },
            TaskKind::FastText | TaskKind::BackgroundSummary => {
                match (r.provider, r.model.as_str()) {
                    (LlmProviderId::Groq, "qwen/qwen3.8-27b") => 0,
                    (LlmProviderId::Gemini, "gemini-3.1-flash-lite") => 1,
                    (LlmProviderId::Gemini, "gemini-3.5-flash-lite") => 2,
                    (LlmProviderId::Groq, "openai/gpt-oss-120b") => 3,
                    _ => 4,
                }
            }
            TaskKind::AudioTranscription => 0,
        };
        (cooldown, task_rank)
    });

    let top = &filtered[0];
    let reason = match task {
        TaskKind::Vision | TaskKind::Multimodal => {
            format!(
                "Selected vision-capable {} ({}) for image input",
                provider_name(top.provider),
                top.model
            )
        }
        TaskKind::ComplexReasoning => {
            format!(
                "Selected reasoning route {} ({})",
                provider_name(top.provider),
                top.model
            )
        }
        TaskKind::FastText => {
            format!(
                "Selected lowest-latency route {} ({})",
                provider_name(top.provider),
                top.model
            )
        }
        TaskKind::BackgroundSummary => {
            format!(
                "Selected lightweight summary route {} ({})",
                provider_name(top.provider),
                top.model
            )
        }
        TaskKind::AudioTranscription => {
            format!(
                "Selected transcription route {} ({})",
                provider_name(top.provider),
                top.model
            )
        }
    };

    Ok((filtered, reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(provider: LlmProviderId, model: &str) -> ProviderRoute {
        ProviderRoute {
            provider,
            model: model.to_string(),
            base_url: None,
            enabled: true,
        }
    }

    #[test]
    fn classifies_vision_reasoning_summary_and_fast_text() {
        assert_eq!(classify_task("", true), (TaskKind::Vision, Modality::Image));
        assert_eq!(
            classify_task("Explain the architecture in this diagram", true),
            (TaskKind::Multimodal, Modality::TextAndImage)
        );
        assert_eq!(
            classify_task("Compare STRIDE spoofing vs tampering for an API", false),
            (TaskKind::ComplexReasoning, Modality::Text)
        );
        assert_eq!(
            classify_task("Summarize the last 3 bullet points", false),
            (TaskKind::BackgroundSummary, Modality::Text)
        );
        assert_eq!(
            classify_task("What port does HTTPS use?", false),
            (TaskKind::FastText, Modality::Text)
        );
    }

    #[test]
    fn rejects_text_only_models_for_image_requests() {
        let candidates = vec![
            r(LlmProviderId::Groq, "openai/gpt-oss-120b"),
            r(LlmProviderId::Groq, "openai/gpt-oss-20b"),
        ];
        let err = plan_route_order(TaskKind::Vision, Modality::Image, candidates, false)
            .expect_err("text-only routes must not accept image requests");
        assert!(err.contains("Vision inference unavailable"));
    }

    #[test]
    fn routes_vision_to_gemini_and_reasoning_to_gpt_oss_120b() {
        let candidates = vec![
            r(LlmProviderId::Groq, "qwen/qwen3.8-27b"),
            r(LlmProviderId::Groq, "openai/gpt-oss-120b"),
            r(LlmProviderId::Gemini, "gemini-3.5-flash-lite"),
            r(LlmProviderId::Gemini, "gemini-3.1-flash-lite"),
        ];

        let (vision_plan, _) =
            plan_route_order(TaskKind::Vision, Modality::Image, candidates.clone(), false).unwrap();
        assert_eq!(vision_plan[0].model, "gemini-3.5-flash-lite");

        let (reason_plan, _) = plan_route_order(
            TaskKind::ComplexReasoning,
            Modality::Text,
            candidates.clone(),
            false,
        )
        .unwrap();
        assert_eq!(reason_plan[0].model, "openai/gpt-oss-120b");

        let (fast_plan, _) =
            plan_route_order(TaskKind::FastText, Modality::Text, candidates, false).unwrap();
        assert_eq!(fast_plan[0].model, "qwen/qwen3.8-27b");
    }

    #[test]
    fn excludes_retired_gemini_25_flash() {
        let candidates = vec![r(LlmProviderId::Gemini, "gemini-2.5-flash")];
        assert!(plan_route_order(TaskKind::FastText, Modality::Text, candidates, false).is_err());
    }
}
