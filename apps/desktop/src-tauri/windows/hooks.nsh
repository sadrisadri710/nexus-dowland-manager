; Nexus Download Manager kurulum kancaları (Tauri NSIS).
; Kurulumdan sonra tarayıcı köprüsü (Native Messaging) HKCU altına kaydedilir; kaldırırken temizlenir.

; Tarayıcı açıkken köprü (nexus-host.exe) çalışır ve dosyası kilitlidir; kapatılmazsa eski sürüm yerinde kalır.
; Tarayıcı eklentisi bağlantı koparsa kendiliğinden yeniden bağlanır.
!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'taskkill /IM "nexus-host.exe" /F'
  Sleep 300
!macroend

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
