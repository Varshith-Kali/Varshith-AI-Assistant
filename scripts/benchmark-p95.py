#!/usr/bin/env python3
"""Multi-sample Median & P95 streaming latency benchmark for OpenCluely V2.

Uses live `.env` keys (never prints keys) and measures Time-To-First-Token (TTFT) and
total streaming duration across N samples per model under identical prompt conditions.
"""

import json
import os
import statistics
import time
import urllib.request

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ENV_PATH = os.path.join(REPO_ROOT, ".env")
PROMPT = "In 1 short sentence, what does HTTP 429 mean?"
SAMPLES = 5


def load_env():
    env = dict(os.environ)
    with open(ENV_PATH, "r", encoding="utf-8") as f:
        for line in f:
            s = line.strip()
            if s and not s.startswith("#") and "=" in s:
                k, v = s.split("=", 1)
                val = v.strip().strip('"').strip("'")
                if val:
                    env[k.strip()] = val
    return env


def p95(values):
    if not values:
        return None
    s = sorted(values)
    idx = min(len(s) - 1, max(0, int(round(0.95 * (len(s) - 1)))))
    return s[idx]


def sample_groq(key, model):
    body = json.dumps({
        "model": model,
        "messages": [{"role": "user", "content": PROMPT}],
        "temperature": 0.1,
        "max_tokens": 120,
        "stream": True,
    }).encode("utf-8")
    req = urllib.request.Request(
        "https://api.groq.com/openai/v1/chat/completions",
        data=body,
        headers={
            "Authorization": f"Bearer {key}",
            "Content-Type": "application/json",
            "User-Agent": "OpenCluely-P95Bench/2.1",
        },
        method="POST",
    )
    t0 = time.perf_counter()
    ttft = None
    with urllib.request.urlopen(req, timeout=20) as resp:
        for raw in resp:
            line = raw.decode("utf-8", errors="ignore").strip()
            if not line.startswith("data:"):
                continue
            d = line[5:].strip()
            if d == "[DONE]":
                break
            try:
                obj = json.loads(d)
                if obj["choices"][0]["delta"].get("content") and ttft is None:
                    ttft = (time.perf_counter() - t0) * 1000
            except Exception:
                continue
    total = (time.perf_counter() - t0) * 1000
    return ttft, total


def sample_gemini(key, model):
    body = json.dumps({
        "contents": [{"role": "user", "parts": [{"text": PROMPT}]}],
        "generationConfig": {"temperature": 0.1, "maxOutputTokens": 120},
    }).encode("utf-8")
    req = urllib.request.Request(
        f"https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse",
        data=body,
        headers={
            "x-goog-api-key": key,
            "Content-Type": "application/json",
            "User-Agent": "OpenCluely-P95Bench/2.1",
        },
        method="POST",
    )
    t0 = time.perf_counter()
    ttft = None
    with urllib.request.urlopen(req, timeout=20) as resp:
        for raw in resp:
            line = raw.decode("utf-8", errors="ignore").strip()
            if not line.startswith("data:"):
                continue
            d = line[5:].strip()
            if not d:
                continue
            try:
                obj = json.loads(d)
                parts = obj.get("candidates", [{}])[0].get("content", {}).get("parts", [])
                if any(p.get("text") and not p.get("thought") for p in parts) and ttft is None:
                    ttft = (time.perf_counter() - t0) * 1000
            except Exception:
                continue
    total = (time.perf_counter() - t0) * 1000
    return ttft, total


def run_series(label, fn):
    ttfts, totals, errs = [], [], 0
    for _ in range(SAMPLES):
        try:
            t, tot = fn()
            if t is not None:
                ttfts.append(t)
            totals.append(tot)
        except Exception:
            errs += 1
    ttft_med = f"{int(statistics.median(ttfts))}ms" if ttfts else "-"
    ttft_p95 = f"{int(p95(ttfts))}ms" if ttfts else "-"
    tot_med = f"{int(statistics.median(totals))}ms" if totals else "-"
    tot_p95 = f"{int(p95(totals))}ms" if totals else "-"
    print(f"  {label:30s} | ok={SAMPLES - errs}/{SAMPLES} | TTFT med={ttft_med:>6s} p95={ttft_p95:>6s} | Total med={tot_med:>6s} p95={tot_p95:>6s}")


def main():
    env = load_env()
    print(f"=== P95 STREAMING BENCHMARK (n={SAMPLES} samples each, cold TCP per call) ===")
    run_series("groq/qwen/qwen3.8-27b", lambda: sample_groq(env["GROQ_API_KEY"], "qwen/qwen3.8-27b"))
    run_series("groq/openai/gpt-oss-120b", lambda: sample_groq(env["GROQ_API_KEY"], "openai/gpt-oss-120b"))
    run_series("gemini/gemini-3.1-flash-lite", lambda: sample_gemini(env["GEMINI_API_KEY"], "gemini-3.1-flash-lite"))
    run_series("gemini/gemini-3.5-flash-lite", lambda: sample_gemini(env["GEMINI_API_KEY"], "gemini-3.5-flash-lite"))


if __name__ == "__main__":
    main()
