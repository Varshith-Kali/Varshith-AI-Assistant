<div align="center">

# Varshith AI Assistant

**A local-first AI desktop copilot.**

Built with **Tauri v2, Rust, and Svelte 5**. OpenCluely supports OS-level capture exclusion, offline microphone and speaker transcription, native OCR, a code sidebar, and optional typing controls. See the [Windows validation results](reports/native-windows-validation.md) for capture coverage and measured response times.

<p>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-111111?style=for-the-badge&labelColor=000000" alt="MIT License" /></a>
</p>

<a href="#download"><b>Windows download</b></a> &nbsp;|&nbsp;
<a href="#personalize-your-profile"><b>Profile setup</b></a> &nbsp;|&nbsp;
<a href="#whats-new-in-v2"><b>What's New in V2</b></a> &nbsp;|&nbsp;
<a href="#keyboard-shortcuts"><b>Shortcuts</b></a> &nbsp;|&nbsp;
<a href="#build-from-source"><b>Build From Source</b></a> &nbsp;|&nbsp;
<a href="CONTRIBUTING.md"><b>Contributing</b></a> &nbsp;|&nbsp;
<a href="https://x.com/OpenCluely"><b>X (OpenCluely)</b></a>

</div>

---

## Demo

https://github.com/user-attachments/assets/896a7140-1e85-405d-bfbe-e05c9f3a816b

---

## Transcribing a call on Windows

In **Settings > Audio & Whisper**, choose **System Audio Only** for the other side of a call. Keep the meeting app on the same output device as Windows. Use **Both** if you also want your microphone transcribed. Get consent before transcribing calls.

For English, start with local Whisper Base English and enable live captions. In **Speech vocabulary**, choose a preset when the field is empty, then edit the comma-separated terms for the call. Clear the field to switch presets. A focused list often works better for uncommon acronyms. Hints can also bias unrelated speech. Check names and technical terms before relying on a transcript.

Choose **Answer** after a question finishes, or **Edit** to correct the transcript first. While someone is speaking, **Answer draft** sends the words currently shown, which may still change. Use **Review last** to open the previous completed question while the next one is being transcribed. Reviewing a question does not send it.

See the [voice and answer validation report](reports/live-voice-validation.md) for measured response times and known limitations.

## What It Is

This general-purpose edition of [OpenCluely V2](https://github.com/TechyCSR/OpenCluely) is an open-source desktop assistant for interview practice, live debugging, meetings, and everyday development. New installations start with an empty profile.

The app stores your API keys in **Windows Credential Manager** or **macOS Keychain** and saves chats on your device. Requests to a cloud provider can include prompts, enabled context, and any screen or audio content sent through that provider's features. Provider accounts, quotas, and charges depend on the service. Use Ollama and local Whisper for local inference and transcription.

---

## What's New in V2

Compared to the [v1 Electron edition (`v1` branch)](https://github.com/TechyCSR/OpenCluely/tree/v1), **V2** is a native **Rust + Tauri v2** rebuild:

| Area | OpenCluely v1 ([`v1`](https://github.com/TechyCSR/OpenCluely/tree/v1)) | **OpenCluely V2** |
| :--- | :--- | :--- |
| **Desktop Runtime** | Heavy Electron + Chromium bundle | **Tauri v2 + Rust + Svelte 5** |
| **Screen-Share Stealth** | Basic content protection | **Capture Hiding (`WDA_EXCLUDEFROMCAPTURE` / `NSWindowSharingNone`) + Non-Focus Mode** |
| **Audio & Voice** | Python Whisper CLI / Azure | **Dual Capture (WASAPI / CoreAudio + ScreenCaptureKit) + Silero VAD v5 + `whisper.cpp`** |
| **Screen Reading** | Full JPEG upload only | **Cursor-Monitor Snap + Region Snip + Native OCR (Windows OCR / Apple Vision) + Vision Fallback** |
| **AI Providers (BYOK)** | Gemini primary | **7 Providers With Auto Failover** (Gemini, Groq, OpenRouter, OpenAI, Claude, Ollama, Custom) |
| **Code Workflow** | Inline Markdown blocks | **Dedicated Code Sidebar (Comment-Free) + Auto-Type (`Play` / `Pause` / `End`) + Tap-to-Type** |
| **Chat & Updates** | In-memory single view, manual updates | **Saved multi-chat sessions and release downloads** |
| **Setup & Runtime** | Required Node/Python setup | **Self-contained C++ runtime, silent WebView2 check, bundled Inter font** |

---

## Core Highlights

- **Capture Exclusion & Non-Activating Mode:** On Windows, capture exclusion is always enabled. OpenCluely keeps a window hidden when Windows cannot verify protection. Capture behavior depends on the share source and capture software. Check the receiver view and use `Ctrl+Shift+V` to hide or restore the HUD.
- **Offline Dual Audio + Smart Captions:** Listens to your mic and speaker loopback together (WASAPI on Windows, CoreAudio + ScreenCaptureKit on macOS). Local Whisper models (`Base`, `Small`, `Large v3 Turbo`) run on CPU with Pause/Resume/Cancel downloads and $0 voice bills, plus automatic trailing-sentence drain when you stop (`Alt+R` / `Ctrl+Option+R`).
- **Gemini Live Real-Time Voice (Optional):** Pick **Gemini Live (Real-Time)** in **Settings -> Audio & Whisper** to stream audio to Google's `gemini-3.5-transcribe-live` model with your existing Gemini key. Captions update while people speak, your mic and the speaker audio each get their own session (so labels stay correct), short pauses join into one question, and sessions renew before Google's 10-minute limit.
- **Cursor-Monitor Snap, Region Snip & Live Watch:** Hit `Ctrl+Space` to snap the monitor under your cursor (or `Ctrl+Shift+A` to drag a region). Native OCR (Windows OCR / Apple Vision) reads text in milliseconds before falling back to vision for diagrams. Need hands-free tracking? Toggle **Live Watch** for automatic interval checks.
- **Clean Code Sidebar, Auto-Type & Tap-to-Type:** Moves code blocks into a right-hand sidebar stripped of comments. Use humanized **Auto-Type** (with live countdown + `Play`, `Pause`, `End`/`Esc`), or flip on **Tap-to-Type** *(Experimental)* to type one character of the solution per key tap at your own pace. Administrator windows blocked by UIPI fall back to auto-clipboard + `Ctrl+V`.
- **Saved Multi-Chat Sessions (`< >`):** Every Snap, Snip, Voice turn, Dropped File, and follow-up lands in your active chat. Hop between chats with `< >`, start `+ New Chat`, or wipe an active session anytime.
- **Drag-and-Drop Solving & Profile Context:** Drop screenshots (`.png`, `.jpg`, `.webp`) or code/text files straight onto the pill or Answer Box, or drop a `.txt`/`.md` resume in Preferences to tailor behavioral answers.
- **Guide, Logs & Honest UI:** Filterable live logs (`ALL`, `ERROR`, `WARN`, `INFO`) in **Preferences -> Guide & Logs**, plain-English `(i)` tooltips across settings, one-click **Reset Defaults**, and live repo stats in **About**.

---

## Download

**[Download for Windows 10 or 11 (x64)](https://github.com/Varshith-Kali/Varshith-AI-Assistant/releases/latest/download/OpenCluely-Windows-x64-Setup.exe)**

Run the installer, then open **OpenCluely** from the Windows Start menu. Required capture exclusion needs Windows 10 version 2004 or newer, or Windows 11. The installer is unsigned. [Microsoft’s capture-exclusion requirements](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)

## Personalize your profile

1. In **Preferences → AI Models**, add your provider key and use **Test** to check the connection.
2. Open **Preferences → Skills & Profile**. Paste your resume text or drop a `.txt` or `.md` resume onto the profile panel. Review the text and save it. For a PDF resume, copy the text into the resume field.
3. Enter your target role, job description, and response preferences. In **Personal knowledge**, add or import project notes or other reference material. Enable retrieval if you want the assistant to use it.

Profile and knowledge data are stored on your device. Relevant excerpts can be sent to your selected cloud provider when used to answer a question.

For a public question that needs a live source, type `/research` followed by the question. OpenCluely tries an enabled Groq or Gemini search route and displays the links returned by the provider. If search is unavailable, the answer is marked as unverified on the web. Research requests exclude saved profile, knowledge and chat history.

---

## Quick Flow

1. **Setup Wizard:** Review capture exclusion, configure and test your AI route, and choose your offline Whisper model.
2. **Snap (`Ctrl+Space`) or Snip (`Ctrl+Shift+A`):** Captures your problem and opens the Answer Box with streaming explanations on the left and clean code in the **Code Sidebar** on the right.
3. **Live Voice (`Alt+R`):** Listen for spoken questions in the active chat, even through long pauses. Choose **Edit** on a finished caption to correct it before selecting **Answer**.
4. **Stay in Context (`< >`):** Follow-ups, voice turns, files, and screenshots stay grouped per chat session.
5. **Type Cleanly:** Hit **Type** (or enable **Tap** when turned on in Settings) and steer anytime with `Play` / `Pause` / `End` or `Esc`. Typing waits while you hold `Ctrl`, `Alt` or `Win`, so no typed key becomes a shortcut.

For a question that spans several screens, press **Ctrl+Shift+Space** to add each view, scrolling between captures and leaving a few lines of overlap. Press **Ctrl+Shift+Enter** to send up to eight screenshots together for one answer. The toolbar shows the count and offers **Add screenshot**, **Send screenshot set**, and **Clear screenshot set** controls. The set belongs to the chat where you started it and needs an enabled model that accepts images.

When enabled, Groq Qwen is tried first for sets of up to three images. For larger sets, enable Gemini or another vision route that accepts all the pages. [Groq Qwen image limits](https://console.groq.com/docs/model/qwen/qwen3.8-27b)

Under **Preferences → Audio & Whisper**, choose **System Audio Only** to capture the remote speaker directly. With Offline Voice or Groq Cloud Voice, add names and technical terms under **Speech vocabulary**.

---

## Keyboard Shortcuts

| Action | Shortcut | Description |
| :--- | :--- | :--- |
| **Snap Screen** | `Ctrl + Space` | Capture the whole monitor under your cursor and solve |
| **Add Screenshot** | `Ctrl + Shift + Space` | Add the monitor under the cursor to the screenshot set |
| **Send Screenshot Set** | `Ctrl + Shift + Enter` | Send the ordered set for one combined answer |
| **Snip Area** | `Ctrl + Shift + A` | Drag across any region on your cursor's monitor to solve |
| **Toggle Voice** | `Alt + R` *(Win)* / `Ctrl + Option + R` *(Mac)* | Start / stop dual mic + speaker transcription (drains trailing speech) |
| **Open / Focus Chat** | `Ctrl + Shift + C` | Open the Answer & Code Sidebar window and focus follow-up input |
| **Click-Through Mode** | `Alt + A` *(Win)* / `Ctrl + Option + A` *(Mac)* | Let mouse clicks pass straight through the floating Toolbar & Answer Box |
| **Show / Hide Overlay** | `Ctrl + Shift + V` | Instantly hide or restore all OpenCluely windows |
| **Preferences** | `Ctrl + ,` | Open / close Preferences (`Models`, `Audio`, `Skills`, `Stealth`, `Logs`, `About`) |
| **Panic Clear** | `Ctrl + Alt + Q` *(Win)* / `Ctrl + Option + Q` *(Mac)* | Immediately hide overlay, stop audio/typing/Auto-Watch, and wipe active session state |
| **Stop Action** | `Esc` | Abort Auto-Type / Tap-to-Type immediately or cancel an active region snip |

---

## Build From Source

### Prerequisites (Windows 10 / 11 x64)

- **Node.js 22+** and **npm**
- **Rust (`stable-x86_64-pc-windows-msvc`)** via [rustup.rs](https://rustup.rs)
- **Visual Studio 2022 Build Tools** (`Desktop development with C++`, Windows 10/11 SDK, CMake, Ninja)
- **LLVM (`libclang.dll`)** for `whisper-rs-sys` bindgen (`$env:LIBCLANG_PATH` set to the folder containing `libclang.dll`)

### Run Checks & Dev Mode

```powershell
git clone https://github.com/Varshith-Kali/Varshith-AI-Assistant.git
cd Varshith-AI-Assistant
npm ci

# Frontend typechecks & Vitest suite
npm run check
npm test
npm run build

# Rust formatting, strict Clippy, and unit tests (from VS Developer prompt or with LIBCLANG_PATH + Ninja set)
cd src-tauri
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cd ..

# Launch live desktop dev mode
npm run tauri dev
```

### Build Local Windows NSIS Setup `.exe`

Run the Windows installer build.

```powershell
.\scripts\build.ps1
```

Output installer lands at:
`src-tauri/target/release/bundle/nsis/OpenCluely_<version>_x64-setup.exe`

---

### Build & Run on macOS (Apple Silicon & Intel)

#### Prerequisites (macOS 13.0+)

- **macOS 13.0 (Ventura) or newer** (required by `ScreenCaptureKit` for native system audio capture)
- **Xcode Command Line Tools** + **Homebrew packages** (`cmake`, `llvm`, `node`, `rust`):

```zsh
xcode-select --install
brew install cmake llvm node rust
# Apple Silicon Macs: load Homebrew into your current terminal PATH (and persist for new terminals)
echo 'eval "$(/opt/homebrew/bin/brew shellenv)"' >> ~/.zprofile
eval "$(/opt/homebrew/bin/brew shellenv)"
```

*(Prefer `rustup` instead of Homebrew `rust`? Run `brew install rustup && rustup-init -y && source "$HOME/.cargo/env"`.)*

#### Compile, Test & Run in Dev Mode

```zsh
git clone https://github.com/Varshith-Kali/Varshith-AI-Assistant.git
cd Varshith-AI-Assistant
eval "$(/opt/homebrew/bin/brew shellenv)" 2>/dev/null || true
export LIBCLANG_PATH="$(brew --prefix llvm)/lib"

npm ci
npm run check
npm test
npm run build

cd src-tauri
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cd ..

npm run tauri dev
```

#### Build `.app` & `.dmg` Bundle Locally

Pass the inline config override so unsigned local builds skip updater signing (`TAURI_SIGNING_PRIVATE_KEY`):

```zsh
eval "$(/opt/homebrew/bin/brew shellenv)" 2>/dev/null || true
export LIBCLANG_PATH="$(brew --prefix llvm)/lib"
export MACOSX_DEPLOYMENT_TARGET=13.0
export CMAKE_OSX_DEPLOYMENT_TARGET=13.0
export GGML_NATIVE=OFF
npx tauri build --bundles app,dmg -c '{"bundle":{"createUpdaterArtifacts":false}}'
```

*(On headless/SSH macOS builds without an active Finder desktop session, prepend `CI=true` so `.dmg` creation skips Finder AppleScript styling.)*

*(Pass `--target universal-apple-darwin` after `rustup target add aarch64-apple-darwin x86_64-apple-darwin` if you want a universal binary.)*

Build outputs land at:
- `src-tauri/target/release/bundle/macos/OpenCluely.app`
- `src-tauri/target/release/bundle/dmg/OpenCluely_<version>_aarch64.dmg` (or `_x64.dmg` on Intel)

#### First-Launch macOS Permissions & Gatekeeper Note

1. **Unsigned Gatekeeper quarantine:** If macOS blocks launching a locally copied or unsigned `.app` ("OpenCluely is damaged / cannot be opened"), strip quarantine and open it cleanly:
   ```bash
   xattr -cr /Applications/OpenCluely.app
   open /Applications/OpenCluely.app
   ```
2. **Privacy & Security permissions** (prompted automatically in Onboarding, or under **System Settings -> Privacy & Security**):
   - **Screen & System Audio Recording:** needed for Snap/Snip captures and system/call loopback audio (`ScreenCaptureKit`).
   - **Microphone:** needed for mic capture.
   - **Accessibility:** needed only for **Auto-Type** and **Tap-to-Type** (`CGEvent` / `CGEventTap`). Without it, snippets copy cleanly to clipboard for `Cmd + V`.
3. **macOS Shortcuts:** OpenCluely uses `Ctrl + Space` (Snap), `Ctrl + Shift + A` (Snip), `Ctrl + Option + R` (Voice), `Ctrl + Shift + C` (Chat), `Ctrl + Option + A` (Click-through), `Ctrl + Shift + V` (Show/Hide), `Ctrl + ,` (Preferences), `Ctrl + Option + Q` (Panic Clear), and `Esc` (Stop).

---

## Contributing & Security

- Wanna contribute? Read [CONTRIBUTING.md](CONTRIBUTING.md) first: keep PRs focused to one bug/feature at a time and follow [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- Found a security issue? Check [SECURITY.md](SECURITY.md) to report it privately instead of posting in public issues.

---

## Privacy & Ethics

OpenCluely collects zero analytics, sends zero background telemetry, and requires zero accounts. Audio capture, VAD, Whisper transcription, local OCR (Windows OCR / Apple Vision), chat storage (`chats.json`), and settings (`settings.json`) stay strictly on your local disk, and API keys stay encrypted by **Windows Credential Manager** or **macOS Keychain**.

OpenCluely is built for learning, interview prep, and personal productivity. You are responsible for following the rules of any platform, employer, or assessment you join.

---

## License

Released under the [MIT License](LICENSE) | Copyright © 2025–2026 **@TechyCSR**.

---

## Acknowledgments

- [Tauri v2](https://tauri.app/), [whisper.cpp](https://github.com/ggerganov/whisper.cpp) & [whisper-rs](https://codeberg.org/tazz4843/whisper-rs) for the native Rust & offline speech core
- Google Gemini, Groq, OpenRouter, OpenAI, Anthropic, and Ollama for inference backends
- [Vysper by varun-singhh](https://github.com/varun-singhh/Vysper) for original v1 UI and stealth inspiration

---

<div align="center">

Built & maintained by **[@TechyCSR](https://techycsr.dev)** · **[GitHub](https://github.com/TechyCSR)** · **[X (OpenCluely)](https://x.com/OpenCluely)**

If **OpenCluely V2** helped you out, drop a star ⭐

</div>
