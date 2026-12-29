# Windows voice to answer validation

The Windows QA build used System Audio Only, local Whisper Base English, live captions, a 1,800 ms pause setting and Mixed Technical vocabulary. A test harness played public speech through the Windows output, clicked the rendered answer controls and inspected the streamed response and completed chat entry. Each request used a fresh QA chat. The test used real Gemini and Groq requests. The local profile contained no resume.

## Timing in seconds

The clock starts at the end of playback. Each cell gives time to click, approximate time to first rendered text and time to a completed entry. Polling adds overhead. Each row is one trial per provider.

| Clip and action | Gemini 3.5 Flash Lite | Groq Qwen 3.8 27B |
| --- | --- | --- |
| Agentic AI at 1.28x, Answer | 2.79 / 7.97 / 8.05 | 2.73 / 3.07 / 3.22 |
| Kubernetes and Docker, Answer | 3.25 / 5.09 / 5.51 | 3.01 / 3.22 / 3.49 |
| Agentic AI with 2.05 s internal pause, Answer | 1.62 / 9.82 / 10.00 | 1.47 / 1.81 / 2.10 |
| OWASP Top 10, Answer | 2.88 / 4.76 / 5.06 | 2.69 / 2.96 / 3.11 |
| Agentic AI at 0.78x, immediate click | 0.01 / 2.36 / 2.54 | 0.01 / 0.29 / 0.43 |
| Agentic AI at 1.28x, Answer draft | 0.02 / 3.19 / 3.44 | 0.03 / 0.34 / 0.53 |

The fast draft test required an exact normalized match before clicking. People need time to read and click. Provider load varied, and a baseline Gemini stream returned UNAVAILABLE after partial output. The timing difference includes provider variance. No automatic draft submission is enabled.

## Accuracy and limitations

- The first five rows contain ten transcripts of three distinct clips, including repetitions at different speeds. Comparing lowercase word and digit tokens against the corresponding spoken excerpts yielded four word edits across 162 reference words (2.47% WER). Both Kubernetes runs changed the grammar of the question but kept the technical meaning. This small targeted sample cannot establish general accuracy.
- All ten responses addressed the main question. Both providers distinguished container tooling from orchestration. Both explained the purpose of the OWASP Top 10, but neither gave the exact current organization name. The [official name](https://owasp.org/about/) is Open Worldwide Application Security Project. Verify proper names independently.
- In separate truncation tests both providers requested clarification when only a generic question opening remained. A mid-word cut produced plausible different endings and confident answers. Check the draft or use Edit if speech cuts out.
- The baseline used a shorter AI-only hint list. Both baseline OWASP captions missed the acronym. The new run used Mixed Technical, so the improvement cannot be attributed to spelling normalization alone.
- No physical microphone, overlapping live callers, Bluetooth handoff or multi-hour call was tested in this run.

## Sources

- [NIST agentic AI webinar](https://www.nist.gov/video/nist-information-technology-laboratory-ai-webinar-series-building-measurement-probes-agentic)
- [Talk Python episode 126](https://talkpython.fm/episodes/show/126/kubernetes-for-pythonistas) around 09:54
- [Talk Python episode 545](https://talkpython.fm/episodes/show/545/owasp-top-10-2025-list-for-python-devs) around 07:12
- [OWASP Top 10](https://owasp.org/www-project-top-ten/)
- [Kubernetes overview](https://kubernetes.io/docs/concepts/overview/what-is-kubernetes/)

## Installed Windows 2.1.8 release check

The installed release executable matched the production build apart from the NSIS bundle marker. The same playback method used a temporary empty profile and real provider requests. Times below are seconds from playback ending to completion, including transcription and automated button clicks.

| Scenario | Gemini | Groq |
| --- | ---: | ---: |
| Fast speech | 7.53 | 4.66 |
| Kubernetes and Docker | 9.29 | 3.63 |
| Internal pause | 9.22 on replay | 2.25 |
| OWASP Top 10 | 7.29 | 3.26 |
| Slow speech with Answer draft | 5.27 | 0.39 |

Nine of ten streams completed on the first attempt. Gemini returned UNAVAILABLE mid-stream on the pause test. A separate replay succeeded. Review last restored the completed question during new speech. Both providers addressed the central questions, though Groq used the former name of OWASP. These measurements cover three distinct recorded excerpts and do not predict latency on every device or provider load.
