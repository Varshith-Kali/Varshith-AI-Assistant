const REASONING_TAGS: [&str; 4] = ["think", "thinking", "reasoning", "thought"];

/// Byte/char-safe streaming `<think>` / `<reasoning>` tag stripper across chunk boundaries.
#[derive(Default)]
pub struct StreamSanitizer {
    buffer: String,
    active_tag: Option<&'static str>,
}

/// Wait for the visible-answer heading before forwarding any untagged model preamble.
/// Older models and custom routes that return a direct answer are supported at stream end.
#[derive(Default)]
pub struct FinalAnswer {
    pending: String,
    scanned: usize,
    started: bool,
    has_strategy: bool,
    in_code: bool,
}

impl FinalAnswer {
    pub fn push(&mut self, chunk: String) -> String {
        if self.started {
            return chunk;
        }
        self.pending.push_str(&chunk);
        while let Some(length) = self.pending[self.scanned..].find('\n') {
            let end = self.scanned + length + 1;
            let line = self.pending[self.scanned..end].trim();
            if line.starts_with("```") || line.starts_with("~~~") {
                self.in_code = !self.in_code;
            } else if !self.in_code {
                let heading = line.trim_matches(['#', '*', '_', ':', ' ']);
                if heading.eq_ignore_ascii_case("Suggested Concise Response") {
                    let answer = self.pending.split_off(end);
                    self.pending.clear();
                    self.started = true;
                    return answer;
                }
                self.has_strategy |= heading.eq_ignore_ascii_case("Best Answer Strategy");
            }
            self.scanned = end;
        }
        String::new()
    }

    pub fn flush(&mut self) -> String {
        let text = std::mem::take(&mut self.pending);
        if self.has_strategy {
            return String::new();
        }
        text
    }
}

/// Start an MCQ reply at the explicit answer line when the model adds a preamble.
pub struct AnswerPrefix(Option<String>);

impl AnswerPrefix {
    pub fn new(mcq: bool) -> Self {
        Self(mcq.then(String::new))
    }

    pub fn push(&mut self, chunk: String) -> String {
        let Some(pending) = &mut self.0 else {
            return chunk;
        };
        pending.push_str(&chunk);
        let mut start = 0;
        let mut first_content = true;
        for line in pending.split_inclusive('\n') {
            let text = line.trim_start_matches([' ', '\t', '*', '#']);
            if text.trim().is_empty() {
                start += line.len();
                continue;
            }
            let marked = text
                .get(..7)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("answer:"));
            let clear_choice = first_content
                && matches!(
                    text.as_bytes(),
                    [b'A'..=b'F', b'.' | b')' | b':', b' ' | b'\t', ..]
                );
            if marked || clear_choice {
                let response = pending.split_off(start);
                self.0 = None;
                return response;
            }
            first_content = false;
            start += line.len();
        }
        if pending.len() > 4_096 {
            return self.flush();
        }
        String::new()
    }

    pub fn flush(&mut self) -> String {
        self.0.take().unwrap_or_default()
    }
}

impl StreamSanitizer {
    pub fn push(&mut self, chunk: &str) -> String {
        self.buffer.push_str(chunk);
        let mut visible = String::new();

        while !self.buffer.is_empty() {
            if let Some(tag) = self.active_tag {
                let close_token = format!("</{tag}>");
                let lower = self.buffer.to_ascii_lowercase();
                if let Some(idx) = lower.find(&close_token) {
                    let drop_until = idx + close_token.len();
                    self.buffer.drain(..drop_until);
                    self.active_tag = None;
                    continue;
                }
                let keep_tail = close_token.len().saturating_sub(1);
                if self.buffer.len() > keep_tail {
                    let mut drain_to = self.buffer.len() - keep_tail;
                    while !self.buffer.is_char_boundary(drain_to) {
                        drain_to -= 1;
                    }
                    self.buffer.drain(..drain_to);
                }
                break;
            }

            let Some(lt_idx) = self.buffer.find('<') else {
                visible.push_str(&self.buffer);
                self.buffer.clear();
                break;
            };

            if lt_idx > 0 {
                visible.push_str(&self.buffer[..lt_idx]);
                self.buffer.drain(..lt_idx);
            }

            let lower = self.buffer.to_ascii_lowercase();
            if let Some(matched) = REASONING_TAGS.iter().copied().find(|tag| {
                lower.starts_with(&format!("<{tag}>")) || lower.starts_with(&format!("<{tag} "))
            }) {
                if let Some(end_idx) = self.buffer.find('>') {
                    self.buffer.drain(..=end_idx);
                    self.active_tag = Some(matched);
                    continue;
                }
                break;
            }

            let maybe_prefix = REASONING_TAGS.iter().any(|tag| {
                let open_plain = format!("<{tag}>");
                let open_attr = format!("<{tag} ");
                open_plain.starts_with(&lower) || open_attr.starts_with(&lower)
            });

            if maybe_prefix && self.buffer.len() < 16 {
                break;
            }

            visible.push('<');
            self.buffer.drain(..1);
        }

        visible
    }

    pub fn flush(&mut self) -> String {
        if self.active_tag.take().is_some() {
            self.buffer.clear();
            return String::new();
        }
        std::mem::take(&mut self.buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_only_the_concise_response_and_keeps_unmarked_code() {
        let mut filter = FinalAnswer::default();
        assert!(
            filter
                .push(
                    "Preamble\n### Best Answer Strategy\nPrivate draft.\n### Suggested Con".into()
                )
                .is_empty()
        );
        assert_eq!(filter.push("cise Response\nI would ".into()), "I would ");
        assert_eq!(filter.push("test rollback.".into()), "test rollback.");
        assert!(filter.flush().is_empty());
        let mut direct = FinalAnswer::default();
        let code = "```text\n### Suggested Concise Response\n```";
        assert!(direct.push(code.into()).is_empty());
        assert_eq!(direct.flush(), code);
    }

    #[test]
    fn mcq_stream_starts_at_the_answer_line_and_keeps_unlabeled_answers() {
        let mut prefix = AnswerPrefix::new(true);
        assert!(
            prefix
                .push("First, a definition.\n\n**Ans".into())
                .is_empty()
        );
        assert_eq!(
            prefix.push("wer:** B. Queue".into()),
            "**Answer:** B. Queue"
        );
        assert_eq!(
            prefix.push("\nIt removes the oldest item.".into()),
            "\nIt removes the oldest item."
        );
        let mut unlabeled = AnswerPrefix::new(true);
        assert!(unlabeled.push("B.".into()).is_empty());
        assert_eq!(unlabeled.push(" Queue".into()), "B. Queue");
    }
    #[test]
    fn strips_split_think_tags_across_single_byte_chunks() {
        let mut sanitizer = StreamSanitizer::default();
        let raw = "<think>draft O(n^2)\nrefine O(n)</think>Use two pointers in `O(n)`.";
        let mut out = String::new();
        for ch in raw.chars() {
            let mut buf = [0u8; 4];
            out.push_str(&sanitizer.push(ch.encode_utf8(&mut buf)));
        }
        out.push_str(&sanitizer.flush());
        assert_eq!(out, "Use two pointers in `O(n)`.");
    }

    #[test]
    fn keeps_multibyte_utf8_and_comparison_operators() {
        let mut sanitizer = StreamSanitizer::default();
        let raw = "<reasoning>hidden 🤔 notes</reasoning>Result: a < b -> O(n)";
        let mut out = sanitizer.push(raw);
        out.push_str(&sanitizer.flush());
        assert_eq!(out, "Result: a < b -> O(n)");
    }
}
