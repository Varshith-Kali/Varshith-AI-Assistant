# Native Windows validation

## Toolchain and startup

Visual Studio 2022 Build Tools installed MSVC 14.44. The combined installer ended with a redistributable log error and the separate SDK installer also failed. The build uses that installed compiler and linker, Microsoft SDK 10.0.26100 headers, libraries and resource tools from Microsoft NuGet packages, and the matching MSVC desktop runtime libraries from Microsoft's Visual Studio catalog. A statically linked Rust executable ran successfully. The project build and development scripts now load the developer environment and can use the local SDK cache.

The first native launch exposed a startup race where the WebView called `get_app_state` before Tauri managed the state. The app now initializes backend state before creating its WebViews. The subsequent QA build launched successfully. Native testing used a separate `dev.opencluely.qa` profile and controlled fixtures.

The standard optimized Windows build completed in 17 minutes 37 seconds and produced `src-tauri/target/release/opencluely.exe` at 22,732,800 bytes. The release process responded and displayed the Setup window. The build emitted warnings about missing MSVC runtime debug symbols and completed successfully. The QA measurements below were collected with the isolated native build.

The standard release completed onboarding and was restarted using the normal app profile. Capture exclusion and resume retrieval were confirmed after restart. The local Whisper Base English and Silero VAD files are present. The release passed its live route checks with credentials read from Windows Credential Manager, without provider keys in the process environment. Only a synthetic connection prompt was sent for these checks.

## Actual OpenCluely windows in Chrome

Chrome 159.0.8154.113 sent an entire-screen share from a local test page through a WebRTC loopback peer connection. Each row shows the maximum matching pixels in receiver frames using a marker rendered inside the **actual OpenCluely WebView**. Each visible baseline used the same surface with exclusion off.

| OpenCluely window | Exclusion off | Switched on during existing share | New share with exclusion already on |
|---|---:|---:|---:|
| Command Pill | 1,639 | 1,656 old-marker pixels | 0 |
| Answer Deck | 32,653 | 32,742 old-marker pixels | 0 |
| Region Snipper | 123,867 | 124,297 old-marker pixels | 0 |
| Preferences | 36,082 | 36,481 old-marker pixels | 0 |
| Onboarding | 30,917 | 31,025 old-marker pixels | 0 |

**All five windows passed when exclusion was enabled before sharing. All five retained the old frame when toggled on during an existing share.** The test changed the marker from magenta to cyan at the toggle. The receiver retained magenta and returned zero cyan in the sampled frames. Do not rely on enabling the option during an active share to remove previously visible content. Settings now tells users to restart an active share and check the preview. The evidence applies to this local Chrome monitor-capture configuration. No external assessment or meeting site was tested.

Separate headed Chrome tab and Chrome window shares were tested through a local WebRTC receiver. Chrome reported `browser` and `window` respectively. Windows reported that the Answer Deck was visible and had `WDA_EXCLUDEFROMCAPTURE` set before and after frame sampling. The receiver showed the green browser fixture in both modes, with 129,600 matching pixels for the tab and 116,160 for the window. Each had zero magenta pixels from the Answer Deck. See [the scoped sharing fixture](../scripts/check-native-chrome-scopes.py).

## Live responses measured inside the app

Three short requests per provider used isolated routes. Every response streamed into the Answer Deck, rendered the expected text and saved to its chat. Timings start just before dispatch. P95 is the maximum at this sample size.

| Provider | Valid | First streamed chunk median / P95 | Expected text visible median / P95 | Request complete median / P95 |
|---|---:|---:|---:|---:|
| Gemini 3.5 Flash-Lite | 3/3 | 1,441 / 1,468 ms | 1,530 / 1,534 ms | 1,540 / 1,550 ms |
| Groq Qwen 3.8 27B | 3/3 | 138 / 330 ms | 153 / 354 ms | 170 / 369 ms |

Separate five-sample direct provider baselines measured Gemini 3.5 Flash-Lite at 991 ms median first text and 1,137 ms median total, and Groq Qwen at 216 ms and 267 ms. The direct and desktop runs had different fixtures. See the [response-category report](chrome-sharing-and-response-validation.md) for the nine-category Gemini results and direct Groq reasoning, vision and Whisper checks.

One additional connection check per provider in the standard release completed in 4,340 ms for Gemini and 331 ms for Groq. These are single total times and reflect the variability of live requests.

## Native feature checks

- Passed live native full-screen and region capture, local Windows OCR, and provider answers from a controlled full-screen fixture. Repeating the same frames skipped duplicate inference. A real Live Watch timer also captured the fixture and produced a streamed answer.
- Passed image drop through both OCR and the vision path. Text drop read the correct fixture.
- Passed native microphone startup and stop with offline STT selected. Offline Whisper, Groq Whisper and Gemini Live each recognized the controlled speaker loopback sentence. Elapsed times including playback and drain were 8.6 s, 9.6 s and 10.5 s respectively.
- Passed the Settings global shortcut registration check, HUD hide and restore, click-through toggling, Answer Deck, Snipper and Preferences commands, scoped chat deletion, persistence after process restart, and panic wipe in the QA profile.
- Passed profile save and read, knowledge creation, lookup and deletion, and cancellation of an active provider request.
- Preferences reset restored the expected settings in the QA profile, and native log retrieval returned entries. Starting the QA executable a second time reused the running process. Live GitHub repository statistics returned successfully and the updater check reported up to date.
- Auto-Type placed the expected text into a focused native test editor. Tap-to-Type installed its Windows keyboard hook and honored cancellation. Physical per-key Tap-to-Type and device-disconnect recovery remain unverified.
- The Rust suite passed 150 tests. The normally ignored Gemini Live test also passed when run separately with a generated WAV and live credentials. Frontend diagnostics had zero errors and warnings, and Vitest passed all 64 tests.

The capture fixture, native IPC, response and audio checks are in [scripts/check-native-chrome-share.py](../scripts/check-native-chrome-share.py) and [scripts/check-native-desktop.py](../scripts/check-native-desktop.py).

## GitHub feature coverage

| Feature | Windows evidence and remaining scope |
|---|---|
| Capture exclusion and non-activating overlay | Chrome tab, Chrome window, and fresh entire-screen capture checked. Enabling exclusion during an existing monitor share can leave an earlier frame visible. Focus and capture behavior on third-party services and macOS was not tested. |
| Provider routing and live responses | Gemini and Groq are enabled and live. The other five exposed provider types require their own setup and live validation. |
| Offline and cloud audio | Local Whisper, Groq Whisper, and Gemini Live passed controlled speaker tests. Microphone start and stop passed. Two-device recovery, long session renewal, and download pause and resume were not tested end to end. |
| Snap, snip, OCR, vision and Live Watch | All passed with controlled Windows fixtures. Multiple physical monitors were not tested. Live Watch is available on demand. |
| Code sidebar and typing | Auto-Type passed against a local editor. Experimental Tap-to-Type arming and cancellation passed. Physical key-by-key operation and administrator-window fallback were not verified. |
| Drag and drop, chats and profile | Text and image drop, chat persistence, profile storage, and local resume retrieval passed. Relevant resume excerpts may accompany cloud requests when knowledge retrieval is enabled. |
| Help, logging, updates and release distribution | Settings reset, log retrieval, live GitHub statistics and the updater check passed. Signed updater installation, rollback, and settings retention across an installed update were not tested end to end. |

The local README now describes capture exclusion and updater support within these limits. [Upstream GitHub README](https://github.com/TechyCSR/OpenCluely)

### Required Windows capture exclusion

The Windows build now overrides legacy or incoming settings that try to turn off capture exclusion. Each window is verified before it is shown, and an affinity failure leaves the window hidden. Native QA verified that an attempt to disable the setting was ignored and that all five OpenCluely windows reported exclusion while visible. Chrome and Edge tab receiver frames showed the test page and zero Answer Deck marker pixels. Comet's tab-share preview excluded the verified visible Answer Deck marker. The local Comet capture showed 126,614 green test pixels and zero magenta pixels. A local GDI desktop screenshot also contained zero marker pixels. The current window and entire-screen browser retests did not show the positive-control pixels. The earlier Chrome receiver results above remain evidence for that prior setup. Windows display affinity covers supported capture APIs. [Microsoft display affinity documentation](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)

### Answer Deck receiver retest

The Windows build at commit `02be376` passed browser-tab, application-window, and full-screen sharing in both Chrome and Microsoft Edge. The test confirmed `WDA_EXCLUDEFROMCAPTURE` on the visible Answer Deck and checked the other end of a local WebRTC connection. All six receiver checks showed the green control and zero magenta Answer Deck pixels. Chrome also passed when the Answer Deck was reopened during an active full-screen share.

The isolated Comet fixture timed out during launch on this build. The Comet tab result above applies to the earlier build. These receiver tests cover the browser and sharing modes named here. Other capture apps and operating systems require separate verification. [Microsoft display affinity documentation](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)

## Windows Bluetooth audio routing

System Audio follows the Windows default playback endpoint. The audio worker reopens capture when that endpoint changes and retries when Windows temporarily has no usable endpoint. Microphone capture follows the default recording endpoint independently. Choose the system default output in meeting apps that offer a separate audio setting.

A Windows native test used a connected Bluetooth headset and the laptop speakers. Offline Whisper produced final transcripts on the headset, the speakers, and the headset again during a single listening session. Both switches reopened capture in about 1.5 seconds, including verification of the Windows setting. The optimized release repeated the live switches in Dual mode in 1.20 and 1.34 seconds while the default microphone was also open. Groq Whisper and Gemini Live transcribed the synthetic fixture through Bluetooth in the native test build. Temporary endpoint loss and recovery timeout passed automated tests. Physical headset power-off and reconnection were not exercised.
