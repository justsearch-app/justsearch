; The shell around `jsr programs` (crates/jsr/README.md, "Installed programs"): unpack to a temporary
; folder, let the program put itself in place, then make the shortcut and the uninstall entry.
; Built by build.py, which defines APP (the folder with the files), OUT, VERSION, NUMBER, SIZE_KB, SIZE_MB and
; the pictures ICON and SIDE, both drawn by ../icon.py.
Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
SpaceTexts none
ManifestDPIAware true
ManifestSupportedOS Win10
Name "JustSearch"
OutFile "${OUT}"
BrandingText "JustSearch ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow

!include MUI2.nsh
!include FileFunc.nsh
!include Sections.nsh
!include LogicLib.nsh
!include WinVer.nsh
!include WordFunc.nsh
!include x64.nsh

!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\JustSearch Desktop"
!define LINK "$SMPROGRAMS\JustSearch Desktop.lnk"
!define WEBVIEW "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

VIProductVersion "${NUMBER}"
VIAddVersionKey ProductName "JustSearch"
VIAddVersionKey FileDescription "JustSearch setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "JustSearch Contributors, Apache License 2.0"

; The one place for signing: both commands get the finished file as %1. Without SIGN nothing is signed.
!ifdef SIGN
  !finalize '${SIGN} "%1"'
  !uninstfinalize '${SIGN} "%1"'
!endif

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDE}"
!define MUI_WELCOMEPAGE_TITLE "JustSearch"
!define MUI_WELCOMEPAGE_TEXT "Finds your own files by what is in them. Your files stay on this computer.$\r$\n$\r$\nThis installs JustSearch for you only, without administrator rights. It needs about ${SIZE_MB} MB, and later about half the size of your documents for the index.$\r$\n$\r$\nIf it is already here, it is updated: your settings, Spaces and index stay. The former JustSearch was another program and is left alone.$\r$\n$\r$\n${VERSION}"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "JustSearch is ready"
!define MUI_FINISHPAGE_TEXT "Find it in the Start menu as JustSearch Desktop. Choose a folder there and type a few words you remember.$\r$\n$\r$\nScans, searching by meaning, pictures and recordings each need a download. JustSearch asks you before each one."
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Open JustSearch"
!define MUI_FINISHPAGE_RUN_FUNCTION OpenIt
!insertmacro MUI_PAGE_FINISH

!define MUI_UNCONFIRMPAGE_TEXT_TOP "This removes JustSearch with its background updates, shortcuts and connections to assistants, never your documents. Settings, Spaces, index and downloads stay unless you choose otherwise on the next page. After installing again, turn on what you want."
!insertmacro MUI_UNPAGE_CONFIRM
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_COMPONENTSPAGE_TEXT_TOP "Choose what to remove. Deleted Spaces are gone for good. Settings and index can be made again only by choosing your folders and reading all files once more."
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function OpenIt
  ; Through Explorer, so that the window is nobody's child and inherits nothing from this setup.
  Exec '"$WINDIR\explorer.exe" "${LINK}"'
FunctionEnd

!macro Once
  System::Call 'kernel32::CreateMutex(p 0, i 0, t "JustSearchDesktopSetup") p .r1 ?e'
  Pop $0
  ${If} $0 = 183
    MessageBox MB_OK|MB_ICONINFORMATION "Another JustSearch setup is already running." /SD IDOK
    SetErrorLevel 14
    Quit
  ${EndIf}
  ; One fixed place, also when /D= asks for another: only a folder of our own is ever replaced.
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\JustSearch Desktop"
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "JustSearch needs 64-bit Windows." /SD IDOK
    SetErrorLevel 15
    Quit
  ${EndIf}
  !insertmacro Once
  ${IfNot} ${AtLeastWaaS} 21H2
  ${OrIfNot} ${AtLeastWin11}
    MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "JustSearch was only tried on Windows 11. Install it anyway?" /SD IDOK IDOK older
    SetErrorLevel 15
    Quit
    older:
  ${EndIf}
FunctionEnd


; Pushes 1 if the program folder holds more than its list.
Function un.AnythingElse
  StrCpy $3 0
  FindFirst $4 $5 "$INSTDIR\*"
  ${DoWhile} $5 != ""
    ${If} $5 != "."
    ${AndIf} $5 != ".."
    ${AndIf} $5 != "programs.txt"
      StrCpy $3 1
    ${EndIf}
    FindNext $4 $5
  ${Loop}
  FindClose $4
  Push $3
FunctionEnd

; Runs `jsr programs`. $0: its exit code, $1: what it says. The text comes as a file in Windows' own
; letters: nsExec reads the output of a program in the old code page of this computer.
!macro Programs COMMAND
  Delete "$PLUGINSDIR\told.txt"
  nsExec::ExecToStack '${COMMAND} --told "$PLUGINSDIR\told.txt"'
  Pop $0
  Pop $1
  ClearErrors
  FileOpen $3 "$PLUGINSDIR\told.txt" r
  ${IfNot} ${Errors}
    StrCpy $1 ""
    ${Do}
      ClearErrors
      FileReadUTF16LE $3 $4
      ${If} ${Errors}
        ${ExitDo}
      ${EndIf}
      StrCpy $1 "$1$4"
    ${Loop}
    FileClose $3
  ${EndIf}
!macroend

; $0: exit code of `jsr programs`, $1: its line. Sets $2 to the message for the person.
!macro Explain
  ${Select} $0
    ${Case} 10
      StrCpy $2 "JustSearch is open. Close its window, then choose Retry."
    ${Case} 11
      StrCpy $2 "JustSearch is still reading a file in the background. Wait a minute, then choose Retry."
    ${Case} 12
      StrCpy $2 "Another program is using JustSearch: perhaps an assistant such as Claude, or a terminal that stands in its folder. Close it, then choose Retry."
    ${Case} 13
      StrCpy $2 "The background updates could not be turned off: $1"
    ${Case} 17
      StrCpy $2 "A part of JustSearch could not be removed: $1$\r$\n$\r$\nIts background updates are off and it may no longer start. Choose Retry, or start the uninstaller again after a restart of Windows."
    ${Case} 18
      StrCpy $2 "A newer JustSearch was used on this computer, and this older one could not open its index. Use the newer setup file."
    ${Case} 19
      StrCpy $2 "JustSearch is still downloading a model, also while its window is closed. Wait for it, or open JustSearch and cancel the download, then choose Retry."
    ${CaseElse}
      StrCpy $2 "It did not work: $1"
  ${EndSelect}
  ${If} $0 == 20
    StrCpy $2 $1
  ${EndIf}
!macroend

Section
  SetDetailsPrint textonly
  ; An older setup asks first. A test build has no number and asks nothing.
  ReadRegStr $0 HKCU "${KEY}" Number
  ${If} $0 != ""
  ${AndIf} "${NUMBER}" != "0.0.0.0"
    ${VersionCompare} "$0" "${NUMBER}" $1
    ${If} $1 == 1
      MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "A newer JustSearch is installed already. Put the older version ${VERSION} in its place?" /SD IDOK IDOK older
      SetErrorLevel 1
      Quit
      older:
    ${EndIf}
  ${EndIf}
  DetailPrint "Unpacking..."
  InitPluginsDir
  SetOutPath "$PLUGINSDIR\app"
  ClearErrors
  File "${APP}\*"
  WriteUninstaller "$PLUGINSDIR\app\uninstall.exe"
  ; Out of the folder again: a folder that is somebody's current one cannot be renamed.
  SetOutPath "$PROFILE"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "The files could not be unpacked. Is the disk full? Nothing was changed." /SD IDOK
    SetErrorLevel 1
    Quit
  ${EndIf}
  again:
  DetailPrint "Installing. A background check that is working now is asked to stop first..."
  !insertmacro Programs '"$PLUGINSDIR\app\jsr.exe" programs install "$PLUGINSDIR\app" "$INSTDIR"'
  ${If} $0 != 0
    !insertmacro Explain
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$2$\r$\n$\r$\nNothing was changed." /SD IDCANCEL IDRETRY again
    ${If} $0 == "error"
      StrCpy $0 16
    ${EndIf}
    SetErrorLevel $0
    Quit
  ${EndIf}
  CreateShortcut "${LINK}" "$INSTDIR\letter.exe" "--installed" "$INSTDIR\justsearch.ico" 0 SW_SHOWNORMAL "" "Find your own files by what is in them"
  WriteRegStr HKCU "${KEY}" DisplayName "JustSearch Desktop"
  WriteRegStr HKCU "${KEY}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${KEY}" Number "${NUMBER}"
  WriteRegStr HKCU "${KEY}" Publisher "JustSearch"
  WriteRegStr HKCU "${KEY}" URLInfoAbout "https://github.com/justsearch-app/justsearch"
  WriteRegStr HKCU "${KEY}" HelpLink "https://github.com/justsearch-app/justsearch/issues"
  WriteRegStr HKCU "${KEY}" DisplayIcon "$INSTDIR\justsearch.ico"
  WriteRegStr HKCU "${KEY}" InstallLocation "$INSTDIR"
  WriteRegStr HKCU "${KEY}" UninstallString '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" QuietUninstallString '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" EstimatedSize ${SIZE_KB}
  WriteRegDWORD HKCU "${KEY}" NoModify 1
  WriteRegDWORD HKCU "${KEY}" NoRepair 1
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW}" pv
  ${If} $0 == ""
    ReadRegStr $0 HKCU "Software\${WEBVIEW}" pv
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_OK|MB_ICONEXCLAMATION "JustSearch is installed, but its window needs Microsoft Edge WebView2, which is missing here. Windows 11 normally has it. Get the $\"Evergreen$\" runtime from Microsoft's WebView2 page." /SD IDOK
  ${EndIf}
SectionEnd

Section "un.JustSearch"
  SectionIn RO
  SetDetailsPrint textonly
  DetailPrint "Removing JustSearch. A background check that is working now is asked to stop first..."
  InitPluginsDir
  SetOutPath "$PROFILE"
  StrCpy $7 ""
  ; An uninstall that was cut short: jsr.exe goes after every other program, so nothing is left but this.
  ; Looked for by name: a person's own files do not count.
  ${IfNot} ${FileExists} "$INSTDIR\onnxruntime.dll"
  ${AndIfNot} ${FileExists} "$INSTDIR\WebView2Loader.dll"
  ${AndIfNot} ${FileExists} "$INSTDIR\jsr.exe"
  ${AndIfNot} ${FileExists} "$INSTDIR\jsr-embed.exe"
  ${AndIfNot} ${FileExists} "$INSTDIR\jsr-ocr.exe"
  ${AndIfNot} ${FileExists} "$INSTDIR\jsr-run.exe"
  ${AndIfNot} ${FileExists} "$INSTDIR\letter.exe"
    Call un.Choice
    ${If} $6 != ""
      ; Only the programs know which of the files are ours. Settings and index may be gone already.
      ${If} ${FileExists} "$APPDATA\JustSearch Desktop\*.*"
      ${OrIf} ${FileExists} "$LOCALAPPDATA\JustSearch Desktop\*.*"
        MessageBox MB_OK|MB_ICONEXCLAMATION "Nothing was removed. Your settings, Spaces, index and downloads are deleted by JustSearch's own programs, and those are already gone.$\r$\n$\r$\nTo delete them, run the JustSearch setup again, then uninstall with the same choice.$\r$\n$\r$\nTo keep them, start the uninstaller again without that choice." /SD IDOK
        SetErrorLevel 20
        Quit
      ${EndIf}
    ${EndIf}
    Goto removed
  ${EndIf}
  ${IfNot} ${FileExists} "$INSTDIR\jsr.exe"
    MessageBox MB_OK|MB_ICONSTOP "A program file is missing, perhaps removed by a virus scanner. Install JustSearch again, then uninstall it." /SD IDOK
    SetErrorLevel 1
    Quit
  ${EndIf}
  again:
  ${If} $7 == ""
    ClearErrors
    CopyFiles /SILENT "$INSTDIR\jsr.exe" "$PLUGINSDIR\jsr.exe"
    ${If} ${Errors}
      Delete "$PLUGINSDIR\jsr.exe"
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Removing JustSearch needs about 30 MB of free space for a moment, and the disk seems to be full. Free some space, then choose Retry.$\r$\n$\r$\nNothing was removed." /SD IDCANCEL IDRETRY again
      SetErrorLevel 16
      Quit
    ${EndIf}
    StrCpy $7 "copied"
  ${EndIf}
  Call un.Choice
  !insertmacro Programs '"$PLUGINSDIR\jsr.exe" programs remove "$INSTDIR"$6'
  ${If} $0 != 0
    !insertmacro Explain
    ${If} $0 != 17
      StrCpy $2 "$2$\r$\n$\r$\nJustSearch is still installed."
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$2" /SD IDCANCEL IDRETRY again
    ${If} $0 == "error"
      StrCpy $0 16
    ${EndIf}
    SetErrorLevel $0
    Quit
  ${EndIf}
  ; After a deletion always; otherwise only what a person has to take out of another program.
  ${If} $6 != ""
    MessageBox MB_OK|MB_ICONINFORMATION "$1" /SD IDOK
  ${ElseIf} $1 != ""
    MessageBox MB_OK|MB_ICONINFORMATION "JustSearch was removed.$\r$\n$\r$\n$1" /SD IDOK
  ${EndIf}
  removed:
  ; The programs are gone. First what points to them, then this uninstaller: cut short anywhere, no entry is
  ; left that starts nothing. What cannot go after that harms nobody, and the next setup uses it again.
  Delete "${LINK}"
  DeleteRegKey HKCU "${KEY}"
  ${For} $3 1 50
    Delete "$INSTDIR\uninstall.exe"
    ${IfNot} ${FileExists} "$INSTDIR\uninstall.exe"
      ${ExitFor}
    ${EndIf}
    Sleep 100
  ${Next}
  RMDir "$INSTDIR.new"
  ${IfNot} ${FileExists} "$INSTDIR\uninstall.exe"
  ${AndIf} ${FileExists} "$INSTDIR\programs.txt"
    ; Emptied, it says that the folder is ours, should somebody's own files keep it here.
    ClearErrors
    FileOpen $3 "$INSTDIR\programs.txt" w
    ${IfNot} ${Errors}
      FileClose $3
    ${EndIf}
    Call un.AnythingElse
    Pop $3
    ${If} $3 == 0
      Delete "$INSTDIR\programs.txt"
    ${EndIf}
  ${EndIf}
  RMDir "$INSTDIR"
SectionEnd

; Does nothing itself: the programs delete the data before they go, so a failure leaves them here.
Section /o "un.Also delete settings, Spaces, index and downloads" CHOICE
SectionEnd

Function un.Choice
  StrCpy $6 ""
  ${If} ${SectionIsSelected} ${CHOICE}
    StrCpy $6 " --data"
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro Once
  ; A silent uninstall keeps the data unless /DATA asks for the opposite.
  ${un.GetParameters} $5
  ClearErrors
  ${un.GetOptions} $5 "/DATA" $4
  ${IfNot} ${Errors}
    !insertmacro SelectSection ${CHOICE}
  ${EndIf}
FunctionEnd
