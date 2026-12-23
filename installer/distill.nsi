; Distill installer (NSIS, per-user, unsigned).
; Build with: makensis /DVERSION=0.1.0 /DSTAGE=<staged Distill folder> /DOUTFILE=<setup exe> installer\distill.nsi
; The uninstaller removes program files only. It never touches the library
; (DISTILL_DATA_DIR, %LOCALAPPDATA%\VisualLearningConfig, %LOCALAPPDATA%\VisualLearning).
Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!insertmacro GetSize

!ifndef VERSION
  !error "Pass /DVERSION=x.y.z"
!endif
!ifndef STAGE
  !error "Pass /DSTAGE=<staged folder>"
!endif
!ifndef OUTFILE
  !define OUTFILE "Distill-Setup-${VERSION}.exe"
!endif

!define APPNAME "Distill"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Distill"

Name "${APPNAME}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Distill"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails nevershow
ShowUninstDetails nevershow
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileDescription" "${APPNAME} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Distill"

; The app icon (also in src-tauri\icons\icon.ico) for the installer and the uninstaller.
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Distill.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; WebView2 Runtime: present when the EdgeUpdate client key has a version (machine or user).
Function CheckWebView2
  ClearErrors
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${If} $0 != ""
  ${AndIf} $0 != "0.0.0.0"
    Return
  ${EndIf}
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${If} $0 != ""
  ${AndIf} $0 != "0.0.0.0"
    Return
  ${EndIf}
  ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${If} $0 != ""
  ${AndIf} $0 != "0.0.0.0"
    Return
  ${EndIf}
  MessageBox MB_OK|MB_ICONEXCLAMATION "Microsoft Edge WebView2 Runtime was not found.$\r$\n$\r$\nDistill needs it to show its window. Install it from:$\r$\nhttps://developer.microsoft.com/microsoft-edge/webview2/$\r$\n(choose the Evergreen Standalone Installer), then start Distill.$\r$\n$\r$\nThe installation will continue." /SD IDOK
FunctionEnd

Section "Install"
  Call CheckWebView2
  SetOutPath "$INSTDIR"
  File "${STAGE}\Distill.exe"
  File "${STAGE}\distill-engine.exe"
  ; The PDF reader library (change local-sources-r2): the engine binds to it from its own folder.
  File "${STAGE}\pdfium.dll"
  ; The Visual C++ runtime: Windows does not always have it, and a program looks in its own folder first.
  File "${STAGE}\vcruntime140.dll"
  SetOutPath "$INSTDIR\pdfium-licenses"
  File "${STAGE}\pdfium-licenses\*.*"
  ; The licence texts of the speech engine (transcribe.cpp and what it includes).
  SetOutPath "$INSTDIR\transcribe-licenses"
  File "${STAGE}\transcribe-licenses\*.*"
  SetOutPath "$INSTDIR\ui"
  File /r "${STAGE}\ui\*.*"
  SetOutPath "$INSTDIR\tools"
  File "${STAGE}\tools\yt-dlp.exe"
  File "${STAGE}\tools\transcribe-cli.exe"
  ; The libraries of the speech engine: one CPU module for each processor level (tools\transcribe\build.ps1).
  File "${STAGE}\tools\transcribe.dll"
  File "${STAGE}\tools\ggml*.dll"
  File "${STAGE}\tools\msvcp140.dll"
  File "${STAGE}\tools\vcruntime140.dll"
  File "${STAGE}\tools\vcruntime140_1.dll"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateShortcut "$SMPROGRAMS\Distill.lnk" "$INSTDIR\Distill.exe" "" "$INSTDIR\Distill.exe" 0

  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "Distill"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\Distill.exe"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  ; Program files only. Library folders are never touched. RMDir without /r so
  ; a folder that still holds foreign files is left alone.
  Delete "$INSTDIR\Distill.exe"
  Delete "$INSTDIR\distill-engine.exe"
  Delete "$INSTDIR\pdfium.dll"
  Delete "$INSTDIR\vcruntime140.dll"
  RMDir /r "$INSTDIR\pdfium-licenses"
  RMDir /r "$INSTDIR\transcribe-licenses"
  Delete "$INSTDIR\tools\yt-dlp.exe"
  Delete "$INSTDIR\tools\transcribe-cli.exe"
  Delete "$INSTDIR\tools\transcribe.dll"
  Delete "$INSTDIR\tools\ggml*.dll"
  Delete "$INSTDIR\tools\msvcp140.dll"
  Delete "$INSTDIR\tools\vcruntime140.dll"
  Delete "$INSTDIR\tools\vcruntime140_1.dll"
  RMDir "$INSTDIR\tools"
  RMDir /r "$INSTDIR\ui"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Distill.lnk"
  DeleteRegKey HKCU "${UNINSTKEY}"
SectionEnd
