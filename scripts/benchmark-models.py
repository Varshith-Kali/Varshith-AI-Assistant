#!/usr/bin/env python3
"""Live Gemini & Groq free-tier model benchmark for OpenCluely V2.

Reads GEMINI_API_KEY and GROQ_API_KEY from `.env` (or process env vars) WITHOUT printing keys.
Measures real end-to-end latency, HTTP status, rate-limit headers, and streaming TTFT.
"""

import json
import os
import sys
import time
import urllib.error
import urllib.request

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ENV_PATH = os.path.join(REPO_ROOT, ".env")

PROMPT = "In 1 concise sentence, explain the difference between STRIDE spoofing and tampering."


def load_env():
    env = dict(os.environ)
    if os.path.isfile(ENV_PATH):
        with open(ENV_PATH, "r", encoding="utf-8") as f:
            for line in f:
                s = line.strip()
                if not s or s.startswith("#") or "=" not in s:
                    continue
                k, v = s.split("=", 1)
                k = k.strip()
                v = v.strip().strip('"').strip("'")
                if v and not env.get(k):
                    env[k] = v
    return env


def bench_groq(api_key: str, model: str):
    url = "https://api.groq.com/openai/v1/chat/completions"
    body = json.dumps({
        "model": model,
        "messages": [{"role": "user", "content": PROMPT}],
        "temperature": 0.2,
        "max_tokens": 160,
        "stream": True,
    }).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=body,
        headers={
            "Authorization": f"Bearer {api_key}",
            "Content-Type": "application/json",
            "User-Agent": "OpenCluely-Bench/2.1",
        },
        method="POST",
    )
    t0 = time.perf_counter()
    ttft_ms = None
    chunks = []
    try:
        with urllib.request.urlopen(req, timeout=25) as resp:
            rl_req = resp.headers.get("x-ratelimit-limit-requests", "?")
            rl_tok = resp.headers.get("x-ratelimit-limit-tokens", "?")
            for raw_line in resp:
                line = raw_line.decode("utf-8", errors="ignore").strip()
                if not line.startswith("data:"):
                    continue
                data_str = line[5:].strip()
                if data_str == "[DONE]":
                    break
                try:
                    obj = json.loads(data_str)
                    delta = obj["choices"][0]["delta"].get("content") or ""
                    if delta:
                        if ttft_ms is None:
                            ttft_ms = int((time.perf_counter() - t0) * 1000)
                        chunks.append(delta)
                except Exception:
                    continue
            total_ms = int((time.perf_counter() - t0) * 1000)
            text = "".join(chunks).replace("\n", " ").strip()[:85]
            return ("OK", ttft_ms, total_ms, f"req={rl_req} tok={rl_tok}", text)
    except urllib.error.HTTPError as e:
        total_ms = int((time.perf_counter() - t0) * 1000)
        err = e.read().decode("utf-8", errors="ignore").replace("\n", " ")[:120]
        return (f"HTTP {e.code}", None, total_ms, "", err)
    except Exception as e:
        total_ms = int((time.perf_counter() - t0) * 1000)
        return ("ERR", None, total_ms, "", str(e)[:100])


def bench_gemini(api_key: str, model: str):
    url = f"https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse"
    body = json.dumps({
        "contents": [{"role": "user", "parts": [{"text": PROMPT}]}],
        "generationConfig": {"temperature": 0.2, "maxOutputTokens": 160},
    }).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=body,
        headers={
            "x-goog-api-key": api_key,
            "Content-Type": "application/json",
            "User-Agent": "OpenCluely-Bench/2.1",
        },
        method="POST",
    )
    t0 = time.perf_counter()
    ttft_ms = None
    chunks = []
    try:
        with urllib.request.urlopen(req, timeout=25) as resp:
            for raw_line in resp:
                line = raw_line.decode("utf-8", errors="ignore").strip()
                if not line.startswith("data:"):
                    continue
                data_str = line[5:].strip()
                if not data_str:
                    continue
                try:
                    obj = json.loads(data_str)
                    parts = obj.get("candidates", [{}])[0].get("content", {}).get("parts", [])
                    for p in parts:
                        if p.get("thought"):
                            continue
                        txt = p.get("text", "")
                        if txt:
                            if ttft_ms is None:
                                ttft_ms = int((time.perf_counter() - t0) * 1000)
                            chunks.append(txt)
                except Exception:
                    continue
            total_ms = int((time.perf_counter() - t0) * 1000)
            text = "".join(chunks).replace("\n", " ").strip()[:85]
            return ("OK", ttft_ms, total_ms, "", text)
    except urllib.error.HTTPError as e:
        total_ms = int((time.perf_counter() - t0) * 1000)
        err = e.read().decode("utf-8", errors="ignore").replace("\n", " ")[:120]
        return (f"HTTP {e.code}", None, total_ms, "", err)
    except Exception as e:
        total_ms = int((time.perf_counter() - t0) * 1000)
        return ("ERR", None, total_ms, "", str(e)[:100])


def main():
    env = load_env()
    groq_key = env.get("GROQ_API_KEY", "")
    gemini_key = env.get("GEMINI_API_KEY", "")

    if groq_key:
        print("=== GROQ STREAMING BENCHMARK ===")
        for model in ["openai/gpt-oss-20b", "openai/gpt-oss-120b", "qwen/qwen3.8-27b"]:
            status, ttft, total, rl, preview = bench_groq(groq_key, model)
            ttft_s = f"{ttft}ms" if ttft is not None else "-"
            print(f"  {model:24s} | {status:8s} | TTFT={ttft_s:>7s} | total={total:5d}ms | {rl:20s} | {preview}")
    else:
        print("GROQ_API_KEY not set; skipping Groq.")

    print()
    if gemini_key:
        print("=== GEMINI STREAMING BENCHMARK ===")
        candidates = [
            "gemini-2.5-flash-lite",
            "gemini-2.5-flash",
            "gemini-3.1-flash-lite",
            "gemini-3.5-flash-lite",
            "gemini-3.5-flash",
            "gemini-3.8-flash",
            "gemini-4-hydrogen",
        ]
        for model in candidates:
            status, ttft, total, _rl, preview = bench_gemini(gemini_key, model)
            ttft_s = f"{ttft}ms" if ttft is not None else "-"
            print(f"  {model:24s} | {status:8s} | TTFT={ttft_s:>7s} | total={total:5d}ms | {preview}")
    else:
        print("GEMINI_API_KEY not set; skipping Gemini.")


if __name__ == "__main__":
    sys.exit(main())
