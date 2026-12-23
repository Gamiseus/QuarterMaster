; The language packs, for the box at the start of setup. Made from languages/ by
; tests/suite/installer.rs; do not edit.
!define QM_LANGUAGE_WORDS "语言"

!macro QmLanguageEntries
  Push "zh-Hans"
  Push "简体中文"
!macroend

; The pack for Windows' language: LOCALE is "zh-CN", BASE is "zh".
!macro QmLanguageNearest LOCALE BASE OUT
  ${If} ${BASE} == "zh"
    StrCpy ${OUT} "zh-Hans"
  ${EndIf}
  ${If} ${LOCALE} == "zh-Hans"
    StrCpy ${OUT} "zh-Hans"
  ${EndIf}
!macroend
