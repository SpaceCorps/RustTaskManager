; Installs Rust Task Manager for the current user, without administrator rights.
;
; makensis -DVERSION=0.1.0 -DARCH=x64 -DBIN=<folder with the .exe files> -DOUT=<setup.exe> installer.nsi
; Silent install: setup.exe /S

Unicode true
; -DSIGN=<.github/actions/sign-windows/sign.ps1> signs the setup and the uninstaller.
!ifdef SIGN
  !finalize 'pwsh -NoProfile -File "${SIGN}" "%1"' = 0
  !uninstfinalize 'pwsh -NoProfile -File "${SIGN}" "%1"' = 0
!endif
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true

!include "MUI2.nsh"
!include "FileFunc.nsh"
Var Update

!define NAME "Rust Task Manager"
; Version 0.1.0 used this for its folder, registry key and shortcut. Keep it, so
; that an upgrade replaces that version instead of adding a second one.
!define ID "RustTaskManager"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"
; Windows puts this folder on the PATH of every user.
!define COMMANDS "$LOCALAPPDATA\Microsoft\WindowsApps"

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${ID}"
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "SpaceCorps Technology"

!define MUI_ICON "..\..\crates\rtm-gui\icon.ico"
!define MUI_UNICON "..\..\crates\rtm-gui\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\rust-task-manager.exe"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  IfErrors done
  StrCpy $Update "yes"
  SetSilent silent
done:
FunctionEnd

; A website upgrade may only replace its own files. Never stop another
; installation by image name or overwrite a Store execution alias.
!macro CheckFiles
  StrCpy $2 100
wait_for_exit:
  IfFileExists "$INSTDIR\rust-task-manager.exe" 0 check_cli
  ClearErrors
  FileOpen $0 "$INSTDIR\rust-task-manager.exe" a
  IfErrors busy
  FileClose $0
check_cli:
  IfFileExists "${COMMANDS}\rtm.exe" 0 ready
  System::Call 'kernel32::GetFileAttributesW(w "${COMMANDS}\rtm.exe") i.r1'
  IntOp $1 $1 & 0x400
  IntCmp $1 0 regular
  MessageBox MB_OK|MB_ICONSTOP "The rtm command is managed by Windows. Disable the app execution alias before installing the standalone version." /SD IDOK
  Abort
regular:
  ClearErrors
  FileOpen $0 "${COMMANDS}\rtm.exe" a
  IfErrors busy
  FileClose $0
  Goto ready
busy:
  Sleep 100
  IntOp $2 $2 - 1
  IntCmp $2 0 0 0 wait_for_exit
  StrCmp $Update "yes" 0 +3
  MessageBox MB_OK|MB_ICONSTOP "Update paused. Close Rust Task Manager and rtm, then try again."
  Abort
  MessageBox MB_OK|MB_ICONSTOP "Close Rust Task Manager and rtm before continuing." /SD IDOK
  Abort
ready:
!macroend

Section "Install"
  !insertmacro CheckFiles

  SetOutPath "$INSTDIR"
  File "${BIN}\rust-task-manager.exe"
  File "..\..\LICENSE"
  SetOutPath "${COMMANDS}"
  File "${BIN}\rtm.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  Delete "$SMPROGRAMS\${ID}.lnk"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\rust-task-manager.exe"

  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "SpaceCorps Technology"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\rust-task-manager.exe"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  StrCmp $Update "yes" 0 done
  Exec '"$INSTDIR\rust-task-manager.exe"'
done:
SectionEnd

Section "Uninstall"
  !insertmacro CheckFiles
  ; Only the files from above, because the person may have chosen a folder that
  ; holds something else.
  Delete "$INSTDIR\rust-task-manager.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "${COMMANDS}\rtm.exe"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$SMPROGRAMS\${ID}.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
