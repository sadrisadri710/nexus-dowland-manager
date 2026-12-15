//! Uyku engelleme ve "indirmeler bitince" güç işlemleri.

/// İndirme sürerken sistemin uykuya geçmesini engeller (yalnızca Windows).
pub fn keep_awake(on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
        let flags = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
        SetThreadExecutionState(flags);
    }
    #[cfg(not(windows))]
    let _ = on;
}

/// "sleep" | "shutdown". Kullanıcı arayüzdeki geri sayımı onayladıktan sonra çağrılır.
pub fn perform(action: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = match action {
            "shutdown" => {
                let mut c = std::process::Command::new("shutdown");
                c.args(["/s", "/t", "30", "/c", "Nexus Download Manager: indirmeler tamamlandı."]);
                c
            }
            "sleep" => {
                let mut c = std::process::Command::new("rundll32.exe");
                c.args(["powrprof.dll,SetSuspendState", "0,1,0"]);
                c
            }
            _ => return Err("Bilinmeyen işlem".into()),
        };
        cmd.creation_flags(NO_WINDOW).spawn().map(|_| ()).map_err(|e| format!("İşlem başlatılamadı: {e}"))
    }
    #[cfg(not(windows))]
    {
        Err(format!("“{action}” yalnızca Windows'ta desteklenir."))
    }
}
