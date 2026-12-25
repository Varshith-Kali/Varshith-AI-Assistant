"""Check Gemini streaming across synthetic OpenCluely discussion categories."""

import argparse
import http.client
import json
import math
import os
import re
import statistics
import time
from pathlib import Path


FIXTURES = (
    ("meeting", "Summarize these meeting notes in two bullets: Ana owns the migration by Friday. The team chose PostgreSQL.", ("Ana", "Friday", "PostgreSQL")),
    ("technical", "A webhook may deliver the same order twice. Explain how an idempotency key prevents duplicate orders in two sentences.", ("key", "duplicate")),
    ("interview practice", "Help me practice an interview using this fictional example: Maya cut test runtime from 10 to 6 minutes by running independent tests in parallel. Write a short answer based on these facts.", ("10", "6", "parallel")),
    ("business", "Write a two-sentence customer update: shipment delayed until Tuesday, expedited delivery is free.", ("Tuesday", "free")),
    ("learning", "Teach a beginner 3/4 plus 1/8. Show the common denominator and result.", ("8", "7/8")),
    ("presentation", "Write a short speaker note for this fictional slide: adoption grew from 20% in May to 35% in June.", ("20%", "35%", "June")),
    ("coding", "Debug this Python function: def total(xs): return sum(xs) / len(xs). Explain the empty-list error and give a guard.", ("empty", "zero", "if")),
    ("brainstorming", "Suggest one office-hour tactic and one checklist tactic for improving onboarding. Compare one trade-off.", ("office", "checklist")),
    ("unstructured", "Yesterday was busy. Today I need one thing: draft a one-sentence message asking Lee to review the invoice by noon.", ("Lee", "invoice", "noon")),
)

MODEL = "gemini-3.5-flash-lite"
HOST = "generativelanguage.googleapis.com"
GUIDANCE = (
    "Lead with the answer or requested text. Keep the response proportionate to the question. "
    "Use headings only when they help navigation. State missing facts instead of inventing them."
)


def load_key():
    key = os.getenv("GEMINI_API_KEY") or os.getenv("GOOGLE_API_KEY")
    if key:
        return key.strip()
    local_env = Path(__file__).resolve().parents[1] / ".env"
    if local_env.is_file():
        for line in local_env.read_text(encoding="utf-8-sig").splitlines():
            name, _, value = line.partition("=")
            if name.strip() in {"GEMINI_API_KEY", "GOOGLE_API_KEY"} and value.strip():
                return value.strip().strip("\"'")
    raise SystemExit("Set GEMINI_API_KEY or use the ignored local .env.")


def sample(connection, key, prompt, guidance):
    payload = {
        "contents": [{"role": "user", "parts": [{"text": prompt}]}],
        "generationConfig": {"temperature": 0.25, "maxOutputTokens": 250},
    }
    if guidance:
        payload["systemInstruction"] = {"parts": [{"text": GUIDANCE}]}
    started = time.perf_counter()
    connection.request(
        "POST",
        f"/v1beta/models/{MODEL}:streamGenerateContent?alt=sse",
        json.dumps(payload),
        {"x-goog-api-key": key, "Content-Type": "application/json"},
    )
    with connection.getresponse() as response:
        if response.status != 200:
            return response.status, "", None, None
        tokens = []
        first = None
        for raw in response:
            if not raw.startswith(b"data: "):
                continue
            candidates = json.loads(raw[6:]).get("candidates", [])
            if candidates:
                for part in candidates[0].get("content", {}).get("parts", []):
                    if part.get("text") and not part.get("thought"):
                        if first is None:
                            first = round((time.perf_counter() - started) * 1000)
                        tokens.append(part["text"])
        return 200, "".join(tokens), first, round((time.perf_counter() - started) * 1000)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--category", choices=[fixture[0] for fixture in FIXTURES])
    parser.add_argument("--guided-only", action="store_true")
    args = parser.parse_args()
    fixtures = [fixture for fixture in FIXTURES if args.category is None or fixture[0] == args.category]
    key = load_key()
    measurements = {False: [], True: []}
    connection = http.client.HTTPSConnection(HOST, timeout=20)
    blocked = False
    try:
        for index, (name, prompt, required) in enumerate(fixtures):
            variants = (True,) if args.guided_only else ((False, True) if index % 2 == 0 else (True, False))
            for guidance in variants:
                status, answer, first, total = sample(connection, key, prompt, guidance)
                mode = "direct-answer guidance" if guidance else "unguided"
                if status != 200:
                    print(f"{name} | {mode} | HTTP {status}")
                    if status in (401, 402, 403, 429):
                        blocked = True
                        break
                    continue
                normalized = re.sub(r"\\(?:d)?frac\{(\d+)\}\{(\d+)\}", r"\1/\2", answer)
                missing = [term for term in required if term.casefold() not in normalized.casefold()]
                print(f"{name} | {mode} | {'FAIL: ' + ', '.join(missing) if missing else 'PASS'}"
                      f" | first {first} ms | total {total} ms | {len(answer)} chars", flush=True)
                if first is not None:
                    measurements[guidance].append((first, total, len(answer), not missing))
            if blocked:
                break
    finally:
        connection.close()
    for guidance, rows in measurements.items():
        if not rows:
            continue
        first, full, size, passed = zip(*rows)
        def p95(values):
            return sorted(values)[math.ceil(0.95 * len(values)) - 1]

        print(f"{'Guided' if guidance else 'Unguided'}: {sum(passed)}/{len(fixtures)} matched "
              f"| first median/P95 {statistics.median(first)}/{p95(first)} ms "
              f"| total median/P95 {statistics.median(full)}/{p95(full)} ms "
              f"| median length {statistics.median(size)} chars")
    return int(blocked or sum(row[3] for row in measurements[True]) != len(fixtures))


if __name__ == "__main__":
    raise SystemExit(main())
