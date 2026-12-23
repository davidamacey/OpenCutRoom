; NSIS installer hooks for OpenCutRoom. Adapted from Scarlet's apps/desktop/src-tauri/windows/hooks.nsh (v0.1.1538),
; MIT License, Copyright (c) 2026 Matthew Berman and Scarlet contributors.
;
; Tauri's installer closes only the app itself. Its helpers keep files locked during an update or uninstall, so stop
; them first: each one named below, at its full path inside $INSTDIR, and nothing else. A program added to the package
; goes in this list too.
;
; NSIS is a 32-bit process, and a 32-bit process cannot read the path of a 64-bit one, hence Sysnative. The install
; folder goes in through an environment variable, which keeps its quotes and dollar signs out of PowerShell's parsing
; and the command under NSIS's 1024-character string limit.

!macro _CutroomStopInstallDirProcesses _id
  StrCmp "$INSTDIR" "" _cutroom_stop_done_${_id}
  IfFileExists "$INSTDIR\*.*" 0 _cutroom_stop_done_${_id}
  DetailPrint "Stopping OpenCutRoom's background programs..."
  Push $0
  Push $1
  StrCpy $1 "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
  IfFileExists "$1" _cutroom_ps_ready_${_id} 0
    StrCpy $1 "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
  _cutroom_ps_ready_${_id}:
  System::Call 'Kernel32::SetEnvironmentVariable(t "CUTROOM_INSTDIR", t "$INSTDIR")'
  nsExec::ExecToLog `"$1" -NoProfile -NonInteractive -WindowStyle Hidden -Command "if (-not $$env:CUTROOM_INSTDIR) { exit 0 }; $$dir = [IO.Path]::GetFullPath($$env:CUTROOM_INSTDIR).TrimEnd('\','/'); $$own = @('${MAINBINARYNAME}.exe','cutroom.exe','cutroom-node.exe','scarlet-engine.exe','scarlet-net.exe','scarlet-frames.exe','whisper-cli.exe','whisper-gpu\whisper-cli.exe','ffmpeg.exe','ffprobe.exe','chrome-headless-shell\chrome-headless-shell.exe') | % { $$dir + '\' + $$_ }; for ($$pass = 0; $$pass -lt 3; $$pass++) { $$hits = @(Get-Process -ErrorAction SilentlyContinue | ? { try { $$own -contains $$_.Path } catch { $$false } }); if (-not $$hits.Count) { break }; foreach ($$proc in $$hits) { try { Stop-Process -Id $$proc.Id -Force -ErrorAction SilentlyContinue; $$proc.WaitForExit(2000) | Out-Null } catch {} }; Start-Sleep -Milliseconds 200 }"`
  Pop $0
  System::Call 'Kernel32::SetEnvironmentVariable(t "CUTROOM_INSTDIR", i 0)'
  Pop $1
  Pop $0
  _cutroom_stop_done_${_id}:
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro _CutroomStopInstallDirProcesses preinstall
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro _CutroomStopInstallDirProcesses preuninstall
!macroend
