; Min Downloader v4.0 — Pure Rust Native GPUI NSIS Installer
; Supports: /S (silent), /CurrentUser, /AllUsers, /UPDATE, /P (passive), /R (relaunch),
;           /NODESKTOP, /NOEXT, /NOAUTOSTART, /D=<dir> (must be last, unquoted)

Unicode True
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!ifndef PRODUCT_VERSION
  !define PRODUCT_VERSION "4.0.0"
!endif
!ifndef PUBLISH_DIR
  !define PUBLISH_DIR "..\target\release\gpui-stage"
!endif
!ifndef ICON_PATH
  !define ICON_PATH "..\assets\icons\icon.ico"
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
InstallDirRegKey HKCU "${APP_REG_KEY}" "InstallDir"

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
Var NoDesktop
Var NoExt
Var NoAutostart
Var IsUpdate

Function WaitProcessExit
  ; Wait up to 5 seconds (10 x 500ms) for MinDownloader.exe to release binary file locks
  StrCpy $R0 0
  ${DoWhile} $R0 < 10
    nsExec::ExecToStack 'cmd /C tasklist /FI "IMAGENAME eq ${PRODUCT_EXE}" /NH | find /I "${PRODUCT_EXE}"'
    Pop $R1
    Pop $R2
    ${If} $R1 != 0
      ${ExitDo}
    ${EndIf}
    Sleep 500
    IntOp $R0 $R0 + 1
  ${Loop}
FunctionEnd

Function .onInit
  SetRegView 64
  StrCpy $IsAllUsers "0"
  StrCpy $ShouldRelaunch "0"
  StrCpy $NoDesktop "0"
  StrCpy $NoExt "0"
  StrCpy $NoAutostart "0"
  StrCpy $IsUpdate "0"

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

  ${GetOptions} $0 "/UPDATE" $1
  IfErrors +2 0
    StrCpy $IsUpdate "1"

  ${GetOptions} $0 "/P" $1
  IfErrors +2 0
    SetSilent silent

  ${GetOptions} $0 "/NODESKTOP" $1
  IfErrors +2 0
    StrCpy $NoDesktop "1"

  ${GetOptions} $0 "/NOEXT" $1
  IfErrors +2 0
    StrCpy $NoExt "1"

  ${GetOptions} $0 "/NOAUTOSTART" $1
  IfErrors +2 0
    StrCpy $NoAutostart "1"

  ; Preserve custom InstallDir from HKLM when AllUsers and /D= was not explicitly overridden.
  ; InstallDirRegKey HKCU pre-populates $INSTDIR before .onInit, so check both the default
  ; $LOCALAPPDATA path and any prior HKCU InstallDir.
  ${If} $IsAllUsers == "1"
    ReadRegStr $3 HKCU "${APP_REG_KEY}" "InstallDir"
    ${If} $INSTDIR == "$LOCALAPPDATA\${PRODUCT_NAME}"
    ${OrIf} $INSTDIR == "$3"
      ReadRegStr $2 HKLM "${APP_REG_KEY}" "InstallDir"
      ${If} $2 != ""
        StrCpy $INSTDIR "$2"
      ${Else}
        StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCT_NAME}"
      ${EndIf}
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.onInit
  SetRegView 64
FunctionEnd

Section "MainApplication" SecMain
  SetOutPath "$INSTDIR"

  ; Gracefully stop any running instances (Pure Rust GPUI, v2.x Iced, v1.1.x Avalonia, v1.0 Tauri)
  nsExec::ExecToLog 'taskkill /IM "${PRODUCT_EXE}" /F'
  nsExec::ExecToLog 'taskkill /IM "min-downloader.exe" /F'
  Call WaitProcessExit

  ; Clean up orphaned v1.1.x Avalonia / .NET 10 runtime DLLs & v1.0 Tauri binary on upgrade
  Delete "$INSTDIR\min-downloader.exe"
  Delete "$INSTDIR\min_core.dll"
  Delete "$INSTDIR\MinDownloader.dll"
  Delete "$INSTDIR\MinDownloader.pdb"
  Delete "$INSTDIR\MinDownloader.deps.json"
  Delete "$INSTDIR\MinDownloader.runtimeconfig.json"
  Delete "$INSTDIR\coreclr.dll"
  Delete "$INSTDIR\clrjit.dll"
  Delete "$INSTDIR\hostfxr.dll"
  Delete "$INSTDIR\hostpolicy.dll"
  Delete "$INSTDIR\mscordaccore.dll"
  Delete "$INSTDIR\mscordbi.dll"
  Delete "$INSTDIR\libSkiaSharp.dll"
  Delete "$INSTDIR\libHarfBuzzSharp.dll"
  Delete "$INSTDIR\av_libglesv2.dll"
  Delete "$INSTDIR\Avalonia.*.dll"
  Delete "$INSTDIR\System.*.dll"
  Delete "$INSTDIR\Microsoft.*.dll"
  Delete "$INSTDIR\SkiaSharp*.dll"
  Delete "$INSTDIR\HarfBuzzSharp*.dll"
  Delete "$INSTDIR\MicroCom*.dll"
  Delete "$INSTDIR\Tmds.*.dll"
  RMDir /r "$INSTDIR\runtimes"

  ; Install Pure Rust Native GPUI executable
  File "${PUBLISH_DIR}\${PRODUCT_EXE}"

  ; Install bundled Chrome/Edge & Firefox MV3 Browser Extensions unless /NOEXT was requested
  ${If} $NoExt != "1"
    SetOutPath "$INSTDIR\browser-extension"
    File /nonfatal /r "${PUBLISH_DIR}\browser-extension\*.*"
    SetOutPath "$INSTDIR\browser-extension-firefox"
    File /nonfatal /r "${PUBLISH_DIR}\browser-extension-firefox\*.*"
    SetOutPath "$INSTDIR"
  ${EndIf}

  ; Create Uninstaller
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Start Menu Shortcuts
  CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXE}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall ${PRODUCT_NAME}.lnk" "$INSTDIR\uninstall.exe"

  ; Desktop Shortcut (skip on /NODESKTOP or /UPDATE if user deleted it previously)
  ${If} $NoDesktop != "1"
    ${If} $IsUpdate != "1"
      CreateShortcut "$DESKTOP\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXE}"
    ${EndIf}
  ${Else}
    Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  ${EndIf}

  ; Remove startup key if explicitly disabled via /NOAUTOSTART
  ${If} $NoAutostart == "1"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCT_NAME}"
  ${EndIf}

  ; Registry entries (HKLM for AllUsers, HKCU for CurrentUser)
  ${If} $IsAllUsers == "1"
    WriteRegStr HKLM "${APP_REG_KEY}" "InstallDir" "$INSTDIR"
    WriteRegStr HKLM "${APP_REG_KEY}" "Version" "${PRODUCT_VERSION}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT_NAME}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${PRODUCT_EXE}"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKLM "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoRepair" 1
  ${Else}
    WriteRegStr HKCU "${APP_REG_KEY}" "InstallDir" "$INSTDIR"
    WriteRegStr HKCU "${APP_REG_KEY}" "Version" "${PRODUCT_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT_NAME}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${PRODUCT_EXE}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${EndIf}

  ; Relaunch safely (use explorer.exe on AllUsers so app starts de-elevated in user desktop session)
  ${If} $ShouldRelaunch == "1"
    ${If} $IsAllUsers == "1"
      Exec 'explorer.exe "$INSTDIR\${PRODUCT_EXE}"'
    ${Else}
      Exec '"$INSTDIR\${PRODUCT_EXE}"'
    ${EndIf}
  ${EndIf}
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'taskkill /IM "${PRODUCT_EXE}" /F'
  nsExec::ExecToLog 'taskkill /IM "min-downloader.exe" /F'
  Sleep 500

  ; Clean up shortcuts across both scopes safely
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
  ; Also clean legacy 32-bit WOW6432Node HKLM keys written by earlier NSIS releases
  SetRegView 32
  DeleteRegKey HKLM "${UNINSTALL_KEY}"
  DeleteRegKey HKLM "${APP_REG_KEY}"
  SetRegView 64

  ; Manifest-safe uninstall: remove ONLY known installed files/dirs — NEVER `RMDir /r "$INSTDIR"`!
  Delete "$INSTDIR\${PRODUCT_EXE}"
  Delete "$INSTDIR\min-downloader.exe"
  Delete "$INSTDIR\portable.flag"
  Delete "$INSTDIR\uninstall.exe"
  RMDir /r "$INSTDIR\browser-extension"
  RMDir /r "$INSTDIR\browser-extension-firefox"
  ; Remove install folder only if now empty (protects user data if installed into a shared folder)
  RMDir "$INSTDIR"
SectionEnd
