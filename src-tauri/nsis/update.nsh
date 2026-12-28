; Une version déjà installée est remplacée directement : pas de question, pas de désinstallation.
; La page d'origine lançait l'ancien désinstallateur, qui propose d'effacer les données de l'app
; (compte, roster, réglages). Une première installation garde l'assistant normal.
!define MUI_CUSTOMFUNCTION_GUIINIT PrepareUpdate
Var Updating

; Inséré par le modèle après la déclaration de ses variables.
!macro NSIS_HOOK_PREFINISHPAGE
  Function PrepareUpdate
    ReadRegStr $0 SHCTX "${UNINSTKEY}" "UninstallString"
    ${If} $0 != ""
      StrCpy $Updating 1
      StrCpy $UpdateMode 1
      StrCpy $PassiveMode 1
    ${EndIf}
  FunctionEnd
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $Updating = 1
    nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" ""
  ${EndIf}
!macroend
