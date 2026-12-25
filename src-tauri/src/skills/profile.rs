use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CandidateProfile {
    pub resume_summary: String,
    pub target_role: String,
    pub job_description: String,
    pub display_name: String,
    pub response_style: String,
    pub response_length: String,
    pub technical_background: String,
    pub expertise: String,
    pub current_projects: String,
    pub work_activities: String,
    pub preferred_languages: String,
    pub tools: String,
    pub reference_notes: String,
}

impl CandidateProfile {
    pub fn response_preferences(&self) -> String {
        [
            ("Style", &self.response_style),
            ("Length", &self.response_length),
        ]
        .into_iter()
        .filter(|(_, value)| !value.trim().is_empty())
        .map(|(label, value)| {
            format!(
                "{label}: {}",
                value.trim().chars().take(180).collect::<String>()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
    }

    pub fn to_prompt_context(&self, query: &str, interview: bool) -> String {
        use super::knowledge::tokenize;
        let query_tokens: std::collections::HashSet<_> = tokenize(query).into_iter().collect();
        let mut parts = Vec::new();
        if interview {
            for (label, value) in [
                ("Target role", &self.target_role),
                ("Resume highlights", &self.resume_summary),
                ("Job description", &self.job_description),
            ] {
                if !value.trim().is_empty() {
                    parts.push(format!(
                        "{label}: {}",
                        value.trim().chars().take(700).collect::<String>()
                    ));
                }
            }
        }
        for (label, value, interview_fallback) in [
            ("Display name", &self.display_name, false),
            ("Technical background", &self.technical_background, false),
            ("Expertise", &self.expertise, false),
            ("Current projects", &self.current_projects, true),
            ("Work activities", &self.work_activities, true),
            ("Preferred languages", &self.preferred_languages, false),
            ("Tools", &self.tools, false),
            ("References", &self.reference_notes, false),
        ] {
            let relevant = value
                .lines()
                .filter(|line| {
                    tokenize(line)
                        .iter()
                        .any(|token| query_tokens.contains(token))
                })
                .collect::<Vec<_>>()
                .join("\n");
            let relevant = if interview && interview_fallback && relevant.trim().is_empty() {
                value.trim()
            } else {
                relevant.trim()
            };
            if !relevant.is_empty() {
                parts.push(format!(
                    "{label}: {}",
                    relevant.chars().take(350).collect::<String>()
                ));
            }
        }
        parts.join("\n\n").chars().take(2_400).collect()
    }
}

fn profile_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("failed resolving config dir: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("failed creating config dir: {e}"))?;
    Ok(dir.join("profile.json"))
}

pub fn load_profile(app: &AppHandle) -> CandidateProfile {
    let Ok(path) = profile_path(app) else {
        return CandidateProfile::default();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return CandidateProfile::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_profile(app: &AppHandle, profile: &CandidateProfile) -> Result<(), String> {
    let path = profile_path(app)?;
    crate::config::save_json(&path, profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_profile_json_without_job_description_loads_cleanly() {
        let legacy = r#"{"targetRole":"Staff Engineer","resumeSummary":"Rust and Go"}"#;
        let parsed: CandidateProfile = serde_json::from_str(legacy).expect("parse legacy profile");
        assert_eq!(parsed.target_role, "Staff Engineer");
        assert_eq!(parsed.resume_summary, "Rust and Go");
        assert_eq!(parsed.job_description, "");
    }

    #[test]
    fn general_questions_exclude_interview_fields_and_unrelated_references() {
        let profile = CandidateProfile {
            resume_summary: "Private resume details".into(),
            current_projects: "Rust queue tooling\nUnrelated bookkeeping".into(),
            response_style: "Professional with examples".into(),
            ..Default::default()
        };
        let context = profile.to_prompt_context("Explain this Rust queue", false);
        assert!(context.contains("Rust queue tooling"));
        assert!(!context.contains("bookkeeping"));
        assert!(!context.contains("Private resume"));
        assert!(
            profile
                .to_prompt_context("interview", true)
                .contains("Private resume")
        );
        assert!(
            profile
                .response_preferences()
                .contains("Professional with examples")
        );
    }
}
