//! Parolalar veritabanında değil, işletim sisteminin kimlik kasasında tutulur
//! (Windows'ta Kimlik Bilgisi Yöneticisi).

const SERVICE: &str = "NexusDownloadManager";

fn entry(key: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(SERVICE, key).ok()
}

pub fn set(key: &str, value: &str) -> Result<(), String> {
    let e = entry(key).ok_or("Kimlik kasasına erişilemedi")?;
    if value.is_empty() {
        let _ = e.delete_credential();
        return Ok(());
    }
    e.set_password(value).map_err(|err| format!("Parola kaydedilemedi: {err}"))
}

pub fn get(key: &str) -> Option<String> {
    entry(key)?.get_password().ok()
}

pub const PROXY_PASSWORD: &str = "proxy";
