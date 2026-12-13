; Min Downloader — Native Avalonia (.NET 10 + Rust min-core) NSIS Installer
; Supports: /S (silent), /CurrentUser, /AllUsers, /UPDATE, /R (relaunch), /D=<dir>

Unicode True
!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef PRODUCT_VERSION
  !define PRODUCT_VERSION "1.1.1"
!endif
!ifndef PUBLISH_DIR
  !define PUBLISH_DIR "..\apps\min-downloader-avalonia\MinDownloader.App\bin\Release\net10.0-windows\win-x64\publish"
!endif
!ifndef ICON_PATH
  !define ICON_PATH "..\src-tauri\icons\icon.ico"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\target\release\bundle\nsis\Min Downloader_${PRODUCT_VERSION}_x64-setup.exe"
!endif

!define PRODUCT_NAME "Min Downloader"
!define PRODUCT_PUBLISHER "Min Studio"
!define PRODUCT_EXE "MinDownloader.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"
!define APP_REG_KEY "Software\${PRODUCT_PUBLISHER}\${PRODUCT_NAME}"

Name "${PRODUCT_NAME} ${PRODUCT_VERSION}"
OutFile "${OUT_FILE}"
RequestExecutionLevel highest
SetCompressor /SOLID lzma
InstallDir "$LOCALAPPDATA\${PRODUCT_NAME}"

!define MUI_ICON "${ICON_PATH}"
!define MUI_UNICON "${ICON_PATH}"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Vietnamese"
!insertmacro MUI_LANGUAGE "English"

Var IsAllUsers
Var ShouldRelaunch

Function .onInit
  StrCpy $IsAllUsers "0"
  StrCpy $ShouldRelaunch "0"

  ${GetParameters} $0
  ${GetOptions} $0 "/AllUsers" $1
  IfErrors +3 0
    StrCpy $IsAllUsers "1"
    SetShellVarContext all
  ${GetOptions} $0 "/CurrentUser" $1
  IfErrors +3 0
    StrCpy $IsAllUsers "0"
    SetShellVarContext current
  ${GetOptions} $0 "/R" $1
  IfErrors +2 0
    StrCpy $ShouldRelaunch "1"

  ; Default install directory when /D= not provided
  StrCmp $INSTDIR "$LOCALAPPDATA\${PRODUCT_NAME}" 0 +3
    StrCmp $IsAllUsers "1" 0 +2
      StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCT_NAME}"
FunctionEnd

Section "MainApplication" SecMain
  SetOutPath "$INSTDIR"

  ; Gracefully stop any running instances (Avalonia + legacy Tauri)
  nsExec::ExecToLog 'taskkill /IM "${PRODUCT_EXE}" /F'
  nsExec::ExecToLog 'taskkill /IM "min-downloader.exe" /F'

  ; Install complete Avalonia + Rust min_core.dll + bundled browser-extension/ tree
  File /r "${PUBLISH_DIR}\*.*"

  ; Create Uninstaller
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Start Menu & Desktop Shortcuts
  CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXE}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall ${PRODUCT_NAME}.lnk" "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXE}"

  ; Registry entries (HKLM for AllUsers, HKCU for CurrentUser)
  StrCmp $IsAllUsers "1" 0 write_hkcu
    WriteRegStr HKLM "${APP_REG_KEY}" "InstallDir" "$INSTDIR"
    WriteRegStr HKLM "${APP_REG_KEY}" "Version" "${PRODUCT_VERSION}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT_NAME}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${PRODUCT_EXE}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoRepair" 1
    Goto done_reg

  write_hkcu:
    WriteRegStr HKCU "${APP_REG_KEY}" "InstallDir" "$INSTDIR"
    WriteRegStr HKCU "${APP_REG_KEY}" "Version" "${PRODUCT_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT_NAME}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${PRODUCT_EXE}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  done_reg:
    StrCmp $ShouldRelaunch "1" 0 +2
      Exec '"$INSTDIR\${PRODUCT_EXE}"'
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'taskkill /IM "${PRODUCT_EXE}" /F'
  nsExec::ExecToLog 'taskkill /IM "min-downloader.exe" /F'

  ; Clean up both scopes safely
  SetShellVarContext all
  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  RMDir /r "$SMPROGRAMS\${PRODUCT_NAME}"
  SetShellVarContext current
  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  RMDir /r "$SMPROGRAMS\${PRODUCT_NAME}"

  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCT_NAME}"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${APP_REG_KEY}"
  DeleteRegKey HKLM "${UNINSTALL_KEY}"
  DeleteRegKey HKLM "${APP_REG_KEY}"

  ; Remove installed files including bundled browser-extension/
  RMDir /r "$INSTDIR\browser-extension"
  RMDir /r "$INSTDIR"
SectionEnd
