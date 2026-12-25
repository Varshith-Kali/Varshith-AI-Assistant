# Load the MSVC x64 developer environment into the current PowerShell process.
$ErrorActionPreference = 'Stop'

$vsWhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
if (-not (Test-Path -LiteralPath $vsWhere)) {
    throw 'Install Visual Studio Build Tools with the Desktop development with C++ workload.'
}

$vcDirectory = & $vsWhere -all -products '*' -property installationPath |
    ForEach-Object { Join-Path $_ 'VC' } |
    Where-Object { Test-Path -LiteralPath (Join-Path $_ 'Tools/MSVC') } |
    Select-Object -First 1
if (-not $vcDirectory) {
    throw 'The MSVC x64 developer environment is missing.'
}

# Import only variables set by vcvars that the build tools use.
$toolCache = Join-Path $env:LOCALAPPDATA 'OpenCluelyBuildTools'
$portableSdk = Join-Path $toolCache 'sdk'
$vcVars = Join-Path $vcDirectory 'Auxiliary/Build/vcvars64.bat'
$environment = @()
if (Test-Path -LiteralPath $vcVars) {
    $environment = & $env:ComSpec /d /c ('call "' + $vcVars + '" >nul && set')
    if ($LASTEXITCODE -ne 0 -and -not (Test-Path -LiteralPath $portableSdk)) {
        throw "Could not load the MSVC x64 developer environment (exit $LASTEXITCODE)."
    }
}
foreach ($line in $environment) {
    if ($line -match '^(Path|INCLUDE|LIB|LIBPATH|VCToolsInstallDir|VCINSTALLDIR|VSINSTALLDIR|WindowsSdkDir|WindowsSDKVersion|WindowsSdkVerBinPath|UniversalCRTSdkDir|UCRTVersion|VSCMD_ARG_HOST_ARCH|VSCMD_ARG_TGT_ARCH)=(.*)$') {
        [Environment]::SetEnvironmentVariable($Matches[1], $Matches[2], 'Process')
    }
}

if (-not (Get-Command rc.exe -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath $portableSdk)) {
    $toolset = Get-ChildItem -LiteralPath (Join-Path $vcDirectory 'Tools/MSVC') -Directory |
        Sort-Object Name -Descending | Select-Object -First 1
    $headers = Get-ChildItem -LiteralPath (Join-Path $portableSdk 'microsoft.windows.sdk.cpp') -Filter windows.h -File -Recurse |
        Where-Object { $_.Directory.Name -eq 'um' } | Select-Object -First 1
    $imports = Get-ChildItem -LiteralPath (Join-Path $portableSdk 'microsoft.windows.sdk.cpp.x64') -Filter kernel32.lib -File -Recurse |
        Where-Object { $_.Directory.Name -eq 'x64' -and $_.Directory.Parent.Name -eq 'um' } | Select-Object -First 1
    $resources = Get-ChildItem -LiteralPath (Join-Path $portableSdk 'microsoft.windows.sdk.buildtools') -Filter rc.exe -File -Recurse |
        Where-Object { $_.Directory.Name -eq 'x64' } | Select-Object -First 1
    if (-not $toolset -or -not $headers -or -not $imports -or -not $resources) {
        throw 'The portable Windows SDK cache lacks x64 headers, libraries or resource tools.'
    }

    $includeRoot = $headers.Directory.Parent.FullName
    $libRoot = $imports.Directory.Parent.Parent.FullName
    $env:Path = (Join-Path $toolset.FullName 'bin/Hostx64/x64') + ';' + $resources.Directory.FullName + ';' + $env:Path
    $env:INCLUDE = (@((Join-Path $toolset.FullName 'include')) + @('ucrt', 'shared', 'um', 'winrt', 'cppwinrt' |
        ForEach-Object { Join-Path $includeRoot $_ })) -join ';'
    $env:LIB = @(
        (Join-Path $toolset.FullName 'lib/x64')
        (Join-Path $libRoot 'ucrt/x64')
        (Join-Path $libRoot 'um/x64')
    ) -join ';'
    $env:VCToolsInstallDir = $toolset.FullName + '\'
}

$runtimeOverride = Join-Path $toolCache 'msvc-runtime'
$desktopRuntime = Join-Path $runtimeOverride 'desktop'
$storeRuntime = Join-Path $runtimeOverride 'store'
if ((Test-Path -LiteralPath (Join-Path $desktopRuntime 'libcmt.lib')) -and $env:LIB -notlike "*$desktopRuntime*") {
    $env:LIB = "$desktopRuntime;$storeRuntime;$env:LIB"
}

$pythonTools = Join-Path $toolCache 'python'
$clangDirectory = Join-Path $pythonTools 'clang/native'
if (-not $env:LIBCLANG_PATH -and (Test-Path -LiteralPath (Join-Path $clangDirectory 'libclang.dll'))) {
    $env:LIBCLANG_PATH = $clangDirectory
}
foreach ($relativePath in @('cmake/data/bin', 'ninja/data/bin', 'bin')) {
    $toolDirectory = Join-Path $pythonTools $relativePath
    if ((Test-Path -LiteralPath $toolDirectory) -and $env:Path -notlike "*$toolDirectory*") {
        $env:Path = "$env:Path;$toolDirectory"
    }
}

foreach ($tool in @('cl.exe', 'link.exe', 'rc.exe')) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "The C++ toolchain cannot find $tool. Verify the MSVC x64 tools and Windows SDK are installed."
    }
}
