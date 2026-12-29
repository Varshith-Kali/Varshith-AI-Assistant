// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { defaultSettings } from '../stores/app.svelte';
import AnswerDeck from '../windows/AnswerDeck.svelte';
import type { TranscriptLine } from './types';

const LONG_TEXT =
  'Given an array of integers and a target, return the indices of the two numbers that add up to the target';

function captionFor(
  line: TranscriptLine,
  onSolveTranscript = vi.fn(),
  microphoneTranscript?: TranscriptLine
) {
  const target = document.createElement('div');
  document.body.appendChild(target);
  const instance = mount(AnswerDeck, {
    target,
    props: {
      settings: structuredClone(defaultSettings),
      entries: [],
      activeIndex: 0,
      liveTranscript: line,
      microphoneTranscript,
      listening: true,
      onChangeIndex: vi.fn(),
      onSubmitFollowUp: vi.fn(),
      onSolveTranscript,
      onCopyText: vi.fn(),
      onAutoTypeText: vi.fn(),
      onClearHistory: vi.fn(),
      onClose: vi.fn(),
      onInputFocusChange: vi.fn(),
    },
  });
  flushSync();
  const text = target.querySelector('bdi');
  expect(text?.textContent).toBe(line.text);
  return {
    target,
    caption: text?.parentElement as HTMLElement,
    cleanup: () => {
      unmount(instance);
      target.remove();
    },
  };
}

describe('AnswerDeck live caption', () => {
  it('keeps the newest words of a live caption in view', () => {
    const { caption, cleanup } = captionFor({
      id: 'live-1',
      speaker: 'interviewer',
      text: LONG_TEXT,
      timestamp: 1,
      isFinal: false,
    });
    expect(caption.style.direction).toBe('rtl');
    expect(caption.title).toBe(LONG_TEXT);
    cleanup();
  });

  it('shows a final line from its start', () => {
    const { caption, cleanup } = captionFor({
      id: 'turn-1',
      speaker: 'interviewer',
      text: LONG_TEXT,
      timestamp: 1,
      isFinal: true,
    });
    expect(caption.style.direction).toBe('');
    expect(caption.title).toBe(LONG_TEXT);
    cleanup();
  });

  it('keeps microphone dictation separate from the question sent for an answer', () => {
    const solve = vi.fn();
    const speaker: TranscriptLine = {
      id: 'speaker-final',
      speaker: 'interviewer',
      text: 'How does agentic AI work?',
      timestamp: 1,
      isFinal: true,
    };
    const mic: TranscriptLine = {
      id: 'mic-final',
      speaker: 'you',
      text: 'Let me think about that.',
      timestamp: 2,
      isFinal: true,
    };
    const { target, cleanup } = captionFor(speaker, solve, mic);
    const fields = [...target.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>('input, textarea')];
    expect(fields.some((field) => field.value === mic.text)).toBe(true);
    target.querySelector<HTMLButtonElement>('button[title="Send transcript to AI"]')?.click();
    expect(solve).toHaveBeenCalledExactlyOnceWith(speaker.text);
    cleanup();
  });

  it('sends the corrected question when the user edits a final transcript', () => {
    const solve = vi.fn();
    const { target, cleanup } = captionFor({
      id: 'turn-2',
      speaker: 'interviewer',
      text: 'How does a Gentic AI work?',
      timestamp: 1,
      isFinal: true,
    }, solve);
    const edit = target.querySelector<HTMLButtonElement>('button[title="Edit transcript before answering"]');
    expect(edit).not.toBeNull();
    flushSync(() => edit?.click());
    const input = target.querySelector<HTMLInputElement>('input[aria-label="Edit voice transcript"]')!;
    expect(input?.value).toBe('How does a Gentic AI work?');
    flushSync(() => {
      input.value = 'How does agentic AI work?';
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(solve).not.toHaveBeenCalled();
    flushSync(() => input.form?.dispatchEvent(new Event('submit', { cancelable: true })));
    expect(solve).toHaveBeenCalledExactlyOnceWith('How does agentic AI work?');
    cleanup();
  });
});
