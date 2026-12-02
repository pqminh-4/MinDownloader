; Min Downloader — Custom NSIS MUI2 Polish Hooks
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP_STRETCH AspectFitHeight
!define MUI_WELCOMEFINISHPAGE_BITMAP_STRETCH AspectFitHeight
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${TAURIDIR}\installer\assets\nsis-sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP_STRETCH AspectFitHeight

!macro NSIS_HOOK_PREFINISHPAGE
  ; Keep desktop shortcut & immediate launch options enabled on finish page
!macroend
