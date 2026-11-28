Unicode True
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.1.4"
!endif

!define APP_NAME "Ritepad"
!define EXE_NAME "Ritepad.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ritepad"

Name "${APP_NAME}"
OutFile "..\target\Ritepad-windows-x86_64-Setup.exe"
InstallDir "$LOCALAPPDATA\${APP_NAME}"
InstallDirRegKey HKCU "Software\${APP_NAME}" "Install_Dir"
RequestExecutionLevel user

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "CompanyName" "Ritepad Contributors"
VIAddVersionKey "FileDescription" "${APP_NAME} Installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License"

!define MUI_ICON "..\assets\app-icon.ico"
!define MUI_UNICON "..\assets\app-icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE_NAME}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "${APP_NAME}" SecMain
  SectionIn RO

  ; Ensure any running instance exits cleanly without flashing a console window
  nsExec::ExecToStack 'taskkill /F /IM "${EXE_NAME}"'
  Pop $0
  Pop $1
  Sleep 450

  SetOutPath "$INSTDIR"
  File "..\target\x86_64-pc-windows-msvc\release\${EXE_NAME}"
  File /nonfatal "..\LICENSE"

  WriteRegStr HKCU "Software\${APP_NAME}" "Install_Dir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${EXE_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Ritepad Contributors"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ; Register ProgID, Open With entries, and Windows Settings Default Apps Capabilities (HKCU)
  WriteRegStr HKCU "Software\Classes\Ritepad.Document" "" "Ritepad Document"
  WriteRegStr HKCU "Software\Classes\Ritepad.Document\DefaultIcon" "" "$INSTDIR\${EXE_NAME},0"
  WriteRegStr HKCU "Software\Classes\Ritepad.Document\shell\open\command" "" '"$INSTDIR\${EXE_NAME}" "%1"'

  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}" "FriendlyAppName" "${APP_NAME}"
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\shell\open\command" "" '"$INSTDIR\${EXE_NAME}" "%1"'
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".md" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".markdown" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".txt" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".json" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".rs" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".py" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".js" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".ts" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".jsx" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".tsx" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".html" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".css" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".cpp" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".c" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".h" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".hpp" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".java" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".go" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".cs" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".sql" ""
  WriteRegStr HKCU "Software\Classes\Applications\${EXE_NAME}\SupportedTypes" ".sh" ""

  WriteRegStr HKCU "Software\Classes\.md\OpenWithProgids" "Ritepad.Document" ""
  WriteRegStr HKCU "Software\Classes\.markdown\OpenWithProgids" "Ritepad.Document" ""
  WriteRegStr HKCU "Software\Classes\.txt\OpenWithProgids" "Ritepad.Document" ""
  WriteRegStr HKCU "Software\Classes\.json\OpenWithProgids" "Ritepad.Document" ""

  WriteRegStr HKCU "Software\${APP_NAME}\Capabilities" "ApplicationName" "${APP_NAME}"
  WriteRegStr HKCU "Software\${APP_NAME}\Capabilities" "ApplicationDescription" "Fast, lightweight Markdown, JSON and code editor"
  WriteRegStr HKCU "Software\${APP_NAME}\Capabilities\FileAssociations" ".md" "Ritepad.Document"
  WriteRegStr HKCU "Software\${APP_NAME}\Capabilities\FileAssociations" ".markdown" "Ritepad.Document"
  WriteRegStr HKCU "Software\${APP_NAME}\Capabilities\FileAssociations" ".txt" "Ritepad.Document"
  WriteRegStr HKCU "Software\${APP_NAME}\Capabilities\FileAssociations" ".json" "Ritepad.Document"
  WriteRegStr HKCU "Software\RegisteredApplications" "${APP_NAME}" "Software\${APP_NAME}\Capabilities"

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${EXE_NAME}" "" "$INSTDIR\${EXE_NAME}" 0
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${EXE_NAME}" "" "$INSTDIR\${EXE_NAME}" 0
SectionEnd

Function .onInstSuccess
  ; Auto-updater invokes installer with /S and relies on automatic relaunch after update
  IfSilent 0 done
    Exec '"$INSTDIR\${EXE_NAME}"'
  done:
FunctionEnd

Section "Uninstall"
  nsExec::ExecToStack 'taskkill /F /IM "${EXE_NAME}"'
  Pop $0
  Pop $1
  Sleep 450

  Delete "$INSTDIR\${EXE_NAME}"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"
  Delete "$DESKTOP\${APP_NAME}.lnk"

  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\${APP_NAME}"
  DeleteRegKey HKCU "Software\Classes\Ritepad.Document"
  DeleteRegKey HKCU "Software\Classes\Applications\${EXE_NAME}"
  DeleteRegValue HKCU "Software\Classes\.md\OpenWithProgids" "Ritepad.Document"
  DeleteRegValue HKCU "Software\Classes\.markdown\OpenWithProgids" "Ritepad.Document"
  DeleteRegValue HKCU "Software\Classes\.txt\OpenWithProgids" "Ritepad.Document"
  DeleteRegValue HKCU "Software\Classes\.json\OpenWithProgids" "Ritepad.Document"
  DeleteRegValue HKCU "Software\RegisteredApplications" "${APP_NAME}"

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
