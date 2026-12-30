Unicode true
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
RequestExecutionLevel user
Name "Transio"
OutFile "Transio-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Transio"
SetCompressor /SOLID lzma
SetCompressorDictSize 32
AllowSkipFiles off
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!define DEVELOPER "ventpx"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\Transio"
!define PROTOCOL "Software\Classes\transio"
!define LAUNCH '"$INSTDIR\Transio.exe" "%1"'
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"

VIProductVersion "${NUMERIC_VERSION}.0"
VIAddVersionKey "ProductName" "Transio"
VIAddVersionKey "FileDescription" "Transio Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "${DEVELOPER}"
VIAddVersionKey "LegalCopyright" "© ${DEVELOPER}"

!define MUI_ICON "payload\Transio.ico"
!define MUI_UNICON "payload\Transio.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\Transio.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

LangString FileInUse ${LANG_ENGLISH} "Cannot update $0. Quit Transio from the system tray, stop any running transio-server, then click Retry."
LangString FileInUse ${LANG_SIMPCHINESE} "无法更新 $0。请从系统托盘退出 Transio，并关闭正在运行的 transio-server，然后点击“重试”。"

Var Relaunch

; The interactive wizard runs separately from the installed single-instance app.
; Its /S child and the in-app updater share the same guarded installation section.
Function .onInit
  IfSilent silent
  InitPluginsDir
  File "/oname=$PLUGINSDIR\TransioSetupUI.exe" "payload\Transio.exe"
  ReadRegStr $1 HKCU "${UNINSTALL}" "InstallLocation"
  StrCpy $0 ""
  ${If} $1 == $INSTDIR
  ${AndIf} ${FileExists} "$INSTDIR\Transio.exe"
    ReadRegStr $0 HKCU "${UNINSTALL}" "DisplayVersion"
  ${EndIf}
  ClearErrors
  ExecWait '"$PLUGINSDIR\TransioSetupUI.exe" --transio-setup "$INSTDIR" "$0"' $1
  IfErrors fallback
  SetErrorLevel $1
  Quit
  fallback:
    Return
  silent:
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/TRANSIOPID=" $1
  IfErrors done
  StrCmp $1 "" done
  System::Call 'kernel32::OpenProcess(i 0x100000, i 0, i r1) p.r2'
  StrCmp $2 0 ready
  System::Call 'kernel32::WaitForSingleObject(p r2, i 60000) i.r3'
  System::Call 'kernel32::CloseHandle(p r2)'
  StrCmp $3 0 ready
  SetErrorLevel 2
  Quit
  ready:
    ClearErrors
    ${GetOptions} $0 "/RELAUNCH" $1
    IfErrors done
    StrCpy $Relaunch 1
  done:
FunctionEnd

Function RelaunchIfRequested
  StrCmp $Relaunch 1 0 done
  Exec '"$INSTDIR\Transio.exe"'
  done:
FunctionEnd

Function .onInstSuccess
  Call RelaunchIfRequested
FunctionEnd

; Append mode checks write access without truncating the installed executable.
Function CheckExecutable
  retry:
  IfFileExists "$INSTDIR\$0" 0 done
  ClearErrors
  FileOpen $1 "$INSTDIR\$0" a
  IfErrors blocked
  FileClose $1
  done:
    Return
  blocked:
    Call RelaunchIfRequested
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(FileInUse)" /SD IDCANCEL IDRETRY retry
    SetErrorLevel 2
    Quit
FunctionEnd

Section
  SetShellVarContext current
  StrCpy $0 "Transio.exe"
  Call CheckExecutable
  !if /FileExists "payload\transio-server.exe"
    StrCpy $0 "transio-server.exe"
    Call CheckExecutable
  !endif
  SetOutPath "$INSTDIR"
  File /r "payload\*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Transio.lnk" "$INSTDIR\Transio.exe" "" "$INSTDIR\Transio.ico"
  ReadRegStr $1 HKCU "${UNINSTALL}" "InstallLocation"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Transio"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "${DEVELOPER}"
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
  ${OrIf} $0 == '"$1\Transio.exe" "%1"'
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
  ReadRegStr $1 HKCU "${UNINSTALL}" "InstallLocation"
  ${If} $1 == $INSTDIR
    DeleteRegKey HKCU "${UNINSTALL}"
    Delete "$SMPROGRAMS\Transio.lnk"
  ${EndIf}
  !include "uninstall-files.nsh"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
