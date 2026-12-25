//! Local-first personal knowledge base with SHA-256 deduplication and lightweight
//! keyword/tag retrieval. Documents are stored locally. Relevant excerpts can be sent
//! to the selected provider when the user enables knowledge retrieval.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

pub const DEFAULT_MAX_CONTEXT_CHARS: usize = 2_400;
pub const DEFAULT_MAX_CONTEXT_DOCS: usize = 4;
const MAX_IMPORT_BYTES: u64 = 512 * 1024;
static KNOWLEDGE_WRITE: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeCategory {
    Education,
    Experience,
    Internship,
    Certification,
    Skill,
    Project,
    Achievement,
    Goal,
    Interview,
    Preference,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeDocument {
    pub id: String,
    pub title: String,
    pub category: KnowledgeCategory,
    pub source: String,
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub updated_at_ms: u64,
    pub content_hash: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KnowledgeBase {
    pub documents: Vec<KnowledgeDocument>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeMatch {
    pub document: KnowledgeDocument,
    pub score: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertKnowledgeInput {
    pub id: Option<String>,
    pub title: String,
    pub category: KnowledgeCategory,
    pub source: String,
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn compute_content_hash(title: &str, content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(title.trim().to_ascii_lowercase().as_bytes());
    hasher.update(b"\n");
    hasher.update(content.trim().as_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn tokenize(text: &str) -> Vec<String> {
    let stop: HashSet<&'static str> = [
        "the", "and", "for", "with", "that", "this", "from", "are", "was", "were", "have", "has",
        "had", "not", "but", "what", "how", "why", "who", "when", "where", "can", "you", "your",
        "about", "into", "over", "after", "then", "also", "just", "use", "used", "using", "our",
    ]
    .into_iter()
    .collect();

    text.split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#' && c != '.')
        .map(|w| w.trim_matches('.').to_lowercase())
        .filter(|w| w.chars().count() >= 3 && !stop.contains(w.as_str()))
        .collect()
}

impl KnowledgeBase {
    /// Adds or updates a document, returning `Ok(true)` if inserted/updated or `Ok(false)` if an
    /// identical duplicate already existed under a different ID.
    pub fn upsert(
        &mut self,
        input: UpsertKnowledgeInput,
    ) -> Result<(KnowledgeDocument, bool), String> {
        let title = input.title.trim().to_string();
        let content = input.content.trim().to_string();
        if title.is_empty() || content.is_empty() {
            return Err("Knowledge document title and content cannot be empty".to_string());
        }
        if title.chars().count() > 160 || content.len() as u64 > MAX_IMPORT_BYTES {
            return Err(
                "Knowledge entries require a title under 161 characters and text up to 512 KiB"
                    .into(),
            );
        }
        let hash = compute_content_hash(&title, &content);
        let tags: Vec<String> = input
            .tags
            .into_iter()
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect();

        if let Some(duplicate) = self
            .documents
            .iter()
            .find(|doc| doc.content_hash == hash && Some(doc.id.as_str()) != input.id.as_deref())
        {
            return Ok((duplicate.clone(), false));
        }

        if let Some(id) = input.id.as_deref().filter(|s| !s.trim().is_empty())
            && let Some(existing) = self.documents.iter_mut().find(|d| d.id == id)
        {
            existing.title = title;
            existing.category = input.category;
            existing.source = input.source.trim().to_string();
            existing.content = content;
            existing.tags = tags;
            existing.updated_at_ms = now_ms();
            existing.content_hash = hash;
            return Ok((existing.clone(), true));
        }

        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("kb-{}-{}", now_ms(), self.documents.len() + 1));
        let doc = KnowledgeDocument {
            id,
            title,
            category: input.category,
            source: input.source.trim().to_string(),
            content,
            tags,
            updated_at_ms: now_ms(),
            content_hash: hash,
        };
        self.documents.push(doc.clone());
        Ok((doc, true))
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.documents.len();
        self.documents.retain(|d| d.id != id);
        self.documents.len() < before
    }

    pub fn search(&self, query: &str, max_docs: usize) -> Vec<KnowledgeMatch> {
        let q_tokens = tokenize(query);
        if q_tokens.is_empty() || max_docs == 0 {
            return Vec::new();
        }
        let unique_q: HashSet<&str> = q_tokens.iter().map(String::as_str).collect();
        let mut matches: Vec<_> = self
            .documents
            .iter()
            .filter_map(|doc| {
                let title_tokens = tokenize(&doc.title);
                let mut content_hits = std::collections::HashMap::new();
                for token in tokenize(&doc.content) {
                    if unique_q.contains(token.as_str()) {
                        let count = content_hits.entry(token).or_insert(0_u32);
                        *count = (*count + 1).min(4);
                    }
                }
                let tag_tokens = tokenize(&doc.tags.join(" "));
                let mut score: u32 = 0;

                for term in &unique_q {
                    if title_tokens.iter().any(|token| token == *term) {
                        score += 8;
                    }
                    if tag_tokens.iter().any(|token| token == *term) {
                        score += 6;
                    }
                    score += content_hits.get(*term).copied().unwrap_or(0) * 2;
                }

                // Slight relevance boost for preference documents when phrasing suggests style/help.
                if doc.category == KnowledgeCategory::Preference && score > 0 {
                    score += 1;
                }

                (score > 0).then_some((doc, score))
            })
            .collect();

        matches.sort_by_key(|(doc, score)| std::cmp::Reverse((*score, doc.updated_at_ms)));
        matches
            .into_iter()
            .take(max_docs)
            .map(|(doc, score)| KnowledgeMatch {
                document: doc.clone(),
                score,
            })
            .collect()
    }

    /// Formats only the highest-scoring documents within a strict character budget so prompts stay
    /// lean and fast (no full-resume dumps).
    pub fn retrieve_context(&self, query: &str, max_docs: usize, max_chars: usize) -> String {
        let matches = self.search(query, max_docs);
        if matches.is_empty() {
            return String::new();
        }
        let mut out = String::new();
        let query_terms: HashSet<_> = tokenize(query).into_iter().collect();
        let mut remaining = max_chars;
        for m in matches {
            let excerpt = m
                .document
                .content
                .lines()
                .filter(|line| !line.trim().is_empty())
                .max_by_key(|line| {
                    tokenize(line)
                        .into_iter()
                        .filter(|term| query_terms.contains(term))
                        .collect::<HashSet<_>>()
                        .len()
                })
                .unwrap_or(&m.document.content);
            let section: String = format!("### {}\n{excerpt}\n\n", m.document.title)
                .chars()
                .take(remaining.min(900))
                .collect();
            remaining -= section.chars().count();
            out.push_str(&section);
            if remaining == 0 {
                break;
            }
        }
        out.trim().to_string()
    }
}

pub fn kb_file_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("failed resolving config dir: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("failed creating config dir: {e}"))?;
    Ok(dir.join("knowledge_base.json"))
}

pub fn load_kb(app: &AppHandle) -> Result<KnowledgeBase, String> {
    match fs::read_to_string(kb_file_path(app)?) {
        Ok(raw) => serde_json::from_str(&raw)
            .map_err(|e| format!("Could not read the knowledge base: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(KnowledgeBase::default()),
        Err(e) => Err(format!("Could not open the knowledge base: {e}")),
    }
}

pub fn edit_kb<T>(
    app: &AppHandle,
    edit: impl FnOnce(&mut KnowledgeBase) -> Result<(T, bool), String>,
) -> Result<T, String> {
    let _guard = KNOWLEDGE_WRITE
        .lock()
        .map_err(|_| "Knowledge base unavailable")?;
    let mut kb = load_kb(app)?;
    let (result, changed) = edit(&mut kb)?;
    if changed {
        crate::config::save_json(&kb_file_path(app)?, &kb)?;
    }
    Ok(result)
}

pub fn read_importable_kb_file(path: &Path) -> Result<(String, String), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "txt" | "md" | "markdown" | "json") {
        return Err("Supported knowledge import formats: .txt, .md, .markdown, .json".to_string());
    }
    let meta = fs::metadata(path).map_err(|e| format!("failed reading file metadata: {e}"))?;
    if !meta.is_file() {
        return Err("Selected path is not a regular file".to_string());
    }
    if meta.len() > MAX_IMPORT_BYTES {
        return Err(format!(
            "Knowledge file exceeds {} KB limit",
            MAX_IMPORT_BYTES / 1024
        ));
    }
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Document")
        .to_string();
    let content =
        fs::read_to_string(path).map_err(|e| format!("failed reading UTF-8 file: {e}"))?;
    Ok((title, content))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_identical_documents_and_retrieves_relevant_only() {
        let mut kb = KnowledgeBase::default();
        let (_, inserted1) = kb
            .upsert(UpsertKnowledgeInput {
                id: Some("proj-1".into()),
                title: "ThreatModelerX".into(),
                category: KnowledgeCategory::Project,
                source: "github".into(),
                content: "Local-first AppSec platform with FastAPI, React, Semgrep, Bandit, Retire.js, STRIDE, MITRE ATT&CK.".into(),
                tags: vec!["appsec".into(), "stride".into(), "semgrep".into()],
            })
            .unwrap();
        assert!(inserted1);

        let (_, inserted_dup) = kb
            .upsert(UpsertKnowledgeInput {
                id: None,
                title: "ThreatModelerX".into(),
                category: KnowledgeCategory::Project,
                source: "duplicate".into(),
                content: "Local-first AppSec platform with FastAPI, React, Semgrep, Bandit, Retire.js, STRIDE, MITRE ATT&CK.".into(),
                tags: vec![],
            })
            .unwrap();
        assert!(!inserted_dup);
        assert_eq!(kb.documents.len(), 1);

        kb.upsert(UpsertKnowledgeInput {
            id: Some("edu-1".into()),
            title: "SRM IST Education".into(),
            category: KnowledgeCategory::Education,
            source: "profile".into(),
            content: "B.Tech CSE Cybersecurity specialization 2025 CGPA 9.49".into(),
            tags: vec!["srm".into(), "education".into()],
        })
        .unwrap();

        let ctx = kb.retrieve_context(
            "How did you design STRIDE threat modeling with Semgrep?",
            1,
            1000,
        );
        assert!(ctx.contains("ThreatModelerX"));
        assert!(!ctx.contains("SRM IST Education"));
    }

    #[test]
    fn respects_character_budget_and_deletes_cleanly() {
        let mut kb = KnowledgeBase::default();
        kb.upsert(UpsertKnowledgeInput {
            id: Some("a".into()),
            title: "Long Security Doc".into(),
            category: KnowledgeCategory::Experience,
            source: "local".into(),
            content: "security ".repeat(200),
            tags: vec!["security".into()],
        })
        .unwrap();

        let ctx = kb.retrieve_context("security", 3, 220);
        assert!(ctx.len() <= 220);
        assert!(kb.delete("a"));
        assert!(kb.documents.is_empty());
    }
}
