Unicode True
RequestExecutionLevel user
Name "Last Markdown Rust"
OutFile "..\dist\Last-Markdown-Rust-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Last Markdown Rust"
SetCompressor /SOLID lzma
Icon "..\build\icon.ico"
UninstallIcon "..\build\icon.ico"
!include MUI2.nsh
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\LastMarkdownRust"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"
Section
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File /oname=Last-Markdown-Rust.exe "..\target\release\last-markdown.exe"
  File "..\LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Last Markdown Rust.lnk" "$INSTDIR\Last-Markdown-Rust.exe"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "Last Markdown Rust"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\Last-Markdown-Rust.exe"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd
Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\Last Markdown Rust.lnk"
  Delete "$INSTDIR\Last-Markdown-Rust.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
