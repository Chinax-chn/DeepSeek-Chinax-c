Unicode true
RequestExecutionLevel user

!define APPNAME "DeepSeek"
!define COMPANY "Chinax-c"
!define VERSION "1.0.0.0"
!define EXE "deepseek-desktop.exe"
!define UNINSTKEY "{A1B2C3D4-E5F6-4A7B-8C9D-ChinaxcDs}"

Name "${APPNAME}"
OutFile "C:\Temp\DeepSeek-1.0.0-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\DeepSeek"
InstallDirRegKey HKCU "Software\DeepSeek" "InstallDir"

VIProductVersion "${VERSION}"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "CompanyName" "${COMPANY}"
VIAddVersionKey "FileDescription" "${APPNAME} Installer"
VIAddVersionKey "LegalCopyright" "Copyright (c) ${COMPANY}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "Install"
  SetOutPath "$INSTDIR"
  File "H:\我的个人工作台\07-历史会话\2026-12-06-01-57-52\DeepSeek源码改造\DeepSeek-Chinax-c\src-tauri\target\release\deepseek-desktop.exe"

  WriteRegStr HKCU "Software\DeepSeek" "InstallDir" "$INSTDIR"

  ; Start menu shortcut
  CreateDirectory "$SMPROGRAMS\${COMPANY}"
  CreateShortcut "$SMPROGRAMS\${COMPANY}\${APPNAME}.lnk" "$INSTDIR\${EXE}"
  CreateShortcut "$SMPROGRAMS\${COMPANY}\Uninstall ${APPNAME}.lnk" "$INSTDIR\Uninstall ${APPNAME}.exe"

  ; Desktop shortcut
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXE}"

  ; Uninstaller
  WriteUninstaller "$INSTDIR\Uninstall ${APPNAME}.exe"

  ; Add/Remove Programs entry (shows in Control Panel)
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "Publisher" "${COMPANY}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "UninstallString" "$INSTDIR\Uninstall ${APPNAME}.exe"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "NoRepair" 1

  ; The app renders pages through the WebView2 runtime that ships with Windows.
  ; Clean Windows 10 installs (notably LTSC and some Enterprise images) lack it,
  ; so detect it and fetch the Evergreen bootstrapper when missing.
  Call EnsureWebView2
  Pop $0
  StrCmp $0 "1" webview_done webview_missing
webview_missing:
  MessageBox MB_YESNO "未检测到 WebView2 运行时，${APPNAME} 需要它才能显示页面。$\n$\n是否现在自动下载并安装？(约 2 分钟，需要联网，安装时会弹出一次管理员授权)" /SD IDYES IDNO webview_done
  DetailPrint "正在下载 WebView2 运行时..."
  nsExec::ExecToLog 'powershell -NoProfile -ExecutionPolicy Bypass -Command "[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -Uri $\"https://go.microsoft.com/fwlink/?linkid=2124701$\" -OutFile $\"$TEMP\MicrosoftEdgeWebview2Setup.exe$\""'
  Pop $0
  IfFileExists "$TEMP\MicrosoftEdgeWebview2Setup.exe" 0 webview_fail
  DetailPrint "正在安装 WebView2 运行时..."
  ExecShellWait "runas" "$TEMP\MicrosoftEdgeWebview2Setup.exe" "/silent /install" SW_SHOWNORMAL
  Delete "$TEMP\MicrosoftEdgeWebview2Setup.exe"
  Call EnsureWebView2
  Pop $0
  StrCmp $0 "1" webview_done webview_fail
webview_fail:
  MessageBox MB_ICONEXCLAMATION "WebView2 自动安装未成功。请到微软官网手动安装 WebView2 Runtime 后再运行 ${APPNAME}：$\nhttps://developer.microsoft.com/microsoft-edge/webview2/" /SD IDOK
  Goto webview_done
webview_done:
SectionEnd

; Checks the three registry locations the WebView2 runtime registers its
; version under (machine-wide 64/32 views and per-user). Pushes "1" when the
; runtime is present, "0" when missing.
Function EnsureWebView2
  Push $0
  ClearErrors
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  IfErrors 0 webview_found
  ClearErrors
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  IfErrors 0 webview_found
  ClearErrors
  ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  IfErrors 0 webview_found
  Pop $0
  Push "0"
  Return
webview_found:
  Pop $0
  Push "1"
FunctionEnd

Section "Uninstall"
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\Uninstall ${APPNAME}.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${COMPANY}\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${COMPANY}\Uninstall ${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${COMPANY}"
  Delete "$DESKTOP\${APPNAME}.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}"
  DeleteRegKey HKCU "Software\DeepSeek"
SectionEnd
