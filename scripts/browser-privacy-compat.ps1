# Reproducible Cross-Browser, Conferencing App & Display Compatibility Inventory
# Generates a structured JSON report under reports/compat-inventory.json without modifying system state.
param(
    [string]$OutPath = "reports\compat-inventory.json"
)
$ErrorActionPreference = "Continue"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$os = Get-CimInstance Win32_OperatingSystem
$browsers = @(
    @{ name = "Google Chrome"; engine = "Chromium"; paths = @("$env:ProgramFiles\Google\Chrome\Application\chrome.exe", "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe", "$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe") },
    @{ name = "Microsoft Edge"; engine = "Chromium"; paths = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") },
    @{ name = "Brave"; engine = "Chromium"; paths = @("$env:ProgramFiles\BraveSoftware\Brave-Browser\Application\brave.exe", "${env:ProgramFiles(x86)}\BraveSoftware\Brave-Browser\Application\brave.exe", "$env:LOCALAPPDATA\BraveSoftware\Brave-Browser\Application\brave.exe") },
    @{ name = "Opera"; engine = "Chromium"; paths = @("$env:LOCALAPPDATA\Programs\Opera\opera.exe", "$env:ProgramFiles\Opera\opera.exe") },
    @{ name = "Vivaldi"; engine = "Chromium"; paths = @("$env:LOCALAPPDATA\Vivaldi\Application\vivaldi.exe", "$env:ProgramFiles\Vivaldi\Application\vivaldi.exe") },
    @{ name = "Mozilla Firefox"; engine = "Gecko"; paths = @("$env:ProgramFiles\Mozilla Firefox\firefox.exe", "${env:ProgramFiles(x86)}\Mozilla Firefox\firefox.exe") }
) | ForEach-Object {
    $found = $_.paths | Where-Object { Test-Path $_ } | Select-Object -First 1
    [PSCustomObject]@{
        name      = $_.name
        engine    = $_.engine
        installed = [bool]$found
        version   = if ($found) { (Get-Item $found).VersionInfo.ProductVersion } else { $null }
        path      = $found
    }
}

$teamsAppx = Get-AppxPackage *MSTeams* -ErrorAction SilentlyContinue | Select-Object -First 1
$meetingApps = @(
    [PSCustomObject]@{ name = "Microsoft Teams (MSIX)"; installed = [bool]$teamsAppx; version = if ($teamsAppx) { $teamsAppx.Version } else { $null } },
    [PSCustomObject]@{ name = "Zoom Desktop"; installed = (Test-Path "$env:APPDATA\Zoom\bin\Zoom.exe") -or (Test-Path "$env:ProgramFiles\Zoom\bin\Zoom.exe"); version = $null },
    [PSCustomObject]@{ name = "Discord"; installed = Test-Path "$env:LOCALAPPDATA\Discord\Update.exe"; version = $null },
    [PSCustomObject]@{ name = "Cisco Webex"; installed = (Test-Path "$env:LOCALAPPDATA\Programs\Cisco Spark\CiscoCollabHost.exe") -or (Test-Path "$env:ProgramFiles\Cisco Spark\CiscoCollabHost.exe"); version = $null },
    [PSCustomObject]@{ name = "OBS Studio"; installed = Test-Path "$env:ProgramFiles\obs-studio\bin\64bit\obs64.exe"; version = $null }
)

Add-Type -AssemblyName System.Windows.Forms
$displays = [System.Windows.Forms.Screen]::AllScreens | ForEach-Object {
    [PSCustomObject]@{
        device  = $_.DeviceName
        primary = $_.Primary
        width   = $_.Bounds.Width
        height  = $_.Bounds.Height
        x       = $_.Bounds.X
        y       = $_.Bounds.Y
    }
}

$audioDevices = Get-CimInstance Win32_SoundDevice | ForEach-Object {
    [PSCustomObject]@{
        name   = $_.Name
        status = $_.Status
    }
}

$report = [PSCustomObject]@{
    generatedAt   = (Get-Date).ToString("o")
    osCaption     = $os.Caption
    osVersion     = $os.Version
    architecture  = $os.OSArchitecture
    browsers      = $browsers
    meetingApps   = $meetingApps
    displays      = $displays
    audioDevices  = $audioDevices
}

$outDir = Split-Path -Parent $OutPath
if ($outDir -and -not (Test-Path $outDir)) {
    New-Item -ItemType Directory -Path $outDir -Force | Out-Null
}
$report | ConvertTo-Json -Depth 5 | Set-Content -Path $OutPath -Encoding UTF8
Write-Host "Compatibility inventory written to $OutPath" -ForegroundColor Green
$browsers | Format-Table -AutoSize
$meetingApps | Format-Table -AutoSize
$displays | Format-Table -AutoSize
