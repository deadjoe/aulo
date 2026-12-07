; Aulo's additions to the Windows installer that Tauri builds.
;
; Music models normally live in Aulo's own data folder, which the uninstaller already
; deletes when "Delete the application data" is ticked (or /DELETEAPPDATA is given).
; On a Windows account whose name is not plain ASCII, the engine cannot open that
; folder, so Aulo keeps the models in %ProgramData%\Aulo\<account>\models instead,
; <account> being 16 hex digits (models_home in src-tauri/src/models.rs), and writes
; that path into models-home.txt in its data folder. This deletes that folder too, in
; the same case and never on an update. A note naming anything else is ignored.

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    Push $0
    Push $1
    Push $2
    Push $3
    Push $4
    Push $R0
    Push $R1
    ReadEnvStr $0 LOCALAPPDATA
    ClearErrors
    FileOpen $1 "$0\${BUNDLEID}\models-home.txt" r
    ${IfNot} ${Errors}
      FileRead $1 $2
      FileClose $1
      ReadEnvStr $0 ProgramData
      StrCpy $0 "$0\Aulo"
      ; $2 must be <ProgramData>\Aulo\<account>\models, and nothing else.
      ${GetParent} "$2" $3
      ${GetParent} "$3" $4
      StrCpy $1 $2 "" -7
      ${If} $1 == "\models"
      ${AndIf} $4 == $0
        StrLen $1 "$0\"
        StrCpy $3 $3 "" $1
        StrLen $1 $3
        ${If} $1 = 16
          ; Count the hex digits that start <account>: all 16 must be.
          StrCpy $1 0
          ${Do}
            StrCpy $4 $3 1 $1
            ${IfThen} $4 == "" ${|} ${ExitDo} ${|}
            StrCpy $R0 0
            ${Do}
              StrCpy $R1 "0123456789abcdef" 1 $R0
              ${IfThen} $R1 == "" ${|} ${ExitDo} ${|}
              ${IfThen} $R1 == $4 ${|} ${ExitDo} ${|}
              IntOp $R0 $R0 + 1
            ${Loop}
            ${IfThen} $R1 == "" ${|} ${ExitDo} ${|}
            IntOp $1 $1 + 1
          ${Loop}
          ${If} $1 = 16
            RMDir /r "$2"
            ; The account folder and Aulo's ProgramData folder go once empty.
            ${GetParent} "$2" $3
            RMDir "$3"
            RMDir "$0"
          ${EndIf}
        ${EndIf}
      ${EndIf}
    ${EndIf}
    Pop $R1
    Pop $R0
    Pop $4
    Pop $3
    Pop $2
    Pop $1
    Pop $0
  ${EndIf}
!macroend
