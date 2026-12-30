//! Uyku engelleme ve "indirmeler bitince" güç işlemleri.

/// İndirme sürerken sistemin uykuya geçmesini engeller (yalnızca Windows).
pub fn keep_awake(on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
        let flags = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
        SetThreadExecutionState(flags);
    }
    #[cfg(target_os = "macos")]
    mac::keep_awake(on);
    #[cfg(not(any(windows, target_os = "macos")))]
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
    #[cfg(target_os = "macos")]
    {
        // Kapatma: sistemin kendi "Kapat" isteği (kaydedilmemiş belgeler için uygulamalar sorar).
        let script = match action {
            "shutdown" => "tell application \"System Events\" to shut down",
            "sleep" => "tell application \"System Events\" to sleep",
            _ => return Err("Bilinmeyen işlem".into()),
        };
        std::process::Command::new("/usr/bin/osascript").args(["-e", script]).spawn().map(|_| ()).map_err(|e| format!("İşlem başlatılamadı: {e}"))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Err(format!("“{action}” bu sistemde desteklenmiyor."))
    }
}

/// macOS: indirme sürerken `caffeinate -i` sistemin uykuya geçmesini engeller;
/// uygulama kapanırsa `-w` sayesinde kendiliğinden biter.
#[cfg(target_os = "macos")]
mod mac {
    use std::sync::Mutex;
    static CHILD: Mutex<Option<std::process::Child>> = Mutex::new(None);

    pub fn keep_awake(on: bool) {
        let mut g = CHILD.lock().unwrap();
        if on {
            if g.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
                return;
            }
            let pid = std::process::id().to_string();
            *g = std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &pid]).spawn().ok();
        } else if let Some(mut c) = g.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
