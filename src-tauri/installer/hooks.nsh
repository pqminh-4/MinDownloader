; Min Downloader — Custom NSIS MUI2 Polish & Clean Uninstall Hooks
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP_STRETCH AspectFitHeight
!define MUI_HEADERIMAGE_UNBITMAP_STRETCH AspectFitHeight
!define MUI_WELCOMEFINISHPAGE_BITMAP_STRETCH AspectFitHeight

!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove browser-extension extracted by GlassSetup so $INSTDIR is cleaned completely
  RMDir /r "$INSTDIR\browser-extension"
  RMDir "$INSTDIR"

  ; Remove Min Downloader startup & Native Messaging Host registrations on full uninstall (never during in-place upgrades)
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Min Downloader"
    DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.minstudio.mindownloader"
    DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.minstudio.mindownloader"
    DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.minstudio.mindownloader"
    DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\com.minstudio.mindownloader"
  ${EndIf}

  ; Remove Min Downloader's actual Roaming AppData folder (%APPDATA%\MinDownloader)
  ; when user checked "Delete application data" during uninstall (never during upgrades)
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$APPDATA\MinDownloader"
  ${EndIf}
!macroend
