; Installer for the current user; needs no administrator rights.
; makensis -DVERSION=0.1.0 -DFILES=<folder with untab.exe> installer/untab.nsi

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef FILES
  !define FILES "..\dist"
!endif
!ifndef OUTPUT
  !define OUTPUT "..\dist\Untab-Setup.exe"
!endif
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\PhanLom.Untab"
!define WEBVIEW "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "Untab"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Untab"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "Untab ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Untab"
VIAddVersionKey "FileDescription" "Untab Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License"

!define MUI_ICON "..\assets\untab.ico"
!define MUI_UNICON "..\assets\untab.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\untab.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Untab"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW}" "pv"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "Software\${WEBVIEW}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_YESNO|MB_ICONINFORMATION "Untab needs the Microsoft Edge WebView2 Runtime, which is not installed. Open the download page now?$\n$\nYou can install it before or after Untab." /SD IDNO IDNO +2
    ExecShell "open" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
  ${EndIf}
FunctionEnd

Section
  ; The manager may be open during an update. Apps have programs of their own
  ; and keep running; the new version refreshes them when it starts.
  ${If} ${FileExists} "$INSTDIR\untab.exe"
    ExecWait '"$INSTDIR\untab.exe" --quit'
    ; A program can be deleted only after it has closed.
    ${For} $1 1 40
      Sleep 250
      ClearErrors
      Delete "$INSTDIR\untab.exe"
      ${IfNot} ${Errors}
        ${Break}
      ${EndIf}
    ${Next}
  ${EndIf}
  SetOutPath "$INSTDIR"
  File "${FILES}\untab.exe"
  ; Only builds that do not link the loader statically have this file.
  File /nonfatal "${FILES}\WebView2Loader.dll"
  File "..\LICENSE"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Untab.lnk" "$INSTDIR\untab.exe"

  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Untab"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\untab.exe,0"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "Untab"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1

  ; An update started from Untab opens it again.
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/RELAUNCH" $1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\untab.exe"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  ExecWait '"$INSTDIR\untab.exe" --quit'
  Sleep 1000
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also remove the apps you made with Untab, with their logins and data?$\n$\nIf you choose No, they keep working and can be removed later in Windows settings." /SD IDNO IDNO keep
    ExecWait '"$INSTDIR\untab.exe" --remove-everything'
  keep:
  Delete "$INSTDIR\untab.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Untab.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
