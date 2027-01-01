!include "${TAURIDIR}\..\common\installer\shortcuts.nsh"

; MMViewer is offered for video and audio files: in "Open with", and in Windows' own list of default apps.
; It never makes itself the default. That stays the user's choice, made in Windows.
!define MMV_APP "Software\Classes\Applications\${MAINBINARYNAME}.exe"
!define MMV_ABOUT "Software\${PRODUCTNAME}\Capabilities"
!define MMV_OPEN '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'

; What Windows calls a file that opens with MMViewer.
!macro MMV_CLASS CLASS NAME
  WriteRegStr HKCU "Software\Classes\${CLASS}" "" "${NAME}"
  WriteRegStr HKCU "Software\Classes\${CLASS}\DefaultIcon" "" "$INSTDIR\${MAINBINARYNAME}.exe,0"
  WriteRegStr HKCU "Software\Classes\${CLASS}\shell\open\command" "" '${MMV_OPEN}'
!macroend

!macro MMV_OFFER EXT CLASS
  WriteRegStr HKCU "Software\Classes\.${EXT}\OpenWithProgids" "${CLASS}" ""
  WriteRegStr HKCU "${MMV_APP}\SupportedTypes" ".${EXT}" ""
  WriteRegStr HKCU "${MMV_ABOUT}\FileAssociations" ".${EXT}" "${CLASS}"
!macroend

!macro MMV_TAKE_BACK EXT CLASS
  DeleteRegValue HKCU "Software\Classes\.${EXT}\OpenWithProgids" "${CLASS}"
!macroend

; The same files as VIDEO, AUDIO and LISTS in src\playlist.rs: keep them in step.
!macro MMV_EVERY_TYPE DO
  !insertmacro ${DO} "mp4" "MMViewer.Video"
  !insertmacro ${DO} "mkv" "MMViewer.Video"
  !insertmacro ${DO} "webm" "MMViewer.Video"
  !insertmacro ${DO} "avi" "MMViewer.Video"
  !insertmacro ${DO} "mov" "MMViewer.Video"
  !insertmacro ${DO} "wmv" "MMViewer.Video"
  !insertmacro ${DO} "flv" "MMViewer.Video"
  !insertmacro ${DO} "m4v" "MMViewer.Video"
  !insertmacro ${DO} "mpg" "MMViewer.Video"
  !insertmacro ${DO} "mpeg" "MMViewer.Video"
  !insertmacro ${DO} "ts" "MMViewer.Video"
  !insertmacro ${DO} "m2ts" "MMViewer.Video"
  !insertmacro ${DO} "mts" "MMViewer.Video"
  !insertmacro ${DO} "3gp" "MMViewer.Video"
  !insertmacro ${DO} "ogv" "MMViewer.Video"
  !insertmacro ${DO} "vob" "MMViewer.Video"
  !insertmacro ${DO} "divx" "MMViewer.Video"
  !insertmacro ${DO} "asf" "MMViewer.Video"
  !insertmacro ${DO} "rm" "MMViewer.Video"
  !insertmacro ${DO} "rmvb" "MMViewer.Video"
  !insertmacro ${DO} "f4v" "MMViewer.Video"
  !insertmacro ${DO} "mp3" "MMViewer.Audio"
  !insertmacro ${DO} "m4a" "MMViewer.Audio"
  !insertmacro ${DO} "aac" "MMViewer.Audio"
  !insertmacro ${DO} "flac" "MMViewer.Audio"
  !insertmacro ${DO} "wav" "MMViewer.Audio"
  !insertmacro ${DO} "ogg" "MMViewer.Audio"
  !insertmacro ${DO} "opus" "MMViewer.Audio"
  !insertmacro ${DO} "wma" "MMViewer.Audio"
  !insertmacro ${DO} "mka" "MMViewer.Audio"
  !insertmacro ${DO} "aiff" "MMViewer.Audio"
  !insertmacro ${DO} "ape" "MMViewer.Audio"
  !insertmacro ${DO} "ac3" "MMViewer.Audio"
  !insertmacro ${DO} "dts" "MMViewer.Audio"
  !insertmacro ${DO} "amr" "MMViewer.Audio"
  !insertmacro ${DO} "m3u8" "MMViewer.Playlist"
  !insertmacro ${DO} "m3u" "MMViewer.Playlist"
!macroend

; Tells Windows that the list of programs for files has changed.
!macro MMV_TELL_WINDOWS
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro PMM_REMEMBER_SHORTCUTS 0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro MMV_CLASS "MMViewer.Video" "Video file"
  !insertmacro MMV_CLASS "MMViewer.Audio" "Audio file"
  !insertmacro MMV_CLASS "MMViewer.Playlist" "Playlist"
  WriteRegStr HKCU "${MMV_APP}" "FriendlyAppName" "${PRODUCTNAME}"
  WriteRegStr HKCU "${MMV_APP}\shell\open\command" "" '${MMV_OPEN}'
  WriteRegStr HKCU "${MMV_ABOUT}" "ApplicationName" "${PRODUCTNAME}"
  WriteRegStr HKCU "${MMV_ABOUT}" "ApplicationDescription" "Plays video and audio"
  WriteRegStr HKCU "Software\RegisteredApplications" "${PRODUCTNAME}" "${MMV_ABOUT}"
  !insertmacro MMV_EVERY_TYPE MMV_OFFER
  !insertmacro MMV_TELL_WINDOWS
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Not when a newer setup removes the old files first: the user's choice in Windows must stay valid.
  ${If} $UpdateMode <> 1
    !insertmacro MMV_EVERY_TYPE MMV_TAKE_BACK
    DeleteRegKey HKCU "Software\Classes\MMViewer.Video"
    DeleteRegKey HKCU "Software\Classes\MMViewer.Audio"
    DeleteRegKey HKCU "Software\Classes\MMViewer.Playlist"
    DeleteRegKey HKCU "${MMV_APP}"
    DeleteRegKey HKCU "Software\${PRODUCTNAME}"
    DeleteRegValue HKCU "Software\RegisteredApplications" "${PRODUCTNAME}"
    !insertmacro MMV_TELL_WINDOWS
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREFINISHPAGE
  !insertmacro PMM_SHORTCUTS_PAGE
!macroend
