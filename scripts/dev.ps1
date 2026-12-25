# Launches OpenCluely V2 in live Tauri dev mode on Windows.
$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot
& (Join-Path $PSScriptRoot 'Enter-BuildEnvironment.ps1')

$llvmDir = python -c "import clang, os; print(os.path.join(os.path.dirname(clang.__file__), 'native'))" 2>$null
if ($llvmDir -and (Test-Path $llvmDir)) {
    $env:LIBCLANG_PATH = $llvmDir
}
$env:CMAKE_GENERATOR = "Ninja"

npm run tauri dev
