; Versions up to 1.6 were built with Electron, and installed in a folder of
; their own. This takes that app away before the new one goes in, so there's
; one AionBooks and one shortcut. The library (%APPDATA%\AionBooks) stays as it
; is: the old uninstaller never touches it, and is told not to besides.
!macro NSIS_HOOK_PREINSTALL
  Push $R0
  Push $R1
  ReadRegStr $R0 HKCU "Software\3b026400-5b82-5324-bdba-e8240a997d66" "InstallLocation"
  ${If} $R0 != ""
  ${AndIf} ${FileExists} "$R0\Uninstall AionBooks.exe"
    DetailPrint "Removing the previous version..."
    ; "_?=" makes it run where it is, so this waits until it's done.
    ExecWait '"$R0\Uninstall AionBooks.exe" /S /KEEP_APP_DATA /currentuser _?=$R0' $R1
    ${If} $R1 == 0
      Delete "$R0\Uninstall AionBooks.exe"
      RMDir "$R0" ; only if it's empty
    ${EndIf}
  ${EndIf}
  Pop $R1
  Pop $R0
!macroend

; Those versions update themselves with this installer, in their own words:
; "--updated" for an update (so there's nothing to click through), and
; "--force-run" to open AionBooks again afterward.
!define MUI_CUSTOMFUNCTION_GUIINIT UpdateWithoutAsking
!macro NSIS_HOOK_PREFINISHPAGE ; (the first hook after $PassiveMode is declared)
  Function UpdateWithoutAsking
    Push $R0
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "--updated" $R0
    ${IfNot} ${Errors}
      StrCpy $PassiveMode 1
    ${EndIf}
    Pop $R0
  FunctionEnd
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Push $R0
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "--force-run" $R0
  ${IfNot} ${Errors}
    nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" ""
  ${EndIf}
  Pop $R0
!macroend
