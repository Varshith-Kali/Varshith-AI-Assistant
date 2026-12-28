import type { CodingLanguageMeta, LlmProviderId, SkillMeta } from './types';

export const SNAP_SHORTCUT_LABEL = 'Ctrl+Space';
export const ADD_SCREENSHOT_SHORTCUT = 'Ctrl+Shift+Space';
export const SEND_SCREENSHOTS_SHORTCUT = 'Ctrl+Shift+Enter';

export const CODING_LANGUAGES: readonly CodingLanguageMeta[] = [
  { id: 'cpp', label: 'C++', shortLabel: 'C++', shikiLang: 'cpp' },
  { id: 'python', label: 'Python', shortLabel: 'Py', shikiLang: 'python' },
  { id: 'java', label: 'Java', shortLabel: 'Java', shikiLang: 'java' },
  { id: 'javascript', label: 'JavaScript', shortLabel: 'JS', shikiLang: 'javascript' },
  { id: 'typescript', label: 'TypeScript', shortLabel: 'TS', shikiLang: 'typescript' },
  { id: 'c', label: 'C', shortLabel: 'C', shikiLang: 'c' },
  { id: 'go', label: 'Go', shortLabel: 'Go', shikiLang: 'go' },
  { id: 'rust', label: 'Rust', shortLabel: 'Rust', shikiLang: 'rust' },
  { id: 'csharp', label: 'C#', shortLabel: 'C#', shikiLang: 'csharp' },
  { id: 'kotlin', label: 'Kotlin', shortLabel: 'Kt', shikiLang: 'kotlin' },
  { id: 'swift', label: 'Swift', shortLabel: 'Swift', shikiLang: 'swift' },
  { id: 'php', label: 'PHP', shortLabel: 'PHP', shikiLang: 'php' },
  { id: 'ruby', label: 'Ruby', shortLabel: 'Rb', shikiLang: 'ruby' },
  { id: 'bash', label: 'Bash', shortLabel: 'Sh', shikiLang: 'bash' },
  { id: 'pseudocode', label: 'Pseudo Code', shortLabel: 'Pseudo', shikiLang: 'text' },
];

export const BUILTIN_SKILLS: readonly SkillMeta[] = [
  { id: 'auto', name: 'Automatic', shortLabel: 'Auto', description: 'Adapt to the current question or discussion.' },
  {
    id: 'dsa',
    name: 'DSA & Coding',
    shortLabel: 'DSA',
    description: 'Optimal algorithms, clean code, and Big-O complexity.',
    requiresCodeLanguage: true,
  },
  {
    id: 'system_design',
    name: 'System Design',
    shortLabel: 'Sys',
    description: 'Scalable architecture, bottlenecks, storage, and trade-offs.',
  },
  {
    id: 'sql',
    name: 'SQL & Data',
    shortLabel: 'SQL',
    description: 'Production queries, window functions, and schema indexing.',
  },
  {
    id: 'mcq',
    name: 'Quiz / MCQ',
    shortLabel: 'MCQ',
    description: 'Fastest accurate option selection with brief verification.',
    requiresCodeLanguage: false,
  },
  {
    id: 'behavioral',
    name: 'Behavioral & HR',
    shortLabel: 'STAR',
    description: 'Natural first-person answers grounded in relevant resume experience.',
    requiresCodeLanguage: false,
  },
  {
    id: 'webdev',
    name: 'Web Dev & Debug',
    shortLabel: 'Web',
    description: 'Frontend/backend bugs, APIs, React/Svelte, CSS, and SQL fixes.',
    requiresCodeLanguage: true,
  },
  {
    id: 'general',
    name: 'General & Meeting',
    shortLabel: 'Gen',
    description: 'Direct answers, dictation help, and open-ended technical Q&A.',
  },
  {
    id: 'cybersec_ai',
    name: 'CyberSec & AI Copilot',
    shortLabel: 'SecAI',
    description: 'Direct, practical, security-conscious answers grounded in your local KB.',
    requiresCodeLanguage: false,
  },
  {
    id: 'custom',
    name: 'Custom Prompt',
    shortLabel: 'Custom',
    description: 'User-authored system instruction profile.',
  },
];

export interface ProviderPresetMeta {
  id: LlmProviderId;
  name: string;
  defaultModel: string;
  requiresKey: boolean;
  defaultBaseUrl?: string;
  hint: string;
}

export const PROVIDER_PRESETS: readonly ProviderPresetMeta[] = [
  {
    id: 'gemini',
    name: 'Google Gemini',
    defaultModel: 'gemini-3.5-flash-lite',
    requiresKey: true,
    hint: 'Fastest verified free-tier multimodal/vision fallback (gemini-3.5-flash-lite median 839ms TTFT, 5/5 ok).',
  },
  {
    id: 'groq',
    name: 'Groq',
    defaultModel: 'qwen/qwen3.8-27b',
    requiresKey: true,
    hint: 'Fastest verified primary (qwen/qwen3.8-27b ~204ms TTFT) or deep reasoning (openai/gpt-oss-120b ~436ms TTFT).',
  },
  {
    id: 'openrouter',
    name: 'OpenRouter',
    defaultModel: 'openrouter/auto',
    requiresKey: true,
    hint: 'Access free and frontier models behind one BYOK key.',
  },
  {
    id: 'openai',
    name: 'OpenAI',
    defaultModel: 'gpt-4.1-mini',
    requiresKey: true,
    hint: 'Vision & reasoning fallback via OpenAI key.',
  },
  {
    id: 'anthropic',
    name: 'Anthropic Claude',
    defaultModel: 'claude-sonnet-4-20250514',
    requiresKey: true,
    hint: 'Deep coding and system design reasoning.',
  },
  {
    id: 'ollama',
    name: 'Ollama (Local)',
    defaultModel: 'qwen2.5-coder:7b',
    requiresKey: false,
    defaultBaseUrl: 'http://127.0.0.1:11434',
    hint: '100% offline local inference with zero API keys.',
  },
  {
    id: 'custom',
    name: 'OpenAI-Compatible',
    defaultModel: 'llama-3.3-70b-instruct',
    requiresKey: false,
    defaultBaseUrl: 'http://127.0.0.1:1234/v1',
    hint: 'Meta, DeepSeek, LM Studio, or vLLM compatible endpoint.',
  },
];

export interface ShortcutMeta {
  keys: string;
  action: string;
}

export const GLOBAL_SHORTCUTS: readonly ShortcutMeta[] = [
  { keys: SNAP_SHORTCUT_LABEL, action: 'Snap full screen & solve' },
  { keys: ADD_SCREENSHOT_SHORTCUT, action: 'Add screenshot to set' },
  { keys: SEND_SCREENSHOTS_SHORTCUT, action: 'Send screenshot set' },
  { keys: 'Ctrl+Shift+A', action: 'Snip screen area & solve' },
  { keys: 'Ctrl+Shift+V', action: 'Hide / show OpenCluely' },
  { keys: 'Alt+A', action: 'Click through overlay toggle' },
  { keys: 'Alt+R', action: 'Start / stop voice listening' },
  { keys: 'Ctrl+Shift+C', action: 'Open Answer & Chat box' },
  { keys: 'Ctrl+,', action: 'Open / close Settings' },
  { keys: 'Ctrl+Alt+Q', action: 'Hide everything & clear session' },
  { keys: 'Esc', action: 'Stop auto-typing or cancel snip' },
];

export function findSkill(skillId: string): SkillMeta {
  return BUILTIN_SKILLS.find((s) => s.id === skillId) ?? BUILTIN_SKILLS[0];
}

export function findLanguage(languageId: string): CodingLanguageMeta {
  return CODING_LANGUAGES.find((l) => l.id === languageId) ?? CODING_LANGUAGES[0];
}
