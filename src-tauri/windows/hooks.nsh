; Versions up to 0.1.5 kept FFmpeg in the install folder and did not end it on exit; one still
; running there would keep the update from writing its files. Only processes running from
; this install folder are stopped, never another FFmpeg.
!macro STOP_BUNDLED_FFMPEG
  nsExec::ExecToLog `powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "Get-Process ffmpeg,ffprobe -ErrorAction SilentlyContinue | Where-Object { $$_.Path -like '$INSTDIR\*' } | ForEach-Object { $$_.Kill(); $$_.WaitForExit(5000) | Out-Null }"`
  Pop $0
!macroend

; Up to 0.7.1 the app was called Replix. Windows knows an installed app by its name, so
; without this an update would put Moki beside Replix instead of in its place. Replix's own
; uninstaller takes away its program, shortcuts and start entry; without its checkbox for app
; data it leaves the settings, which Moki reads, and it never touches clips. Moki makes its
; start entry itself (settings_sync.rs).
!define OLD_UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Replix"
Var OldFolder
Var OldOnDesktop

!macro NSIS_HOOK_PREINSTALL
  !insertmacro STOP_BUNDLED_FFMPEG

  StrCpy $OldOnDesktop ""
  ReadRegStr $OldFolder HKCU "${OLD_UNINSTKEY}" "InstallLocation"
  ; Saved with quotes around it.
  ${If} $OldFolder != ""
    StrCpy $0 $OldFolder 1
    ${If} $0 == '"'
      StrCpy $OldFolder $OldFolder -1 1
    ${EndIf}
  ${EndIf}
  ${If} $OldFolder != ""
  ${AndIf} ${FileExists} "$OldFolder\uninstall.exe"
    StrCpy $OldOnDesktop "no"
    ${If} ${FileExists} "$DESKTOP\Replix.lnk"
      StrCpy $OldOnDesktop "yes"
    ${EndIf}
    ; With _?= it runs in place and is waited for, but cannot delete itself.
    ExecWait '"$OldFolder\uninstall.exe" /S _?=$OldFolder' $0
    ${If} $0 = 0
      Delete "$OldFolder\uninstall.exe"
      RMDir "$OldFolder"
    ${EndIf}
    ; An update leaves shortcuts alone, but here the old ones are gone: make new ones.
    StrCpy $UpdateMode 0
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Whoever had no icon on the desktop does not get one from an update.
  ${If} $OldOnDesktop == "no"
    Delete "$DESKTOP\${PRODUCTNAME}.lnk"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro STOP_BUNDLED_FFMPEG
!macroend
