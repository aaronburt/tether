Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include WinVer.nsh
!include x64.nsh
!include Win\COM.nsh

!define NAME "Tether"
!if "${EDITION}" == "replacing"
  !define REPLACING
  !define ENTRY "Tether"
  !define SHORTCUT "$SMPROGRAMS\Tether.lnk"
  !define ID "dev.tether.desktop"
  !define PROGRAM "tether-desktop.exe"
  !define FOLDER "$LOCALAPPDATA\Tether"
  !define WELCOME "This installs ${NAME} ${VERSION} for your Windows account and keeps your pairing and settings. If ${NAME} is open, it closes first."
!else
  !define ENTRY "Tether Native"
  !define SHORTCUTS "$SMPROGRAMS\Tether"
  !define SHORTCUT "${SHORTCUTS}\Tether.lnk"
  !define FORMER_SHORTCUT "$SMPROGRAMS\Tether Native.lnk"
  !define ID "dev.tether.native"
  !define PROGRAM "tether-native.exe"
  !define FOLDER "$LOCALAPPDATA\Programs\Tether Native"
  !define WELCOME "This installs ${NAME} ${VERSION} for your Windows account.$\r$\n$\r$\nIt is the native version. It runs beside the Tether you may already have and does not change it."
!endif
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ENTRY}"
!define SEND_TO "$SENDTO\${NAME}.lnk"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define MESSAGE_WINDOWS -3
!define QUIT 0x8003
!define PROCESS_ACCESS 0x00100001

Name "${NAME}"
OutFile "${OUT}"
RequestExecutionLevel user
!if "${PACKING}" == "quick"
  SetCompressor zlib
!else
  SetCompressor /SOLID lzma
!endif
ManifestDPIAware true
VIProductVersion "${VERSION}.0.0"
VIAddVersionKey ProductName "${NAME}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey FileDescription "${NAME} installer"
VIAddVersionKey LegalCopyright ""

Var Passive
Var Restart

!define MUI_ICON "app/icons/icon.ico"
!define MUI_UNICON "app/icons/icon.ico"
!define MUI_WELCOMEPAGE_TEXT "${WELCOME}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${PROGRAM}"
!define MUI_FINISHPAGE_RUN_TEXT "Open ${NAME}"
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipWhenPassive
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipWhenPassive
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English

!macro CLOSE_RUNNING
  System::Call 'user32::FindWindowExW(p ${MESSAGE_WINDOWS}, p 0, w "TetherNativeEvents", w "${ID}") p .r0'
  ${If} $0 P<> 0
    System::Call 'user32::GetWindowThreadProcessId(p r0, *i .r1)'
    System::Call 'kernel32::OpenProcess(i ${PROCESS_ACCESS}, i 0, i r1) p .r2'
    System::Call 'user32::PostMessageW(p r0, i ${QUIT}, p 0, p 0)'
    System::Call 'kernel32::WaitForSingleObject(p r2, i 5000) i .r3'
    ${If} $3 <> 0
      System::Call 'kernel32::TerminateProcess(p r2, i 1)'
      System::Call 'kernel32::WaitForSingleObject(p r2, i 5000)'
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r2)'
  ${EndIf}
!macroend

!macro REMOVE_SEND_TO
  StrCpy $2 ""
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}", .r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("${SEND_TO}", 0)'
      ${IShellLink::GetPath} $0 '(.r2, ${NSIS_MAX_STRLEN}, p 0, 0)'
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
  ${If} $2 == "$INSTDIR\${PROGRAM}"
    Delete "${SEND_TO}"
  ${EndIf}
!macroend

!macro CHOOSE_FOLDER
  SetRegView 64
  StrCpy $INSTDIR "${FOLDER}"
!macroend

Function SkipWhenPassive
  ${If} $Passive == yes
    Abort
  ${EndIf}
FunctionEnd

!macro READ_OPTION NAME VARIABLE
  ClearErrors
  ${GetOptions} $R0 "${NAME}" $R1
  ${IfNot} ${Errors}
    StrCpy ${VARIABLE} yes
  ${EndIf}
!macroend

Function .onInit
  ${GetParameters} $R0
  !insertmacro READ_OPTION "/P" $Passive
  !insertmacro READ_OPTION "/R" $Restart
  ${If} $Passive == yes
    SetAutoClose true
  ${EndIf}
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
  ${OrIfNot} ${AtLeastBuild} 17763
    MessageBox MB_ICONSTOP "${NAME} needs 64-bit Windows 10 version 1809 or later." /SD IDOK
    SetErrorLevel 1
    Quit
  ${EndIf}
  !insertmacro CHOOSE_FOLDER
FunctionEnd

Function .onInstSuccess
  ${If} $Restart == yes
    Exec '"$INSTDIR\${PROGRAM}"'
  ${EndIf}
FunctionEnd

Function un.onInit
  !insertmacro CHOOSE_FOLDER
FunctionEnd

!ifdef REPLACING
!macro CLOSE_REPLACED
  nsExec::Exec 'taskkill /F /IM "${PROGRAM}"'
  Pop $0
  Sleep 500
!macroend

!macro REMOVE_REPLACED
  ReadRegStr $0 HKCU "${UNINSTALL}" InstallLocation
  ${If} $0 != ""
    StrCpy $1 $0 1
    ${If} $1 == '"'
      StrCpy $0 $0 -1 1
    ${EndIf}
    ${If} $0 != $INSTDIR
    ${AndIf} ${FileExists} "$0\uninstall.exe"
      ExecWait '"$0\uninstall.exe" /S /UPDATE _?=$0'
      Delete "$0\uninstall.exe"
      RMDir "$0"
    ${EndIf}
  ${EndIf}
  DeleteRegKey HKCU "${UNINSTALL}"
  ${If} ${FileExists} "$DESKTOP\${NAME}.lnk"
    CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${PROGRAM}"
  ${EndIf}
!macroend
!endif

Function WaitUntilClosed
  StrCpy $1 0
  ${DoWhile} ${FileExists} "$INSTDIR\${PROGRAM}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${PROGRAM}" a
    ${IfNot} ${Errors}
      FileClose $0
      ${ExitDo}
    ${EndIf}
    ${If} $1 == 40
      nsExec::Exec 'taskkill /F /IM "${PROGRAM}"'
      Pop $0
    ${ElseIf} $1 > 60
      ${ExitDo}
    ${EndIf}
    IntOp $1 $1 + 1
    Sleep 250
  ${Loop}
FunctionEnd

Function NextInFolder
  FindFirst $0 $1 "$3\*"
  ${Do}
    ${If} $1 != "."
    ${AndIf} $1 != ".."
      ${ExitDo}
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0
FunctionEnd

Function MoveContents
  StrCpy $5 yes
  StrCpy $2 0
  CreateDirectory "$4"
  Call NextInFolder
  ${DoWhile} $1 != ""
    ClearErrors
    Rename "$3\$1" "$4\$1"
    ${If} ${Errors}
      IntOp $2 $2 + 1
      ${If} $2 > 20
        StrCpy $5 no
        ${ExitDo}
      ${EndIf}
      Sleep 250
    ${EndIf}
    Call NextInFolder
  ${Loop}
FunctionEnd

Function PutBack
  StrCpy $3 "$INSTDIR.old"
  StrCpy $4 "$INSTDIR"
  Call MoveContents
  RMDir "$INSTDIR.old"
  ${If} $Restart == yes
    Exec '"$INSTDIR\${PROGRAM}"'
  ${EndIf}
FunctionEnd

Section
  SetOutPath "$TEMP"
  !insertmacro CLOSE_RUNNING
  !ifdef REPLACING
    !insertmacro CLOSE_REPLACED
  !endif
  Call WaitUntilClosed
  RMDir /r "$INSTDIR.old"
  ${If} ${FileExists} "$INSTDIR\*"
    StrCpy $3 "$INSTDIR"
    StrCpy $4 "$INSTDIR.old"
    Call MoveContents
    ${If} $5 == no
      Call PutBack
      MessageBox MB_ICONSTOP "Windows is still using a file of the version you have, so nothing was changed. Restart the PC and run this again.$\r$\n$\r$\n$INSTDIR" /SD IDOK
      SetErrorLevel 1
      Quit
    ${EndIf}
  ${EndIf}
  ClearErrors
  SetOutPath "$INSTDIR"
  SetOverwrite try
  File /r "${FILES}\*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  ${If} ${Errors}
    SetOutPath "$TEMP"
    RMDir /r "$INSTDIR"
    Call PutBack
    MessageBox MB_ICONSTOP "${NAME} could not be copied to $INSTDIR. The version you had is still there." /SD IDOK
    SetErrorLevel 1
    Quit
  ${EndIf}
  SetOutPath "$PROFILE"
  RMDir /r "$INSTDIR.old"
  !ifdef REPLACING
    !insertmacro REMOVE_REPLACED
  !endif
  !ifdef REPLACING
    CreateShortcut "${SHORTCUT}" "$INSTDIR\${PROGRAM}"
  !else
    Delete "${FORMER_SHORTCUT}"
    CreateDirectory "${SHORTCUTS}"
    CreateShortcut "${SHORTCUT}" "$INSTDIR\${PROGRAM}" "" "" "" "" "" "The native version of Tether"
  !endif
  CreateShortcut "${SEND_TO}" "$INSTDIR\${PROGRAM}" "--send"

  ReadRegStr $0 HKCU "${RUN}" "${ENTRY}"
  ${If} $0 != ""
    WriteRegStr HKCU "${RUN}" "${ENTRY}" '"$INSTDIR\${PROGRAM}" --minimized'
  ${EndIf}

  WriteRegStr HKCU "${UNINSTALL}" DisplayName "${NAME}"
  WriteRegStr HKCU "${UNINSTALL}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" DisplayIcon "$INSTDIR\${PROGRAM}"
  WriteRegStr HKCU "${UNINSTALL}" Publisher "Tether"
  WriteRegStr HKCU "${UNINSTALL}" URLInfoAbout "https://github.com/aaronburt/tether"
  WriteRegStr HKCU "${UNINSTALL}" InstallLocation "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" UninstallString '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" QuietUninstallString '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" NoModify 1
  WriteRegDWORD HKCU "${UNINSTALL}" NoRepair 1
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${UNINSTALL}" EstimatedSize $0
SectionEnd

Section Uninstall
  !insertmacro CLOSE_RUNNING
  !insertmacro REMOVE_SEND_TO
  RMDir /r "$INSTDIR"
  Delete "${SHORTCUT}"
  !ifdef REPLACING
    Delete "$DESKTOP\${NAME}.lnk"
  !else
    RMDir "${SHORTCUTS}"
  !endif
  DeleteRegValue HKCU "${RUN}" "${ENTRY}"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\${ID}"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
