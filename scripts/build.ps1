# Builds the unsigned local Windows NSIS installer for OpenCluely V2.
$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot
& (Join-Path $PSScriptRoot 'Enter-BuildEnvironment.ps1')

$llvmDir = python -c "import clang, os; print(os.path.join(os.path.dirname(clang.__file__), 'native'))" 2>$null
if ($llvmDir -and (Test-Path $llvmDir)) {
    $env:LIBCLANG_PATH = $llvmDir
}
$env:CMAKE_GENERATOR = "Ninja"
$env:GGML_NATIVE = "OFF"
$env:GGML_AVX512 = "OFF"

npm run check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

npm test
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$localBundleConfig = Join-Path ([System.IO.Path]::GetTempPath()) ("opencluely-build-" + [Guid]::NewGuid() + ".json")
try {
    [System.IO.File]::WriteAllText($localBundleConfig, '{"bundle":{"createUpdaterArtifacts":false}}')
    & .\node_modules\.bin\tauri.cmd build --bundles nsis --config $localBundleConfig
    $buildResult = $LASTEXITCODE
} finally {
    Remove-Item -LiteralPath $localBundleConfig -ErrorAction SilentlyContinue
}
exit $buildResult
