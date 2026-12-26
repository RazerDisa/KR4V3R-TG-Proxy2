; Установщик KR4V3R для Windows. Сборка: makensis -DVERSION=1.2.0 setup.nsi
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include x64.nsh
!include WinVer.nsh
!include LogicLib.nsh

Name "KR4V3R VPN"
OutFile "..\dist\KR4V3R-Windows-${VERSION}-Setup.exe"
; Служба работает с правами системы, поэтому её файлы лежат только там,
; где обычный пользователь не может их подменить. Выбора папки нет намеренно.
InstallDir "$PROGRAMFILES64\KR4V3R"
RequestExecutionLevel admin
BrandingText "KR4V3R ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1049 ProductName "KR4V3R VPN"
VIAddVersionKey /LANG=1049 FileDescription "Установка KR4V3R VPN"
VIAddVersionKey /LANG=1049 FileVersion "${VERSION}"
VIAddVersionKey /LANG=1049 LegalCopyright "GPL-3.0"

!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\KR4V3R"
!define WEBVIEW "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define MUI_ICON "..\ui\icon.ico"
!define MUI_UNICON "..\ui\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION Launch
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

; Через Проводник программа запускается без прав администратора.
Function Launch
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\KR4V3R.exe"'
FunctionEnd

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "Нужна 64-разрядная Windows 10 или 11." /SD IDOK
    Abort
  ${EndIf}
  StrCpy $INSTDIR "$PROGRAMFILES64\KR4V3R"
FunctionEnd

!macro StopAll
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM KR4V3R.exe'
  Pop $0
  ${If} ${FileExists} "$INSTDIR\kr4v3r-service.exe"
    nsExec::Exec '"$INSTDIR\kr4v3r-service.exe" stop'
    Pop $0
  ${EndIf}
  Sleep 500
!macroend

Section
  SetRegView 64
  ; Ярлыки общие для всех пользователей, как и служба.
  SetShellVarContext all
  !insertmacro StopAll
  SetOutPath "$INSTDIR"
  File "..\dist\KR4V3R.exe"
  File "..\dist\kr4v3r-service.exe"
  File "..\dist\wintun.dll"
  File "/oname=LICENSE.txt" "..\..\LICENSE"
  File "/oname=NOTICE.txt" "..\NOTICE.md"

  ; Окно рисует WebView2. В Windows 11 он есть, в старой Windows 10 может не быть.
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WEBVIEW}" "pv"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\${WEBVIEW}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    DetailPrint "Устанавливается Microsoft WebView2"
    File "/oname=$PLUGINSDIR\webview2.exe" "..\dist\MicrosoftEdgeWebview2Setup.exe"
    ExecWait '"$PLUGINSDIR\webview2.exe" /silent /install'
  ${EndIf}

  nsExec::ExecToLog '"$INSTDIR\kr4v3r-service.exe" install'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_ICONSTOP "Не удалось запустить службу KR4V3R. Перезагрузите компьютер и запустите установку ещё раз." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}

  CreateShortcut "$SMPROGRAMS\KR4V3R.lnk" "$INSTDIR\KR4V3R.exe"
  CreateShortcut "$DESKTOP\KR4V3R.lnk" "$INSTDIR\KR4V3R.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "${UNINST}" "DisplayName" "KR4V3R VPN"
  WriteRegStr HKLM "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST}" "DisplayIcon" "$INSTDIR\KR4V3R.exe"
  WriteRegStr HKLM "${UNINST}" "Publisher" "KR4V3R"
  WriteRegStr HKLM "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${UNINST}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINST}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD HKLM "${UNINST}" "EstimatedSize" $0
  ; Обновление из программы идёт без окон, после него программа открывается сама.
  ${If} ${Silent}
    Call Launch
  ${EndIf}
SectionEnd

Function un.onInit
  StrCpy $INSTDIR "$PROGRAMFILES64\KR4V3R"
FunctionEnd

Section Uninstall
  SetRegView 64
  SetShellVarContext all
  !insertmacro StopAll
  nsExec::ExecToLog '"$INSTDIR\kr4v3r-service.exe" uninstall'
  Pop $0
  Delete "$INSTDIR\KR4V3R.exe"
  Delete "$INSTDIR\kr4v3r-service.exe"
  Delete "$INSTDIR\wintun.dll"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\KR4V3R.lnk"
  Delete "$DESKTOP\KR4V3R.lnk"
  ; Ключ WARP, настройки и журнал. Папки называются по имени программы, чужого там нет.
  RMDir /r "$APPDATA\KR4V3R"
  SetShellVarContext current
  RMDir /r "$LOCALAPPDATA\KR4V3R"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "KR4V3R"
  DeleteRegKey HKLM "${UNINST}"
SectionEnd
