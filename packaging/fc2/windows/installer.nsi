; The per user Windows installer of FundaCAD 2 experimental, built by fc2-package:
;   makensis -NOCD -DSRC=<folder with the three programs and fundacad-thumbs.dll> -DOUT=<setup.exe> -DVERSION=<version> installer.nsi
; It registers .funda, .fundacad, .fundab and .fplugin as FundaCAD 1's NSIS installer registers its documents, under ProgIDs of
; its own so it installs beside FundaCAD 1. An update, which runs silent, leaves .funda and .fundab with a working owner.
; test_installer.py runs these macros over a made up registry and knows only the commands they use now.

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!define NAME "FundaCAD 2 Experimental"
!define EXE "fundacad-app.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\dev.fundacad.Experimental"
!define DIR_KEY "Software\dev.fundacad.Experimental"
; CLASS in lib.rs of crates/fundacad-thumbs, which shows the picture inside a document as its icon in Explorer.
!define THUMBS_CLASS "{869FB4AD-0BA3-4E43-A261-F22E72AAE1BC}"
!define THUMBS_KEY "ShellEx\{e357fccd-a995-4576-b01f-234630154e96}"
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

; $R1 is 1 when the class $R0 names has a key, for this user or the whole PC. An empty name would open the root itself.
!macro CLASS_EXISTS
  StrCpy $R1 0
  ${If} $R0 != ""
    System::Call 'advapi32::RegOpenKeyExW(p 0x80000000, w R0, i 0, i 0x20019, *p .R8) i .R9'
    ${If} $R9 == 0
      StrCpy $R1 1
      System::Call 'advapi32::RegCloseKey(p R8)'
    ${EndIf}
  ${EndIf}
!macroend

!macro TAKE EXT CLASS
  ReadRegStr $R0 HKCU "Software\Classes\.${EXT}" ""
  !insertmacro CLASS_EXISTS
  ${If} $R0 == "${CLASS}"
  ${OrIf} $R1 == 0
    ; Written even when empty: the app's file_types.rs reads its presence as "this copy owned the extension once".
    ReadRegStr $R0 HKCU "Software\Classes\.${EXT}" "${CLASS}_backup"
  ${EndIf}
  WriteRegStr HKCU "Software\Classes\.${EXT}" "${CLASS}_backup" "$R0"
  WriteRegStr HKCU "Software\Classes\.${EXT}" "" "${CLASS}"
!macroend

!macro ASSOCIATE EXT CLASS DESCRIPTION
  !insertmacro CLASS_KEYS "${CLASS}" "${DESCRIPTION}"
  !insertmacro TAKE "${EXT}" "${CLASS}"
!macroend

!macro ASSOCIATE_SHARED EXT CLASS DESCRIPTION
  !insertmacro CLASS_KEYS "${CLASS}" "${DESCRIPTION}"
  StrCpy $R1 0
  ${If} ${Silent}
    ReadRegStr $R0 HKCR ".${EXT}" ""
    !insertmacro CLASS_EXISTS
  ${EndIf}
  ${If} $R1 == 0
    !insertmacro TAKE "${EXT}" "${CLASS}"
  ${EndIf}
!macroend

!macro CLASS_KEYS CLASS DESCRIPTION
  WriteRegStr HKCU "Software\Classes\${CLASS}" "" "${DESCRIPTION}"
  WriteRegStr HKCU "Software\Classes\${CLASS}\DefaultIcon" "" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "Software\Classes\${CLASS}\shell" "" "open"
  WriteRegStr HKCU "Software\Classes\${CLASS}\shell\open" "" "Open with ${NAME}"
  WriteRegStr HKCU "Software\Classes\${CLASS}\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
!macroend

!macro UNASSOCIATE EXT CLASS
  ; Its own class goes first, so a saved owner that names it counts as gone like any other missing class.
  DeleteRegKey HKCU "Software\Classes\${CLASS}"
  ReadRegStr $R2 HKCU "Software\Classes\.${EXT}" ""
  ${If} $R2 == "${CLASS}"
    ReadRegStr $R0 HKCU "Software\Classes\.${EXT}" "${CLASS}_backup"
    !insertmacro CLASS_EXISTS
    ${If} $R1 == 1
      WriteRegStr HKCU "Software\Classes\.${EXT}" "" "$R0"
    ${Else}
      DeleteRegValue HKCU "Software\Classes\.${EXT}" ""
    ${EndIf}
  ${EndIf}
  DeleteRegValue HKCU "Software\Classes\.${EXT}" "${CLASS}_backup"
  DeleteRegKey /ifempty HKCU "Software\Classes\.${EXT}"
!macroend

; A DLL in use can be renamed but not written over. When the one renamed before is in use too, the present one stays.
!macro REPLACE_IN_USE FILE
  Delete "$INSTDIR\${FILE}.old"
  Rename "$INSTDIR\${FILE}" "$INSTDIR\${FILE}.old"
  SetOverwrite try
  File "${SRC}\${FILE}"
  SetOverwrite on
  Delete "$INSTDIR\${FILE}.old"
!macroend

; The setup is a 32 bit program, and Windows keeps the CLSID keys of those apart from the ones Explorer reads.
!macro THUMBNAIL_CLASS FILE
  SetRegView 64
  WriteRegStr HKCU "Software\Classes\CLSID\${THUMBS_CLASS}" "" "${NAME} thumbnails"
  WriteRegStr HKCU "Software\Classes\CLSID\${THUMBS_CLASS}\InprocServer32" "" "$INSTDIR\${FILE}"
  WriteRegStr HKCU "Software\Classes\CLSID\${THUMBS_CLASS}\InprocServer32" "ThreadingModel" "Apartment"
  SetRegView lastused
!macroend

!macro UNTHUMBNAIL_CLASS
  SetRegView 64
  DeleteRegKey HKCU "Software\Classes\CLSID\${THUMBS_CLASS}"
  SetRegView lastused
!macroend

!macro THUMBNAIL EXT
  ReadRegStr $R0 HKCR ".${EXT}\${THUMBS_KEY}" ""
  ${If} $R0 == ""
  ${OrIf} $R0 == "${THUMBS_CLASS}"
    WriteRegStr HKCU "Software\Classes\.${EXT}\${THUMBS_KEY}" "" "${THUMBS_CLASS}"
  ${EndIf}
!macroend

; Before UNASSOCIATE, which removes the extension's key only once it is empty.
!macro UNTHUMBNAIL EXT
  ReadRegStr $R0 HKCU "Software\Classes\.${EXT}\${THUMBS_KEY}" ""
  ${If} $R0 == "${THUMBS_CLASS}"
    DeleteRegValue HKCU "Software\Classes\.${EXT}\${THUMBS_KEY}" ""
  ${EndIf}
  DeleteRegKey /ifempty HKCU "Software\Classes\.${EXT}\${THUMBS_KEY}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.${EXT}\ShellEx"
!macroend

Section
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${SRC}\fundacad-app.exe"
  File "${SRC}\fundacad-engine.exe"
  File "${SRC}\fundacad-mcp.exe"
  !insertmacro REPLACE_IN_USE "fundacad-thumbs.dll"
  File "${SRC}\LICENSE"
  File "${SRC}\README.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"

  !insertmacro ASSOCIATE_SHARED "funda" "FundaCAD2Experimental.funda" "FundaCAD document"
  !insertmacro ASSOCIATE "fundacad" "FundaCAD2Experimental.fundacad" "FundaCAD document"
  !insertmacro ASSOCIATE_SHARED "fundab" "FundaCAD2Experimental.fundab" "FundaCAD binary document"
  !insertmacro ASSOCIATE "fplugin" "FundaCAD2Experimental.fplugin" "FundaCAD plugin"
  !insertmacro THUMBNAIL_CLASS "fundacad-thumbs.dll"
  !insertmacro THUMBNAIL "funda"
  !insertmacro THUMBNAIL "fundacad"
  !insertmacro THUMBNAIL "fundab"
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
  !insertmacro UNTHUMBNAIL "funda"
  !insertmacro UNTHUMBNAIL "fundacad"
  !insertmacro UNTHUMBNAIL "fundab"
  !insertmacro UNTHUMBNAIL_CLASS
  !insertmacro UNASSOCIATE "funda" "FundaCAD2Experimental.funda"
  !insertmacro UNASSOCIATE "fundacad" "FundaCAD2Experimental.fundacad"
  !insertmacro UNASSOCIATE "fundab" "FundaCAD2Experimental.fundab"
  !insertmacro UNASSOCIATE "fplugin" "FundaCAD2Experimental.fplugin"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  Delete "$INSTDIR\fundacad-app.exe"
  Delete "$INSTDIR\fundacad-engine.exe"
  Delete "$INSTDIR\fundacad-mcp.exe"
  ; Left behind without a word while Explorer still uses it.
  Delete "$INSTDIR\fundacad-thumbs.dll"
  Delete "$INSTDIR\fundacad-thumbs.dll.old"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${DIR_KEY}"
SectionEnd
