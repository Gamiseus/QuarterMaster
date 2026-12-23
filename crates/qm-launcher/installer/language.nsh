; The language box at the start of setup. It lists English and every pack in languages/ (languages.nsh,
; checked against that folder by a test), whether or not setup itself is translated into it. The pick
; sets setup's own language, and NSIS_HOOK_POSTINSTALL has the launcher keep it and download its pack.
;
; installer.nsi puts QM_LANGUAGE_FUNCTIONS after the installer's languages, which it needs.
!include "${__FILEDIR__}\languages.nsh"

Var QmLanguage       ; the code picked; "" when nobody was asked (silent, passive, an update)
Var QmLanguageFirst  ; the code the box stood on
Var QmLanguageKnown  ; the pick of an earlier setup; "" the first time

; Setup's own translations, by the pack they go with. Add a line with each.
!macro QmLanguageOfSetup CODE
  ${If} ${CODE} == "zh-Hans"
    StrCpy $LANGUAGE ${LANG_SIMPCHINESE}
  ${EndIf}
!macroend

!macro QM_LANGUAGE_FUNCTIONS
Function QmPickLanguage
  ReadRegStr $QmLanguageKnown SHCTX "${MANUPRODUCTKEY}" "Language"
  StrCpy $QmLanguageFirst $QmLanguageKnown
  ${If} $QmLanguageFirst == ""
    ; Windows' own language, as "zh-CN".
    StrCpy $QmLanguageFirst "en"
    System::Call 'kernel32::GetUserDefaultUILanguage() i .r1'
    IntOp $1 $1 & 0xFFFF
    System::Call 'kernel32::LCIDToLocaleName(i r1, w .r0, i 85, i 0) i .r2'
    StrCpy $1 $0 2
    !insertmacro QmLanguageNearest $0 $1 $QmLanguageFirst
  ${EndIf}

  ; The box opens on the entry whose id is $LANGUAGE.
  StrCpy $LANGUAGE $QmLanguageFirst
  Push ""
  !insertmacro QmLanguageEntries
  Push "en"
  Push "English"
  Push "A"
  LangDLL::LangDialog "${PRODUCTNAME}" "Language / ${QM_LANGUAGE_WORDS}"
  Pop $QmLanguage
  ${If} $QmLanguage == "cancel"
    Abort
  ${EndIf}
  ; Setup's own language: English where it has no translation.
  StrCpy $LANGUAGE ${LANG_ENGLISH}
  !insertmacro QmLanguageOfSetup $QmLanguage
FunctionEnd
!macroend

; Has the launcher keep the pick and download its pack. Not when setup runs again and the box was
; left as it stood: the player may have changed the language in the launcher since.
!macro QM_LANGUAGE_INSTALL
  ${If} $QmLanguage != ""
    ${If} $QmLanguageKnown == ""
    ${OrIf} $QmLanguage != $QmLanguageFirst
      ${If} $QmLanguage != "en"
        DetailPrint "$(qmLanguageGetting)"
      ${EndIf}
      nsExec::ExecToLog '"$INSTDIR\qm-launcher.exe" --language $QmLanguage'
      Pop $0
      ${If} $0 != 0
        DetailPrint "$(qmLanguageLater)"
      ${EndIf}
    ${EndIf}
    WriteRegStr SHCTX "${MANUPRODUCTKEY}" "Language" $QmLanguage
  ${EndIf}
!macroend
