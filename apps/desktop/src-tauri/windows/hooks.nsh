; Nexus Download Manager kurulum kancaları (Tauri NSIS).
; Kurulumdan sonra tarayıcı köprüsü (Native Messaging) HKCU altına kaydedilir; kaldırırken temizlenir.

!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\nexus-desktop.exe" --register-native-host'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec 'taskkill /IM "nexus-desktop.exe" /F'
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.nexusdm.host"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.nexusdm.host"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.nexusdm.host"
  DeleteRegKey HKCU "Software\Chromium\NativeMessagingHosts\com.nexusdm.host"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Nexus Download Manager"
!macroend
