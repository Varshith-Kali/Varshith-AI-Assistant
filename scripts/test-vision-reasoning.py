#!/usr/bin/env python3
"""Verifies Gemini 3.1 Flash-Lite vision and Groq openai/gpt-oss-120b reasoning with `.env` keys."""

import base64
import json
import os
import struct
import time
import urllib.request
import zlib

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ENV_PATH = os.path.join(REPO_ROOT, ".env")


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


def solid_png(w=16, h=16, rgb=(220, 30, 30)):
    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    raw = b"".join(b"\x00" + bytes(rgb) * w for _ in range(h))
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw))
        + chunk(b"IEND", b"")
    )


def main():
    env = load_env()

    # 1. Gemini 3.1 Flash-Lite Vision test
    b64 = base64.b64encode(solid_png()).decode("ascii")
    g_url = "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.1-flash-lite:generateContent"
    g_body = json.dumps({
        "contents": [{
            "role": "user",
            "parts": [
                {"text": "What single color is this image? Reply in one word."},
                {"inline_data": {"mime_type": "image/png", "data": b64}},
            ],
        }]
    }).encode("utf-8")
    t0 = time.perf_counter()
    req = urllib.request.Request(
        g_url,
        data=g_body,
        headers={
            "x-goog-api-key": env["GEMINI_API_KEY"],
            "Content-Type": "application/json",
            "User-Agent": "OpenCluely-Bench/2.1",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=20) as r:
        data = json.loads(r.read().decode("utf-8"))
    g_ms = int((time.perf_counter() - t0) * 1000)
    g_txt = data["candidates"][0]["content"]["parts"][0]["text"].strip()
    print(f"GEMINI VISION (gemini-3.1-flash-lite): OK | {g_ms}ms | reply={g_txt!r}")

    # 2. Groq qwen/qwen3.8-27b Fast Technical Answer
    q_url = "https://api.groq.com/openai/v1/chat/completions"
    q_body = json.dumps({
        "model": "qwen/qwen3.8-27b",
        "messages": [{"role": "user", "content": "Give 2 mitigations for prompt injection in a RAG assistant. Max 25 words."}],
        "max_tokens": 120,
    }).encode("utf-8")
    t0 = time.perf_counter()
    req = urllib.request.Request(
        q_url,
        data=q_body,
        headers={
            "Authorization": f"Bearer {env['GROQ_API_KEY']}",
            "Content-Type": "application/json",
            "User-Agent": "OpenCluely-Bench/2.1",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=20) as r:
        data = json.loads(r.read().decode("utf-8"))
    q_ms = int((time.perf_counter() - t0) * 1000)
    q_txt = data["choices"][0]["message"]["content"].replace("\n", " ").strip()
    print(f"GROQ FAST (qwen/qwen3.8-27b): OK | {q_ms}ms | reply={q_txt!r}")

    # 3. Groq openai/gpt-oss-120b Deeper Reasoning
    r_body = json.dumps({
        "model": "openai/gpt-oss-120b",
        "messages": [{"role": "user", "content": "Give 2 concrete mitigations for prompt injection in a RAG security assistant. Max 30 words."}],
        "max_tokens": 300,
    }).encode("utf-8")
    t0 = time.perf_counter()
    req = urllib.request.Request(
        q_url,
        data=r_body,
        headers={
            "Authorization": f"Bearer {env['GROQ_API_KEY']}",
            "Content-Type": "application/json",
            "User-Agent": "OpenCluely-Bench/2.1",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=20) as r:
        data = json.loads(r.read().decode("utf-8"))
    r_ms = int((time.perf_counter() - t0) * 1000)
    r_txt = data["choices"][0]["message"]["content"].replace("\n", " ").strip()
    print(f"GROQ REASONING (openai/gpt-oss-120b): OK | {r_ms}ms | reply={r_txt!r}")


if __name__ == "__main__":
    main()
