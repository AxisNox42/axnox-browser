; Lutra installer (per user, no admin). Build with tools\build.ps1.
; Silent: /S, folder: /D=<dir>. Exit code 2 = the app is running and could not be replaced.
; Lutra was called Lepton before 1.3.0 and AxNox Browser before 0.8.0: installing removes that install (its files,
; Start menu shortcut and uninstall entry). Its data folders are moved by the app at start.
;
; Files (staged by build.ps1 in STAGE): lutra.exe (CEF bootstrap, what shortcuts and the default
; browser registration run) -> lutra.dll (the app on the downloaded engine) or, while the engine is
; missing, lutra-webview.exe (the app on WebView2); chrome_elf.dll; THIRD-PARTY-NOTICES.txt.
; The engine is downloaded by the app into %LOCALAPPDATA%\Lutra\Engine (not part of this installer).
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
!define NAME "Lutra"
!define EXE "lutra.exe"
!define WEBVIEW_EXE "lutra-webview.exe"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"

Name "${NAME}"
OutFile "${OUTDIR}\Lutra_${VERSION}_x64-setup.exe"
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

; A running Lutra holds its exe (and lutra.dll on the CEF engine): deleting fails -> exit code 2.
!macro FreeFile FILE
  ClearErrors
  IfFileExists "$INSTDIR\${FILE}" 0 +5
    Delete "$INSTDIR\${FILE}"
    IfErrors 0 +3
      SetErrorLevel 2
      Quit
!macroend

; A file of an old name's install must not be running (its files and data folders move to
; Lutra): opening a running exe for writing fails -> exit code 2, before anything is deleted.
!macro CheckOldFile FILE
  IfFileExists "$OldDir\${FILE}" 0 +7
    ClearErrors
    FileOpen $0 "$OldDir\${FILE}" a
    IfErrors 0 +3
      SetErrorLevel 2
      Quit
    FileClose $0
!macroend

; Removes the install made under an old name.
!macro RemoveOld NAME EXE WEBVIEW_EXE DLL ID
  ReadRegStr $OldDir HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}" "InstallLocation"
  StrCmp $OldDir "" old_done_${ID}
  !insertmacro CheckOldFile "${WEBVIEW_EXE}"
  !insertmacro CheckOldFile "${EXE}"
  !insertmacro CheckOldFile "${DLL}"
  Delete "$OldDir\${WEBVIEW_EXE}"
  Delete "$OldDir\${EXE}"
  Delete "$OldDir\${DLL}"
  Delete "$OldDir\chrome_elf.dll"
  Delete "$OldDir\uninstall.exe"
  Delete "$OldDir\README.md"
  Delete "$OldDir\THIRD-PARTY-NOTICES.txt"
  RMDir /r "$OldDir\extensions"
  RMDir "$OldDir"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
  old_done_${ID}:
!macroend

Section "Install"
  !insertmacro RemoveOld "Lepton" "lepton.exe" "lepton-webview.exe" "lepton.dll" 1
  !insertmacro RemoveOld "AxNox Browser" "axnox-browser.exe" "axnox-browser.exe" "axnox-browser.exe" 2

  SetOutPath "$INSTDIR"
  !insertmacro FreeFile "${EXE}"
  !insertmacro FreeFile "${WEBVIEW_EXE}"
  !insertmacro FreeFile "lutra.dll"
  File "${STAGE}\${EXE}"
  File "${STAGE}\lutra.dll"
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
  ; old names' registrations, keeping their link types so a chosen default stays.
  ; Run on the WebView2 exe (works without the engine); it registers lutra.exe, its launcher.
  ExecWait '"$INSTDIR\${WEBVIEW_EXE}" --register'
SectionEnd

; Settings, session and the engine profiles live in %APPDATA% / %LOCALAPPDATA%\Lutra and are kept
; on uninstall. Only the downloaded engine (%LOCALAPPDATA%\Lutra\Engine) goes: the app gets it again.
Section "Uninstall"
  ExecWait '"$INSTDIR\${WEBVIEW_EXE}" --unregister'
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\lutra.dll"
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
