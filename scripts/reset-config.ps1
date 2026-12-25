# Resets OpenCluely local settings, profile, and knowledge base (does NOT touch Windows Credential Manager keys).
param(
    [switch]$IncludeKnowledgeBase,
    [switch]$IncludeChats
)
$ErrorActionPreference = "Stop"
$ConfigDir = Join-Path $env:APPDATA "dev.opencluely.app"

if (-not (Test-Path $ConfigDir)) {
    Write-Host "No config directory found at $ConfigDir"
    exit 0
}

foreach ($f in @("settings.json", "profile.json")) {
    $p = Join-Path $ConfigDir $f
    if (Test-Path $p) {
        Remove-Item $p -Force
        Write-Host "Removed $p"
    }
}

if ($IncludeKnowledgeBase) {
    $kb = Join-Path $ConfigDir "knowledge_base.json"
    if (Test-Path $kb) {
        Remove-Item $kb -Force
        Write-Host "Removed $kb"
    }
}

if ($IncludeChats) {
    $chats = Join-Path $ConfigDir "chats.json"
    if (Test-Path $chats) {
        Remove-Item $chats -Force
        Write-Host "Removed $chats"
    }
}

Write-Host "Local configuration reset complete."
