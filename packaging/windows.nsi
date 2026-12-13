Unicode true
RequestExecutionLevel user
Name "Transio"
OutFile "Transio-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Transio"
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "LogicLib.nsh"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\Transio"
!define PROTOCOL "Software\Classes\transio"
!define LAUNCH '"$INSTDIR\Transio.exe" "%1"'

VIProductVersion "${NUMERIC_VERSION}.0"
VIAddVersionKey "ProductName" "Transio"
VIAddVersionKey "FileDescription" "Transio Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Transio contributors"

!define MUI_ICON "payload\Transio.ico"
!define MUI_UNICON "payload\Transio.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\Transio.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

Section
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File /r "payload\*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Transio.lnk" "$INSTDIR\Transio.exe" "" "$INSTDIR\Transio.ico"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Transio"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\Transio.ico"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1

  ; Leave a different application's protocol handler intact.
  ReadRegStr $0 HKCR "transio\shell\open\command" ""
  ${If} $0 == ""
  ${OrIf} $0 == '${LAUNCH}'
    WriteRegStr HKCU "${PROTOCOL}" "" "URL:Transio"
    WriteRegStr HKCU "${PROTOCOL}" "URL Protocol" ""
    WriteRegStr HKCU "${PROTOCOL}\shell\open\command" "" '${LAUNCH}'
  ${EndIf}
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  ReadRegStr $0 HKCU "${PROTOCOL}\shell\open\command" ""
  ${If} $0 == '${LAUNCH}'
    DeleteRegKey HKCU "${PROTOCOL}"
  ${EndIf}
  DeleteRegKey HKCU "${UNINSTALL}"
  Delete "$SMPROGRAMS\Transio.lnk"
  !include "uninstall-files.nsh"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
