; @OpenCluely V2 NSIS installer hooks
; Log WebView2 runtime and Windows UI font availability during installation.

!macro NSIS_HOOK_PREINSTALL
  ; Verify system UI fonts exist cleanly on Windows (bundled webfont fallback covers minimal systems)
  IfFileExists "$FONTS\segoeui.ttf" 0 +2
    DetailPrint "System UI font verified (Segoe UI present)."
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Ensure Edge WebView2 Evergreen Runtime registry presence is logged for diagnostics
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  StrCmp $0 "" 0 +3
    ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  DetailPrint "WebView2 Runtime version: $0"

  ; Keep existing user settings, keys, and onboarding state across app updates.
!macroend
