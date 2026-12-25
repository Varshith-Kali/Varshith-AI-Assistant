import { expect, it, vi } from 'vitest';
import { createStreamBatch } from './streamBatch';
import type { StreamDelta } from './types';

it('shows first text immediately, keeps requests separate and flushes before completion', () => {
  vi.useFakeTimers();
  const deliver = vi.fn();
  const batch = createStreamBatch(deliver);
  const chunk = (requestId: string, text: string): StreamDelta => ({
    kind: 'chunk', sessionId: 'chat', requestId, text,
  });
  try {
    batch.push(chunk('a', 'First'));
    batch.push(chunk('b', 'Second'));
    expect(deliver.mock.calls.map(([delta]) => delta.text)).toEqual(['First', 'Second']);
    batch.push(chunk('a', ' answer'));
    batch.push(chunk('a', '.'));
    batch.push(chunk('b', ' reply'));
    vi.advanceTimersByTime(16);
    expect(deliver.mock.calls.slice(2).map(([delta]) => delta.text)).toEqual([' answer.', ' reply']);

    batch.push(chunk('a', ' Final.'));
    batch.push({ kind: 'done', sessionId: 'chat', requestId: 'a' });
    expect(deliver.mock.calls.slice(4).map(([delta]) => delta.kind)).toEqual(['chunk', 'done']);
    batch.push(chunk('b', ' discarded'));
    batch.reset();
    vi.runAllTimers();
    expect(deliver).toHaveBeenCalledTimes(6);
  } finally {
    vi.useRealTimers();
  }
});
