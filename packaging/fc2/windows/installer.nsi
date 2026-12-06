; The per user Windows installer of FundaCAD 2 experimental, built by fc2-package:
;   makensis -NOCD -DSRC=<folder with the three programs> -DOUT=<setup.exe> -DVERSION=<version> installer.nsi
; It registers .funda, .fundacad, .fundab and .fplugin as FundaCAD 1's NSIS installer registers its documents, under ProgIDs of
; its own so it installs beside FundaCAD 1, and the uninstaller gives an extension back to the ProgID it replaced.

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!define NAME "FundaCAD 2 Experimental"
!define EXE "fundacad-app.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\dev.fundacad.Experimental"
!define DIR_KEY "Software\dev.fundacad.Experimental"
!ifndef VERSION
  !define VERSION "2"
!endif

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\${NAME}"
InstallDirRegKey HKCU "${DIR_KEY}" "InstallDir"

!include MUI2.nsh
!include LogicLib.nsh

!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!macro ASSOCIATE EXT CLASS DESCRIPTION
  ReadRegStr $R0 HKCU "Software\Classes\.${EXT}" ""
  ${If} $R0 != "${CLASS}"
    WriteRegStr HKCU "Software\Classes\.${EXT}" "${CLASS}_backup" "$R0"
  ${EndIf}
  WriteRegStr HKCU "Software\Classes\.${EXT}" "" "${CLASS}"
  WriteRegStr HKCU "Software\Classes\${CLASS}" "" "${DESCRIPTION}"
  WriteRegStr HKCU "Software\Classes\${CLASS}\DefaultIcon" "" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "Software\Classes\${CLASS}\shell" "" "open"
  WriteRegStr HKCU "Software\Classes\${CLASS}\shell\open" "" "Open with ${NAME}"
  WriteRegStr HKCU "Software\Classes\${CLASS}\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
!macroend

!macro UNASSOCIATE EXT CLASS
  ReadRegStr $R0 HKCU "Software\Classes\.${EXT}" ""
  ReadRegStr $R1 HKCU "Software\Classes\.${EXT}" "${CLASS}_backup"
  ${If} $R0 == "${CLASS}"
    ${If} $R1 == ""
      DeleteRegValue HKCU "Software\Classes\.${EXT}" ""
    ${Else}
      WriteRegStr HKCU "Software\Classes\.${EXT}" "" "$R1"
    ${EndIf}
  ${EndIf}
  DeleteRegValue HKCU "Software\Classes\.${EXT}" "${CLASS}_backup"
  DeleteRegKey /ifempty HKCU "Software\Classes\.${EXT}"
  DeleteRegKey HKCU "Software\Classes\${CLASS}"
!macroend

Section
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${SRC}\fundacad-app.exe"
  File "${SRC}\fundacad-engine.exe"
  File "${SRC}\fundacad-mcp.exe"
  File "${SRC}\LICENSE"
  File "${SRC}\README.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"

  !insertmacro ASSOCIATE "funda" "FundaCAD2Experimental.funda" "FundaCAD document"
  !insertmacro ASSOCIATE "fundacad" "FundaCAD2Experimental.fundacad" "FundaCAD document"
  !insertmacro ASSOCIATE "fundab" "FundaCAD2Experimental.fundab" "FundaCAD binary document"
  !insertmacro ASSOCIATE "fplugin" "FundaCAD2Experimental.fplugin" "FundaCAD plugin"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

  WriteRegStr HKCU "${DIR_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$SMPROGRAMS\${NAME}.lnk"
  !insertmacro UNASSOCIATE "funda" "FundaCAD2Experimental.funda"
  !insertmacro UNASSOCIATE "fundacad" "FundaCAD2Experimental.fundacad"
  !insertmacro UNASSOCIATE "fundab" "FundaCAD2Experimental.fundab"
  !insertmacro UNASSOCIATE "fplugin" "FundaCAD2Experimental.fplugin"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  Delete "$INSTDIR\fundacad-app.exe"
  Delete "$INSTDIR\fundacad-engine.exe"
  Delete "$INSTDIR\fundacad-mcp.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${DIR_KEY}"
SectionEnd
