import type { StreamDelta } from './types';

/** Display the first visible text immediately and combine later chunks into short UI updates. */
export function createStreamBatch(deliver: (delta: StreamDelta) => void, intervalMs = 16) {
  const started = new Set<string>();
  const pending = new Map<string, StreamDelta>();
  let timer: ReturnType<typeof setTimeout> | undefined;

  function flush() {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
    const deltas = [...pending.values()];
    pending.clear();
    deltas.forEach(deliver);
  }

  return {
    push(delta: StreamDelta) {
      const key = JSON.stringify([delta.sessionId, delta.requestId]);
      if (delta.kind !== 'chunk') {
        flush();
        if (delta.kind !== 'start') started.delete(key);
        deliver(delta);
        return;
      }
      if (!delta.text) return;
      if (!started.has(key)) {
        started.add(key);
        deliver(delta);
        return;
      }
      const previous = pending.get(key);
      pending.set(key, { ...delta, text: (previous?.text ?? '') + delta.text });
      timer ??= setTimeout(flush, intervalMs);
    },
    reconcile(keep: (sessionId: string | undefined, requestId: string) => boolean) {
      flush();
      for (const key of started) {
        const [sessionId, requestId] = JSON.parse(key) as [string | null, string];
        if (!keep(sessionId ?? undefined, requestId)) started.delete(key);
      }
    },
    reset() {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
      started.clear();
      pending.clear();
    },
  };
}
