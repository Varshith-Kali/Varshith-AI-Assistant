# Chrome sharing and live response validation

## Chrome entire-screen capture on Windows

Chrome 159.0.8154.113 acquired an actual `getDisplayMedia` monitor track from a localhost test page. The two native test windows were solid green and magenta. Both were initially capture-visible. In the second run, Windows confirmed `WDA_EXCLUDEFROMCAPTURE` on the magenta test window, with the green window as a visible control. The test counted matching colors in frames locally and discarded the frames.

| Capture | Windows affinity, magenta | Green control pixels | Magenta test pixels | Outcome |
|---|---:|---:|---:|---|
| Monitor control | `0x00` | 918 | 884 | Both test windows captured |
| Monitor exclusion | `0x11` | 918 | 0 | Magenta test window omitted |

Chrome tab capture returned a `browser` track of the solid blue test page. Neither desktop marker appeared, including the green control. The automated individual-window test timed out before producing usable frames.

These measurements validate this Chrome monitor-capture path for native test windows. The OpenCluely binary was unavailable on the host. Direct comparison of the pill, Answer Deck, snipper, settings and onboarding surfaces in real shares remains pending. Neither Mercor nor Alignerr hosted the test. Chromium surface selection, OS build, compositor and window attributes can affect the result. [Microsoft window display affinity documentation](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)

Mercor allows AI-generated assessment responses only when the assessment explicitly permits them. Alignerr describes role-specific interviews and assessments. Check the instructions for the actual session. [Mercor assessment rules](https://talent.docs.mercor.com/how-to/assessments#9-restrictions-and-integrity-rules), [Alignerr process](https://www.alignerr.com/process)

## Changes

- Windows keeps capture preference per native window. Initial pill visibility waits for the coordinator to apply window settings. Available Win32 readback detects a mismatch between requested and reported affinity.
- The first answer chunk stays immediate in the deck. Later chunks for the same request are combined within 16 ms and flushed before completion or a chat snapshot. Automated tests cover isolation, immediate first text, terminal ordering and reset.
- Automatic answer guidance puts the answer first and asks the model to use detail in proportion to the question. Gemini and Groq receive a short cooldown after HTTP 401 or 403 in the app, avoiding repeated calls while another enabled route can answer. Saving a credential clears that provider's cooldown.

## Gemini live category checks

A small direct-API fixture tested meetings, technical explanations, fictional interview practice, business updates, learning, presentations, coding, brainstorming and unstructured questions. A response passed when it included the fixture's expected fact or format markers. The test used standard streaming, a reusable HTTP connection and no web tools. A guided unstructured request received HTTP 429 during the paired run and succeeded as one later standalone sample.

| Direct API mode | Markers matched | Median first text | Median total | Median answer size |
|---|---:|---:|---:|---:|
| Existing provider behavior without added guidance | 8/9 | 903 ms | 1,453 ms | 801 characters |
| Direct-answer guidance | 9/9 | 890 ms | 1,317 ms | 222 characters |

The small sample shows shorter answers and a lower median total for these prompts. The measurements cover direct provider requests, with substantial variation across prompts. The unguided learning answer missed a literal answer marker. That is a fixture score, independent of any judgment about whether an equivalent expression was valid. Reproduce with `python scripts/check-response-categories.py`.

## Groq direct checks

Groq's authenticated list returned HTTP 200 on this pass and listed all three relevant models. The previous HTTP 403 did not recur. Each row below represents one synthetic input and validates the direct provider path.

| Path | Model | Verified result | First text | Complete |
|---|---|---|---:|---:|
| Fast text | `qwen/qwen3.8-27b` | Matched requested word | 120 ms | 120 ms |
| Reasoning | `openai/gpt-oss-120b` | Matched the idempotency and duplicate-charge markers | 252 ms | 343 ms |
| Vision | `qwen/qwen3.8-27b` | Identified dominant color of synthetic PNG | 308 ms | 313 ms |
| Transcription | `whisper-large-v3-turbo` | Matched the expected terms in generated speech | Batch | 248 ms |

## Regression and remaining scope

Svelte diagnostics passed, all 64 Vitest tests passed and Vite built the frontend. Cargo formatting and manifest metadata passed. The Rust test command stopped at dependency compilation because `link.exe` is unavailable. Native startup, Auto-Watch, click-through, panic wipe, typing, microphone, loopback, screen and region capture, OCR, native streaming and remote participants still require a build and a controlled call test.
