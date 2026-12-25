//! Lightweight in-memory provider usage, latency, and rate-limit cooldown tracker.
//! Helps free-tier users (Gemini / Groq) avoid hammering a 429'd route while surfacing
//! honest latency and failure telemetry inside Preferences.

use crate::ai::orchestrator::RoutingDecision;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Default cooldown applied after a provider returns HTTP 429 / quota exhaustion.
const DEFAULT_RATE_LIMIT_COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
struct ProviderStats {
    requests: u64,
    successes: u64,
    failures: u64,
    rate_limits: u64,
    total_first_token_ms: u64,
    latency_samples: u64,
    last_first_token_ms: Option<u64>,
    last_error: Option<String>,
    cooldown_until: Option<Instant>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsageSnapshot {
    pub provider: String,
    pub requests: u64,
    pub successes: u64,
    pub failures: u64,
    pub rate_limits: u64,
    pub avg_first_token_ms: Option<u64>,
    pub last_first_token_ms: Option<u64>,
    pub last_error: Option<String>,
    pub cooldown_remaining_secs: u64,
}

fn global_tracker() -> &'static Mutex<HashMap<String, ProviderStats>> {
    static TRACKER: OnceLock<Mutex<HashMap<String, ProviderStats>>> = OnceLock::new();
    TRACKER.get_or_init(|| Mutex::new(HashMap::new()))
}

fn last_decision_slot() -> &'static Mutex<Option<RoutingDecision>> {
    static SLOT: OnceLock<Mutex<Option<RoutingDecision>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub fn record_routing_decision(decision: RoutingDecision) {
    if let Ok(mut slot) = last_decision_slot().lock() {
        *slot = Some(decision);
    }
}

pub fn last_routing_decision() -> Option<RoutingDecision> {
    last_decision_slot().lock().ok().and_then(|s| s.clone())
}

pub fn record_request(provider: &str) {
    if let Ok(mut map) = global_tracker().lock() {
        map.entry(provider.to_string()).or_default().requests += 1;
    }
}

pub fn record_success(provider: &str, first_token_ms: u64) {
    if let Ok(mut map) = global_tracker().lock() {
        let entry = map.entry(provider.to_string()).or_default();
        entry.successes += 1;
        entry.total_first_token_ms = entry.total_first_token_ms.saturating_add(first_token_ms);
        entry.latency_samples += 1;
        entry.last_first_token_ms = Some(first_token_ms);
        entry.last_error = None;
        entry.cooldown_until = None;
    }
}

pub fn record_failure(provider: &str, error: &str, is_rate_limit: bool) {
    if let Ok(mut map) = global_tracker().lock() {
        let entry = map.entry(provider.to_string()).or_default();
        entry.failures += 1;
        entry.last_error = Some(error.chars().take(240).collect());
        if is_rate_limit {
            entry.rate_limits += 1;
            entry.cooldown_until = Some(Instant::now() + DEFAULT_RATE_LIMIT_COOLDOWN);
        } else if matches!(provider, "gemini" | "groq")
            && (error.contains("HTTP 401") || error.contains("HTTP 403"))
        {
            entry.cooldown_until = Some(Instant::now() + DEFAULT_RATE_LIMIT_COOLDOWN);
        }
    }
}

pub fn reset_cooldown(provider: &str) {
    if let Ok(mut map) = global_tracker().lock()
        && let Some(stats) = map.get_mut(provider)
    {
        stats.cooldown_until = None;
        stats.last_error = None;
    }
}

pub fn is_in_cooldown(provider: &str) -> bool {
    let Ok(map) = global_tracker().lock() else {
        return false;
    };
    map.get(provider)
        .and_then(|s| s.cooldown_until)
        .is_some_and(|until| Instant::now() < until)
}

pub fn is_rate_limit_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("429")
        || lower.contains("rate limit")
        || lower.contains("quota")
        || lower.contains("resource_exhausted")
}

pub fn snapshot_all() -> Vec<ProviderUsageSnapshot> {
    let Ok(map) = global_tracker().lock() else {
        return Vec::new();
    };
    let now = Instant::now();
    let mut rows: Vec<ProviderUsageSnapshot> = map
        .iter()
        .map(|(provider, s)| {
            let cooldown_remaining_secs = s
                .cooldown_until
                .and_then(|until| until.checked_duration_since(now))
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let avg_first_token_ms =
                (s.latency_samples > 0).then(|| s.total_first_token_ms / s.latency_samples);
            ProviderUsageSnapshot {
                provider: provider.clone(),
                requests: s.requests,
                successes: s.successes,
                failures: s.failures,
                rate_limits: s.rate_limits,
                avg_first_token_ms,
                last_first_token_ms: s.last_first_token_ms,
                last_error: s.last_error.clone(),
                cooldown_remaining_secs,
            }
        })
        .collect();
    rows.sort_by(|a, b| a.provider.cmp(&b.provider));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_rate_limit_errors_across_providers() {
        assert!(is_rate_limit_error("HTTP 429 Too Many Requests"));
        assert!(is_rate_limit_error("Rate limit or quota reached"));
        assert!(is_rate_limit_error("RESOURCE_EXHAUSTED: try again later"));
        assert!(!is_rate_limit_error("HTTP 401 Unauthorized"));
    }

    #[test]
    fn rejected_credentials_are_not_counted_as_rate_limits() {
        reset_cooldown("groq");
        record_failure("groq", "Rejected (HTTP 403 Forbidden from Groq)", false);
        assert!(is_in_cooldown("groq"));
        let row = snapshot_all()
            .into_iter()
            .find(|row| row.provider == "groq")
            .unwrap();
        assert_eq!(row.rate_limits, 0);
        reset_cooldown("groq");
        assert!(!is_in_cooldown("groq"));
    }

    #[test]
    fn records_success_and_cooldown_lifecycle() {
        let key = "test-usage-provider-unit";
        record_request(key);
        record_failure(key, "HTTP 429", true);
        assert!(is_in_cooldown(key));
        record_success(key, 320);
        assert!(!is_in_cooldown(key));
        let snap = snapshot_all()
            .into_iter()
            .find(|s| s.provider == key)
            .expect("snapshot row");
        assert_eq!(snap.requests, 1);
        assert_eq!(snap.successes, 1);
        assert_eq!(snap.failures, 1);
        assert_eq!(snap.rate_limits, 1);
        assert_eq!(snap.avg_first_token_ms, Some(320));
    }
}
