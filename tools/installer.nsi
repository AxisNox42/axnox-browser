; Lepton installer (per user, no admin). Build with tools\build.ps1.
; Silent: /S, folder: /D=<dir>. Exit code 2 = the app is running and could not be replaced.
; Lepton was called AxNox Browser before 0.8.0: installing removes that install (its files,
; Start menu shortcut and uninstall entry). Its data folders are moved by the app at start.
;
; Files (staged by build.ps1 in STAGE): lepton.exe (CEF bootstrap, what shortcuts and the default
; browser registration run) -> lepton.dll (the app on the downloaded engine) or, while the engine is
; missing, lepton-webview.exe (the app on WebView2); chrome_elf.dll; THIRD-PARTY-NOTICES.txt.
; The engine is downloaded by the app into %LOCALAPPDATA%\Lepton\Engine (not part of this installer).
Unicode true
!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef STAGE
  !define STAGE "..\target\release\bundle\stage"
!endif
!ifndef OUTDIR
  !define OUTDIR "..\target\release\bundle"
!endif
!define NAME "Lepton"
!define EXE "lepton.exe"
!define WEBVIEW_EXE "lepton-webview.exe"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
!define OLD_NAME "AxNox Browser"
!define OLD_EXE "axnox-browser.exe"
!define OLD_UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLD_NAME}"

Name "${NAME}"
OutFile "${OUTDIR}\Lepton_${VERSION}_x64-setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "${UNKEY}" "InstallLocation"
SetCompressor /SOLID lzma
!define MUI_ICON "..\app\icons\icon.ico"
!define MUI_UNICON "..\app\icons\icon.ico"
!include "MUI2.nsh"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Korean"

Var OldDir

; A running Lepton holds its exe (and lepton.dll on the CEF engine): deleting fails -> exit code 2.
!macro FreeFile FILE
  ClearErrors
  IfFileExists "$INSTDIR\${FILE}" 0 +5
    Delete "$INSTDIR\${FILE}"
    IfErrors 0 +3
      SetErrorLevel 2
      Quit
!macroend

Section "Install"
  ; the old AxNox Browser must not be running: its files and data folders move to Lepton
  ReadRegStr $OldDir HKCU "${OLD_UNKEY}" "InstallLocation"
  StrCmp $OldDir "" old_done
  IfFileExists "$OldDir\${OLD_EXE}" 0 old_files_gone
    ClearErrors
    Delete "$OldDir\${OLD_EXE}"
    IfErrors 0 old_files_gone
      SetErrorLevel 2
      Quit
  old_files_gone:
  Delete "$OldDir\uninstall.exe"
  Delete "$OldDir\README.md"
  Delete "$OldDir\THIRD-PARTY-NOTICES.txt"
  RMDir /r "$OldDir\extensions"
  RMDir "$OldDir"
  Delete "$SMPROGRAMS\${OLD_NAME}.lnk"
  DeleteRegKey HKCU "${OLD_UNKEY}"
  old_done:

  SetOutPath "$INSTDIR"
  !insertmacro FreeFile "${EXE}"
  !insertmacro FreeFile "${WEBVIEW_EXE}"
  !insertmacro FreeFile "lepton.dll"
  File "${STAGE}\${EXE}"
  File "${STAGE}\lepton.dll"
  File "${STAGE}\chrome_elf.dll"
  File "${STAGE}\${WEBVIEW_EXE}"
  File "${STAGE}\THIRD-PARTY-NOTICES.txt"
  RMDir /r "$INSTDIR\extensions"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "AxNox"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
  ; listed in Settings > Default apps (the user still picks it there); also replaces the old
  ; AxNox Browser registration, keeping its link types so a chosen default stays.
  ; Run on the WebView2 exe (works without the engine); it registers lepton.exe, its launcher.
  ExecWait '"$INSTDIR\${WEBVIEW_EXE}" --register'
SectionEnd

; Settings, session and the engine profiles live in %APPDATA% / %LOCALAPPDATA%\Lepton and are kept
; on uninstall. Only the downloaded engine (%LOCALAPPDATA%\Lepton\Engine) goes: the app gets it again.
Section "Uninstall"
  ExecWait '"$INSTDIR\${WEBVIEW_EXE}" --unregister'
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\lepton.dll"
  Delete "$INSTDIR\chrome_elf.dll"
  Delete "$INSTDIR\${WEBVIEW_EXE}"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  RMDir /r "$INSTDIR\extensions"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegKey HKCU "${UNKEY}"
  RMDir /r "$LOCALAPPDATA\${NAME}\Engine"
  RMDir "$LOCALAPPDATA\${NAME}"
SectionEnd
