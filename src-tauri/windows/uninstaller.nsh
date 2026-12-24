; The uninstaller's page, and what it does (CLN-5; wireframes, section 11).
; It only asks and shows: the installed app counts and removes, with Clean
; up's own code (src/uninstalling.rs), and answers in a report, an INI file in
; the uninstaller's temporary folder, which NSIS deletes when it closes.
;
; installer.nsi includes this where the uninstaller's pages are listed.

Var SeuraEditFilesBox
Var SeuraCacheBox
Var SeuraOwnFilesBox
Var SeuraPreview
; What's ticked, 1 or 0. Empty when the page isn't shown: with no windows,
; only the program and what's always removed go.
Var SeuraEditFiles
Var SeuraCache
Var SeuraOwnFiles
; The cache's own tick, kept while the settings' box ticks and locks it.
Var SeuraCacheChosen
Var SeuraCacheSize
; "counting", "counted", or "failed"
Var SeuraCount
; Turns of the timer while counting.
Var SeuraWaited
Var SeuraReport
Var SeuraProblem
Var SeuraLeft

!define SEURA_EXE "$INSTDIR\${MAINBINARYNAME}.exe"
; The app gives up counting after 10 seconds, and says so by leaving the
; numbers out. This is for when it doesn't answer at all: 48 turns of 250 ms.
!define SEURA_TURN 250
!define SEURA_TURNS 48

Function un.SeuraPage
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    Abort
  ${EndIf}

  !insertmacro MUI_HEADER_TEXT "$(seuraTitle)" "$(seuraSubtitle)"
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${IfThen} $(^RTL) = 1 ${|} nsDialogs::SetRTL $(^RTL) ${|}

  ${NSD_CreateLabel} 0 0 100% 16u "$(seuraIntro)"
  Pop $0
  ${NSD_CreateCheckbox} 6u 18u -6u 10u "$(seuraEditFiles)"
  Pop $SeuraEditFilesBox
  ${NSD_OnClick} $SeuraEditFilesBox un.SeuraChoose
  ${NSD_CreateCheckbox} 6u 31u -6u 10u "$(seuraCache)"
  Pop $SeuraCacheBox
  ${NSD_OnClick} $SeuraCacheBox un.SeuraChooseCache
  ${NSD_CreateCheckbox} 6u 44u -6u 10u "$(seuraOwnFiles)"
  Pop $SeuraOwnFilesBox
  ${NSD_OnClick} $SeuraOwnFilesBox un.SeuraChoose
  ; The rest of the page, which fits the longest text, so nothing moves
  ; (INT-7).
  ${NSD_CreateLabel} 0 60u 100% 80u ""
  Pop $SeuraPreview

  StrCpy $SeuraCacheChosen 1
  StrCpy $SeuraCount "counting"
  StrCpy $SeuraWaited 0
  Call un.SeuraShow

  InitPluginsDir
  StrCpy $SeuraReport "$PLUGINSDIR\count.ini"
  GetDlgItem $0 $HWNDPARENT 1
  EnableWindow $0 0
  ClearErrors
  Exec '"${SEURA_EXE}" --uninstalling "$SeuraReport" count'
  ${If} ${Errors}
    StrCpy $SeuraWaited ${SEURA_TURNS}
  ${EndIf}
  ${NSD_CreateTimer} un.SeuraWait ${SEURA_TURN}
  nsDialogs::Show
FunctionEnd

; Whether the count is there yet.
Function un.SeuraWait
  IntOp $SeuraWaited $SeuraWaited + 1
  ReadINIStr $0 $SeuraReport "seura" "finished"
  ${If} $0 != "yes"
  ${AndIf} $SeuraWaited < ${SEURA_TURNS}
    Return
  ${EndIf}
  ${NSD_KillTimer} un.SeuraWait

  ReadINIStr $SeuraCacheSize $SeuraReport "seura" "cache-size"
  ${If} $SeuraCacheSize != ""
    ${NSD_SetText} $SeuraCacheBox "$(seuraCacheSize)"
  ${EndIf}
  ReadINIStr $0 $SeuraReport "seura" "edit-files"
  ${If} $0 == ""
    StrCpy $SeuraCount "failed"
  ${Else}
    StrCpy $SeuraCount "counted"
  ${EndIf}
  Call un.SeuraShow
  GetDlgItem $0 $HWNDPARENT 1
  EnableWindow $0 1
FunctionEnd

Function un.SeuraChooseCache
  Pop $0
  ${NSD_GetState} $SeuraCacheBox $SeuraCacheChosen
FunctionEnd

Function un.SeuraChoose
  Pop $0
  Call un.SeuraShow
FunctionEnd

; Adds a text to the preview in $1, on a line of its own.
!macro SeuraLine text
  StrCpy $0 "${text}"
  ${If} $0 != ""
    ${If} $1 != ""
      StrCpy $1 "$1$\r$\n"
    ${EndIf}
    StrCpy $1 "$1$0"
  ${EndIf}
!macroend

; Shows what the choices would do.
Function un.SeuraShow
  ; The settings' box includes the cache, and locks it, as in Clean up.
  ${NSD_GetState} $SeuraOwnFilesBox $SeuraOwnFiles
  ${If} $SeuraOwnFiles = 1
    ${NSD_SetState} $SeuraCacheBox 1
    EnableWindow $SeuraCacheBox 0
  ${Else}
    ${NSD_SetState} $SeuraCacheBox $SeuraCacheChosen
    EnableWindow $SeuraCacheBox 1
  ${EndIf}

  StrCpy $1 ""
  ${NSD_GetState} $SeuraEditFilesBox $SeuraEditFiles
  ${If} $SeuraCount == "counting"
    !insertmacro SeuraLine "$(seuraCounting)"
  ${ElseIf} $SeuraEditFiles <> 1
    !insertmacro SeuraLine "$(seuraEditFilesStay)"
  ${ElseIf} $SeuraCount == "failed"
    !insertmacro SeuraLine "$(seuraNotCounted)"
    !insertmacro SeuraLine "$(seuraExportFirst)"
  ${Else}
    ReadINIStr $2 $SeuraReport "seura" "going"
    !insertmacro SeuraLine "$2"
    ReadINIStr $2 $SeuraReport "seura" "orphans"
    !insertmacro SeuraLine "$2"
    ReadINIStr $2 $SeuraReport "seura" "not-connected"
    !insertmacro SeuraLine "$2"
    ReadINIStr $2 $SeuraReport "seura" "edit-files"
    ${If} $2 <> 0
      !insertmacro SeuraLine "$(seuraExportFirst)"
    ${EndIf}
  ${EndIf}
  ${If} $SeuraOwnFiles = 1
    !insertmacro SeuraLine "$(seuraOwnFilesGo)"
  ${EndIf}
  ${NSD_SetText} $SeuraPreview "$1"
FunctionEnd

Function un.SeuraPageLeave
  ${NSD_GetState} $SeuraEditFilesBox $SeuraEditFiles
  ${NSD_GetState} $SeuraCacheBox $SeuraCache
  ${NSD_GetState} $SeuraOwnFilesBox $SeuraOwnFiles
FunctionEnd

; Runs the app to remove what's chosen ($3), and reads $SeuraProblem: why it
; couldn't all go, or nothing. $4 names the report.
Function un.SeuraRun
  StrCpy $SeuraProblem ""
  StrCpy $SeuraReport "$PLUGINSDIR\$4"
  ; Without the command line above the progress bar.
  SetDetailsPrint none
  ExecWait '"${SEURA_EXE}" --uninstalling "$SeuraReport" remove$3' $0
  SetDetailsPrint lastused
  ReadINIStr $0 $SeuraReport "seura" "finished"
  ${If} $0 == "yes"
    ReadINIStr $SeuraProblem $SeuraReport "seura" "problem"
  ${Else}
    StrCpy $SeuraProblem "$(seuraNoAnswer)"
  ${EndIf}
FunctionEnd

; Adds a reason edit files were left, if the report gives it.
!macro SeuraReason name
  ReadINIStr $0 $SeuraReport "seura" "${name}"
  ${If} $0 != ""
    StrCpy $SeuraLeft "$SeuraLeft$\r$\n$0"
  ${EndIf}
!macroend

; Before the program is removed, and once it's closed. During an update,
; only the program's files are replaced.
Function un.SeuraRemove
  ${If} $UpdateMode = 1
    Return
  ${EndIf}
  InitPluginsDir
  StrCpy $3 ""
  ${If} $SeuraEditFiles = 1
    StrCpy $3 "$3 edit-files"
  ${EndIf}
  ${If} $SeuraCache = 1
    StrCpy $3 "$3 cache"
  ${EndIf}
  ${If} $SeuraOwnFiles = 1
    StrCpy $3 "$3 own-files"
  ${EndIf}
  ${If} $3 != ""
    DetailPrint "$(seuraRemoving)"
  ${EndIf}
  StrCpy $4 "removed.ini"
  Call un.SeuraRun

  ; With nothing chosen, there's nothing to ask about: what's always removed
  ; isn't the user's.
  ${If} $SeuraProblem != ""
  ${AndIf} $3 != ""
    MessageBox MB_YESNO|MB_DEFBUTTON2|MB_ICONEXCLAMATION "$(seuraFailed)" /SD IDYES IDYES anyway
      SetErrorLevel 1
      Quit
    anyway:
    ; What can go does, now that Seura won't be there to try again.
    StrCpy $3 "$3 anyway"
    StrCpy $4 "anyway.ini"
    Call un.SeuraRun
  ${EndIf}

  StrCpy $SeuraLeft ""
  !insertmacro SeuraReason "read-only"
  !insertmacro SeuraReason "no-trash"
  !insertmacro SeuraReason "not-connected"
  !insertmacro SeuraReason "failed"
FunctionEnd

Function un.SeuraSayWhatWasLeft
  ${If} $SeuraLeft != ""
    MessageBox MB_OK|MB_ICONINFORMATION "$(seuraLeft)" /SD IDOK
  ${EndIf}
FunctionEnd
