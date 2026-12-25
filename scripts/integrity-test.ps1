# Integrity Test Suite for OpenCluely V2
# Checks secret hygiene, required files, frontend checks/tests/build,
# Rust tests (when MSVC Build Tools are present), and optional live Gemini/Groq connectivity.
$ErrorActionPreference = "Continue"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$passed = 0
$failed = 0
$skipped = 0

function Pass($msg) { Write-Host "[PASS] $msg" -ForegroundColor Green; $script:passed++ }
function Fail($msg) { Write-Host "[FAIL] $msg" -ForegroundColor Red; $script:failed++ }
function Skip($msg) { Write-Host "[SKIP] $msg" -ForegroundColor Yellow; $script:skipped++ }

Write-Host "=== 1. SECRET & .ENV HYGIENE ===" -ForegroundColor Cyan
if (Test-Path ".env") {
    Pass ".env exists locally"
    git check-ignore -q .env
    if ($LASTEXITCODE -eq 0) { Pass ".env is gitignored" } else { Fail ".env is NOT gitignored!" }
    $tracked = git ls-files .env
    if (-not $tracked) { Pass ".env is not tracked by git" } else { Fail ".env IS tracked by git!" }
} else {
    Skip "No optional local .env file"
}

if (Test-Path ".env.example") { Pass ".env.example exists" } else { Fail ".env.example missing" }

# Scan git-tracked files for accidental key prefixes (ignore unit test fake strings)
$leaks = git grep -lE "AIza[0-9A-Za-z_-]{30,}|gsk_[0-9A-Za-z]{30,}|sk-[0-9A-Za-z]{30,}" -- . ":!*.test.*" ":!*secrets.rs" 2>$null
if (-not $leaks) {
    Pass "No real API keys detected in git-tracked files"
} else {
    Fail "Potential API key leak in tracked files: $leaks"
}

# Confirm dist/ bundle has no API keys from .env
if (Test-Path "dist") {
    $distLeaks = Select-String -Path "dist\assets\*.js" -Pattern "AIza[0-9A-Za-z_-]{30,}|gsk_[0-9A-Za-z]{30,}" -ErrorAction SilentlyContinue
    if (-not $distLeaks) {
        Pass "No API keys bundled inside dist/assets/*.js"
    } else {
        Fail "API key pattern detected in dist/ bundle!"
    }
} else {
    Skip "dist/ not built yet"
}

Write-Host "=== 2. REQUIRED FILES ===" -ForegroundColor Cyan
foreach ($f in @(
    "README.md",
    "src-tauri/src/ai/usage.rs",
    "src-tauri/src/skills/knowledge.rs",
    "scripts/setup-windows-toolchain.ps1",
    "scripts/dev.ps1",
    "scripts/build.ps1",
    "scripts/reset-config.ps1"
)) {
    if (Test-Path $f) { Pass "File exists: $f" } else { Fail "Missing file: $f" }
}

Write-Host "=== 3. FRONTEND CHECK, TESTS & BUILD ===" -ForegroundColor Cyan
npm run check
if ($LASTEXITCODE -eq 0) { Pass "svelte-check passed" } else { Fail "svelte-check failed" }

npm test
if ($LASTEXITCODE -eq 0) { Pass "vitest suite passed" } else { Fail "vitest suite failed" }

npm run build
if ($LASTEXITCODE -eq 0) { Pass "vite production build passed" } else { Fail "vite build failed" }

Write-Host "=== 4. RUST BACKEND CHECK ===" -ForegroundColor Cyan
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$hasMsvc = (Test-Path $vswhere) -and (& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
if ($hasMsvc) {
    Push-Location src-tauri
    cargo test
    if ($LASTEXITCODE -eq 0) { Pass "cargo test passed" } else { Fail "cargo test failed" }
    Pop-Location
} else {
    Skip "cargo test skipped (Visual Studio 2022 C++ Build Tools not installed)"
}

Write-Host "=== 5. OPTIONAL LIVE API KEY CHECKS (FROM .env) ===" -ForegroundColor Cyan
$envMap = @{}
if (Test-Path ".env") {
    Get-Content ".env" | ForEach-Object {
        $line = $_.Trim()
        if ($line -and -not $line.StartsWith("#") -and $line.Contains("=")) {
            $parts = $line.Split("=", 2)
            $envMap[$parts[0].Trim()] = $parts[1].Trim().Trim('"').Trim("'")
        }
    }
}

$geminiKey = $envMap["GEMINI_API_KEY"]
if ($geminiKey) {
    try {
        $resp = Invoke-RestMethod -Uri "https://generativelanguage.googleapis.com/v1beta/models" -Headers @{ "x-goog-api-key" = $geminiKey } -TimeoutSec 15
        $count = ($resp.models | Where-Object { $_.supportedGenerationMethods -contains "generateContent" }).Count
        Pass "Gemini API connected ($count generateContent models available)"
    } catch {
        Fail "Gemini API check failed: $($_.Exception.Message)"
    }
} else {
    Skip "Gemini API live test skipped (GEMINI_API_KEY empty in .env)"
}

$groqKey = $envMap["GROQ_API_KEY"]
if ($groqKey) {
    try {
        $resp = Invoke-RestMethod -Uri "https://api.groq.com/openai/v1/models" -Headers @{ "Authorization" = "Bearer $groqKey" } -TimeoutSec 15
        Pass "Groq API connected ($($resp.data.Count) models available)"
    } catch {
        Fail "Groq API check failed: $($_.Exception.Message)"
    }
} else {
    Skip "Groq API live test skipped (GROQ_API_KEY empty in .env)"
}

Write-Host ""
Write-Host "=== SUMMARY: $passed PASS | $failed FAIL | $skipped SKIP ===" -ForegroundColor Cyan
if ($failed -gt 0) { exit 1 } else { exit 0 }
