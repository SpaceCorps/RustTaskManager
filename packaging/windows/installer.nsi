; Installs RustTaskManager for the current user, without administrator rights.
;
; makensis -DVERSION=0.1.0 -DARCH=x64 -DBIN=<folder with the .exe files> -DOUT=<setup.exe> installer.nsi
; Silent install: setup.exe /S

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true

!include "MUI2.nsh"

!define NAME "RustTaskManager"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
; Windows puts this folder on the PATH of every user.
!define COMMANDS "$LOCALAPPDATA\Microsoft\WindowsApps"

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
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

Section "Install"
  ; Windows can't replace a program that runs.
  nsExec::Exec 'taskkill /F /IM rust-task-manager.exe'
  Pop $0
  Sleep 300

  SetOutPath "$INSTDIR"
  File "${BIN}\rust-task-manager.exe"
  File "..\..\LICENSE"
  SetOutPath "${COMMANDS}"
  File "${BIN}\rtm.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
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
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /F /IM rust-task-manager.exe'
  Pop $0
  Sleep 300
  ; Only the files from above, because the person may have chosen a folder that
  ; holds something else.
  Delete "$INSTDIR\rust-task-manager.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "${COMMANDS}\rtm.exe"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
