; Installer for the current user; needs no administrator rights.
; makensis -DVERSION=0.2.0 -DFILES=<folder with untab.exe> installer/untab.nsi
;
; /S            no questions; an existing installation keeps its choices
; /RELAUNCH     close Untab first and open it afterwards
; /D=<folder>   install there

Unicode true
ManifestDPIAware true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "Sections.nsh"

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
!define SETTINGS "Software\PhanLom\Untab"
!define WEBVIEW "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "Untab"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Untab"
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"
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
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP_STRETCH AspectFitHeight
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\untab.exe"
; The language is asked for once and remembered.
!define MUI_LANGDLL_REGISTRY_ROOT HKCU
!define MUI_LANGDLL_REGISTRY_KEY "${SETTINGS}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "InstallerLanguage"

!define MUI_CUSTOMFUNCTION_GUIINIT CheckWebView
!insertmacro MUI_PAGE_COMPONENTS
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckFolder
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Ukrainian"
!insertmacro MUI_RESERVEFILE_LANGDLL

LangString PROGRAM ${LANG_ENGLISH} "Untab (required)"
LangString PROGRAM ${LANG_UKRAINIAN} "Untab (обов'язково)"
LangString START_MENU ${LANG_ENGLISH} "Start menu shortcut"
LangString START_MENU ${LANG_UKRAINIAN} "Ярлик у меню «Пуск»"
LangString DESKTOP_LINK ${LANG_ENGLISH} "Desktop shortcut"
LangString DESKTOP_LINK ${LANG_UKRAINIAN} "Ярлик на робочому столі"
LangString NOT_WRITABLE ${LANG_ENGLISH} "Untab cannot be installed in this folder, because you may not write to it. Please choose another one."
LangString NOT_WRITABLE ${LANG_UKRAINIAN} "Untab не можна встановити в цю папку, бо немає дозволу на запис. Виберіть, будь ласка, іншу."
LangString CANNOT_REPLACE ${LANG_ENGLISH} "Untab could not be installed, because another program is using its files. Please try again."
LangString CANNOT_REPLACE ${LANG_UKRAINIAN} "Не вдалося встановити Untab, бо його файли використовує інша програма. Спробуйте, будь ласка, ще раз."
LangString NEEDS_WEBVIEW ${LANG_ENGLISH} "Untab needs the Microsoft Edge WebView2 Runtime, which is not installed. Open the download page now?$\n$\nYou can install it before or after Untab."
LangString NEEDS_WEBVIEW ${LANG_UKRAINIAN} "Для Untab потрібен Microsoft Edge WebView2 Runtime, а його не встановлено. Відкрити сторінку завантаження?$\n$\nЙого можна встановити до або після Untab."
LangString REMOVE_APPS ${LANG_ENGLISH} "Also remove the apps you made with Untab, with their logins and data?$\n$\nIf you choose No, they keep working and can be removed later in Windows settings."
LangString REMOVE_APPS ${LANG_UKRAINIAN} "Видалити також застосунки, створені в Untab, разом із логінами й даними?$\n$\nЯкщо вибрати «Ні», вони працюватимуть далі, а видалити їх можна буде пізніше в параметрах Windows."

!macro DeleteProgram FOLDER
  Delete "${FOLDER}\untab.exe"
  Delete "${FOLDER}\untab-*.old"
  Delete "${FOLDER}\WebView2Loader.dll"
  Delete "${FOLDER}\LICENSE"
  Delete "${FOLDER}\uninstall.exe"
  RMDir "${FOLDER}"
!macroend

Section "$(PROGRAM)" SectionProgram
  SectionIn RO
  ; Apps have programs of their own and keep running. The manager is asked to
  ; close only when a person installs Untab, not for updates in the background.
  ReadRegStr $2 HKCU "${UNINSTALL}" "InstallLocation"
  ${If} $2 == ""
    StrCpy $2 $INSTDIR
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/RELAUNCH" $1
  ${If} ${Errors}
    StrCpy $3 "no"
  ${Else}
    StrCpy $3 "yes"
  ${EndIf}
  ${If} ${FileExists} "$2\untab.exe"
    ${If} $3 == "yes"
    ${OrIfNot} ${Silent}
    ${OrIf} $2 != $INSTDIR
      ExecWait '"$2\untab.exe" --quit'
      ; A running program cannot be opened for writing.
      ${For} $1 1 40
        ClearErrors
        FileOpen $0 "$2\untab.exe" a
        ${IfNot} ${Errors}
          FileClose $0
          ${Break}
        ${EndIf}
        Sleep 250
      ${Next}
    ${EndIf}
  ${EndIf}

  ; First write the new program, then swap. Whatever goes wrong before the
  ; swap leaves the old version in working order.
  SetOutPath "$INSTDIR"
  SetOverwrite try
  Delete "$INSTDIR\untab.new"
  ClearErrors
  File "/oname=untab.new" "${FILES}\untab.exe"
  ${If} ${Errors}
    Goto failed
  ${EndIf}
  Delete "$INSTDIR\untab.exe"
  ${If} ${FileExists} "$INSTDIR\untab.exe"
    ; A running program cannot be deleted, but it can be renamed. Untab
    ; deletes these files when it starts.
    ${For} $1 1 50
      Delete "$INSTDIR\untab-$1.old"
      ${IfNot} ${FileExists} "$INSTDIR\untab-$1.old"
        ${Break}
      ${EndIf}
    ${Next}
    ClearErrors
    Rename "$INSTDIR\untab.exe" "$INSTDIR\untab-$1.old"
    ${If} ${Errors}
      Goto failed
    ${EndIf}
  ${EndIf}
  ClearErrors
  Rename "$INSTDIR\untab.new" "$INSTDIR\untab.exe"
  ${If} ${Errors}
    Rename "$INSTDIR\untab-$1.old" "$INSTDIR\untab.exe"
    Goto failed
  ${EndIf}
  Goto replaced
  failed:
    Delete "$INSTDIR\untab.new"
    ${If} $3 == "yes"
      Exec '"$2\untab.exe"'
    ${EndIf}
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(CANNOT_REPLACE)" /SD IDOK
    Abort
  replaced:
  ${If} $2 != $INSTDIR
    !insertmacro DeleteProgram "$2"
  ${EndIf}

  ; Only builds that do not link the loader statically have this file.
  File /nonfatal "${FILES}\WebView2Loader.dll"
  File "..\LICENSE"
  SetOverwrite on
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Untab"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\untab.exe,0"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "Untab"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1

  ; Untab starts in the language chosen here, unless it already has one.
  ${IfNot} ${Silent}
  ${AndIfNot} ${FileExists} "$LOCALAPPDATA\Untab\settings.json"
    StrCpy $0 "en"
    ${If} $LANGUAGE == ${LANG_UKRAINIAN}
      StrCpy $0 "uk"
    ${EndIf}
    CreateDirectory "$LOCALAPPDATA\Untab"
    FileOpen $1 "$LOCALAPPDATA\Untab\settings.json" w
    FileWrite $1 '{ "language": "$0" }'
    FileClose $1
  ${EndIf}
SectionEnd

Section "$(START_MENU)" SectionStartMenu
  CreateShortcut "$SMPROGRAMS\Untab.lnk" "$INSTDIR\untab.exe"
SectionEnd

Section "$(DESKTOP_LINK)" SectionDesktop
  CreateShortcut "$DESKTOP\Untab.lnk" "$INSTDIR\untab.exe"
SectionEnd

Section "-Finish"
  ; A shortcut from an earlier installation that is no longer wanted.
  ${IfNot} ${SectionIsSelected} ${SectionStartMenu}
    Delete "$SMPROGRAMS\Untab.lnk"
  ${EndIf}
  ${IfNot} ${SectionIsSelected} ${SectionDesktop}
    Delete "$DESKTOP\Untab.lnk"
  ${EndIf}

  ; Updates from Untab 0.2.18 and earlier close it and want it open again.
  ${If} $3 == "yes"
    Exec '"$INSTDIR\untab.exe"'
  ${ElseIf} ${Silent}
    ; Nobody may open Untab for a long time, so bring the apps up to date now.
    Exec '"$INSTDIR\untab.exe" --refresh'
  ${EndIf}
SectionEnd

Function .onInit
  ${If} ${Silent}
    ; An update must not bring back shortcuts that were deleted.
    ReadRegStr $0 HKCU "${UNINSTALL}" "InstallLocation"
    ${If} $0 != ""
      ${IfNot} ${FileExists} "$SMPROGRAMS\Untab.lnk"
        !insertmacro UnselectSection ${SectionStartMenu}
      ${EndIf}
      ${IfNot} ${FileExists} "$DESKTOP\Untab.lnk"
        !insertmacro UnselectSection ${SectionDesktop}
      ${EndIf}
    ${EndIf}
  ${Else}
    ; Same rule as in Untab: offer Ukrainian in Ukraine, unless Windows is in
    ; English.
    System::Call 'kernel32::GetUserDefaultUILanguage() i .r0'
    System::Call 'kernel32::GetUserDefaultGeoName(w .r1, i 16)'
    IntOp $0 $0 & 0x3FF
    ${If} $1 == "UA"
    ${AndIf} $0 != 9
      StrCpy $LANGUAGE ${LANG_UKRAINIAN}
    ${EndIf}
    !insertmacro MUI_LANGDLL_DISPLAY
  ${EndIf}
FunctionEnd

; Not in .onInit: texts switch to the chosen language only after it.
Function CheckWebView
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW}" "pv"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "Software\${WEBVIEW}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_YESNO|MB_ICONINFORMATION "$(NEEDS_WEBVIEW)" IDNO +2
    ExecShell "open" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
  ${EndIf}
FunctionEnd

Function CheckFolder
  ClearErrors
  CreateDirectory "$INSTDIR"
  FileOpen $0 "$INSTDIR\write.tmp" w
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(NOT_WRITABLE)"
    Abort
  ${EndIf}
  FileClose $0
  Delete "$INSTDIR\write.tmp"
FunctionEnd

Function un.onInit
  !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

Section "Uninstall"
  ExecWait '"$INSTDIR\untab.exe" --quit'
  Sleep 1000
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(REMOVE_APPS)" /SD IDNO IDNO keep
    ExecWait '"$INSTDIR\untab.exe" --remove-everything'
  keep:
  !insertmacro DeleteProgram "$INSTDIR"
  Delete "$SMPROGRAMS\Untab.lnk"
  Delete "$DESKTOP\Untab.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
  DeleteRegKey HKCU "${SETTINGS}"
  DeleteRegKey /ifempty HKCU "Software\PhanLom"
SectionEnd
