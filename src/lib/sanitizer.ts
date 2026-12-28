const COMPLETE_REASONING_BLOCK =
  /<(think|thinking|reasoning|thought)\b[^>]*>[\s\S]*?<\/\1>/gi;
const UNCLOSED_TRAILING_REASONING =
  /<(think|thinking|reasoning|thought)\b[^>]*>[\s\S]*$/i;
const ORPHAN_CLOSING_REASONING =
  /<\/(think|thinking|reasoning|thought)\s*>/gi;

/** Older saved answers can contain both a strategy and a separate final response. */
export function visibleAnswer(input: string): string {
  const clean = stripReasoningTags(input);
  let fence = '';
  let sawStrategy = false;
  let offset = 0;
  for (const line of clean.split('\n')) {
    offset += line.length + 1;
    const delimiter = /^(?: {0,3})(`{3,}|~{3,})/.exec(line)?.[1];
    if (delimiter) {
      if (!fence) fence = delimiter;
      else if (delimiter[0] === fence[0] && delimiter.length >= fence.length) fence = '';
      continue;
    }
    if (fence) continue;
    if (/^#{1,6}\s+best answer strategy\s*:?\s*$/i.test(line)) sawStrategy = true;
    if (sawStrategy && /^#{1,6}\s+suggested concise response\s*:?\s*$/i.test(line)) {
      return clean.slice(offset).trimStart();
    }
  }
  return clean;
}

/**
 * Strips model chain-of-thought reasoning blocks across complete or in-progress streams.
 * Preserves leading/internal markdown whitespace while removing trailing incomplete tags.
 */
export function stripReasoningTags(input: string): string {
  if (!input) return '';
  let out = input.replace(COMPLETE_REASONING_BLOCK, '');
  out = out.replace(ORPHAN_CLOSING_REASONING, '');
  out = out.replace(UNCLOSED_TRAILING_REASONING, '');
  return out.replace(/^\s*\n{3,}/, '\n\n').trimStart();
}

/**
 * Stateful streaming filter that suppresses partial `<think>`/`<reasoning>` tags across SSE chunks.
 */
export class StreamingTagFilter {
  private buffer = '';
  private insideReasoning = false;
  private activeTag = '';

  push(chunk: string): string {
    this.buffer += chunk;
    let visible = '';

    while (this.buffer.length > 0) {
      if (this.insideReasoning) {
        const closeToken = `</${this.activeTag}>`;
        const lowerBuf = this.buffer.toLowerCase();
        const closeIdx = lowerBuf.indexOf(closeToken);
        if (closeIdx !== -1) {
          this.buffer = this.buffer.slice(closeIdx + closeToken.length);
          this.insideReasoning = false;
          this.activeTag = '';
          continue;
        }
        // Retain enough trailing chars to match a split closing tag across chunks.
        const keepTail = closeToken.length - 1;
        if (this.buffer.length > keepTail) {
          this.buffer = this.buffer.slice(this.buffer.length - keepTail);
        }
        break;
      }

      const ltIdx = this.buffer.indexOf('<');
      if (ltIdx === -1) {
        visible += this.buffer;
        this.buffer = '';
        break;
      }

      if (ltIdx > 0) {
        visible += this.buffer.slice(0, ltIdx);
        this.buffer = this.buffer.slice(ltIdx);
      }

      const lower = this.buffer.toLowerCase();
      const matchedTag = (['think', 'thinking', 'reasoning', 'thought'] as const).find((tag) =>
        lower.startsWith(`<${tag}>`) || lower.startsWith(`<${tag} `)
      );

      if (matchedTag) {
        const tagEnd = this.buffer.indexOf('>');
        if (tagEnd === -1) {
          break;
        }
        this.buffer = this.buffer.slice(tagEnd + 1);
        this.insideReasoning = true;
        this.activeTag = matchedTag;
        continue;
      }

      const potentialPrefix = (['think', 'thinking', 'reasoning', 'thought'] as const).some(
        (tag) => `<${tag}>`.startsWith(lower) || `<${tag} `.startsWith(lower)
      );
      if (potentialPrefix && this.buffer.length < 16) {
        break;
      }

      visible += '<';
      this.buffer = this.buffer.slice(1);
    }

    return visible;
  }

  flush(): string {
    if (this.insideReasoning) {
      this.buffer = '';
      return '';
    }
    const rest = stripReasoningTags(this.buffer);
    this.buffer = '';
    return rest;
  }
}
