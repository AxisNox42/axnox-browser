; Lepton installer (per user, no admin). Build with tools\build.ps1.
; Silent: /S, folder: /D=<dir>. Exit code 2 = the app is running and could not be replaced.
; Lepton was called AxNox Browser before 0.8.0: installing removes that install (its files,
; Start menu shortcut and uninstall entry). Its data folders are moved by the app at start.
Unicode true
!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!define NAME "Lepton"
!define EXE "lepton.exe"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
!define OLD_NAME "AxNox Browser"
!define OLD_EXE "axnox-browser.exe"
!define OLD_UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLD_NAME}"

Name "${NAME}"
OutFile "..\target\release\bundle\Lepton_${VERSION}_x64-setup.exe"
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
  ClearErrors
  IfFileExists "$INSTDIR\${EXE}" 0 +5
    Delete "$INSTDIR\${EXE}"
    IfErrors 0 +3
      SetErrorLevel 2
      Quit
  File "..\target\release\${EXE}"
  RMDir /r "$INSTDIR\extensions"
  File "..\target\release\THIRD-PARTY-NOTICES.txt"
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
  ; AxNox Browser registration, keeping its link types so a chosen default stays
  ExecWait '"$INSTDIR\${EXE}" --register'
SectionEnd

; Settings, session and the WebView2 profile live in %APPDATA% / %LOCALAPPDATA%\Lepton
; and are kept on uninstall.
Section "Uninstall"
  ExecWait '"$INSTDIR\${EXE}" --unregister'
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  RMDir /r "$INSTDIR\extensions"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
