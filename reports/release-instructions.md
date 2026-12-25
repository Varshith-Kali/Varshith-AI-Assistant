# OpenCluely V2 build and release validation

Run the commands from the OpenCluely checkout. Windows requires Node.js 22, npm, the repository's Rust MSVC target, WebView2, Visual Studio Build Tools with **Desktop development with C++**, a Windows SDK and CMake. The local setup script checks these prerequisites and installs user-space libclang and Ninja. The Rust toolchain here is 1.100.1. Respect the locked dependencies and the Node and Rust versions exercised by CI.

```powershell
npm ci
.\scripts\setup-windows-toolchain.ps1
npm run check
npm test
npm run build
Push-Location src-tauri
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
Pop-Location
```

From a shell with the build prerequisites available:

```powershell
.\scripts\dev.ps1
.\scripts\build.ps1
```

To run Cargo from a regular PowerShell session, first run `.\scripts\Enter-BuildEnvironment.ps1`. It locates the x64 MSVC tools and uses the Windows SDK from the developer shell or the local SDK cache prepared for this machine. To build only the release executable:

```powershell
.\scripts\Enter-BuildEnvironment.ps1
$env:CMAKE_GENERATOR = 'Ninja'
.\node_modules\.bin\tauri.cmd build --no-bundle -- --locked
```

The build script runs frontend diagnostics and tests, then builds a local NSIS installer under `src-tauri/target/release/bundle/nsis/`. Its temporary Tauri configuration disables updater artifact creation for the unsigned local installer. Launch the built executable for a smoke check before installing onto an existing profile:

```powershell
.\src-tauri\target\release\opencluely.exe
```

Test changes to storage, provider settings and installation in a disposable Windows user profile. Fill provider credentials in **Settings → AI Models**, enable the routes to authorize their use, select the audio engine and download its model for local Whisper. `GEMINI_API_KEY` and `GROQ_API_KEY` are optional process environment fallbacks. No provider keys are required to build. The debug build can also use the git-ignored development `.env` described in [.env.example](../.env.example). Standard release builds exclude automatic `.env` discovery. Profiles and the knowledge base start empty.

The default Gemini and Groq models have documented free-tier eligibility. Account quotas and billing controls are applied by the providers. GPT-OSS 120B auto-selection for complex text is opt-in in the Groq card when using a compatible fast model. [Gemini pricing](https://aistudio.google.com/docs/pricing#gemini-3.5-flash-lite), [Groq models and limits](https://console.groq.com/docs/rate-limits)

The [native Windows validation](native-windows-validation.md) includes a pre-publication build that used `--no-bundle`. This repository publishes a Windows installer without connecting to the upstream update feed.
