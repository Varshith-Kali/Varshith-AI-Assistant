# Checks Windows build prerequisites for OpenCluely V2 (Tauri v2 + whisper-rs)
# and installs lightweight user-space libclang + ninja via pip when needed.
$ErrorActionPreference = "Stop"

Write-Host "=== OpenCluely V2 Windows Toolchain Check ===" -ForegroundColor Cyan

# 1. Check Node, npm, Rust
foreach ($cmd in @("node", "npm", "rustc", "cargo", "python")) {
    if (Get-Command $cmd -ErrorAction SilentlyContinue) {
        $v = & $cmd --version 2>&1 | Select-Object -First 1
        Write-Host "[OK] $cmd : $v" -ForegroundColor Green
    } else {
        Write-Host "[MISSING] $cmd" -ForegroundColor Red
    }
}

# 2. Check Visual Studio 2022 Build Tools (Desktop development with C++)
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$hasMsvc = $false
if (Test-Path $vswhere) {
    $msvcPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($msvcPath) {
        Write-Host "[OK] VS C++ Build Tools: $msvcPath" -ForegroundColor Green
        $hasMsvc = $true
    }
}
if (-not $hasMsvc) {
    Write-Host "[MISSING] Visual Studio 2022 Build Tools (Desktop development with C++ + Windows SDK + CMake)" -ForegroundColor Yellow
    Write-Host "Install with:" -ForegroundColor Gray
    Write-Host '  winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"' -ForegroundColor Gray
}

# 3. Install user-space libclang + ninja (matches upstream CI workflow)
$hasClang = python -c "import clang" 2>$null; $clangOk = ($LASTEXITCODE -eq 0)
$hasNinja = python -c "import ninja" 2>$null; $ninjaOk = ($LASTEXITCODE -eq 0)
if (-not $clangOk -or -not $ninjaOk) {
    Write-Host "Installing user-space libclang and ninja via pip..." -ForegroundColor Cyan
    python -m pip install --user libclang ninja
}

$llvmDir = python -c "import clang, os; print(os.path.join(os.path.dirname(clang.__file__), 'native'))" 2>$null
if ($llvmDir -and (Test-Path $llvmDir)) {
    Write-Host "[OK] LIBCLANG_PATH candidate: $llvmDir" -ForegroundColor Green
}
Write-Host "Done."
