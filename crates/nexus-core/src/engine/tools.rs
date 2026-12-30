//! Video siteleri için dış araçlar: yt-dlp (site çözümleyici), ffmpeg (görüntü+ses
//! birleştirme) ve YouTube'un JavaScript sınamaları için bir JS çalıştırıcısı (Deno/Node).
//!
//! Araçlar önce uygulamanın `tools` klasöründe, sonra PATH'te aranır. Eksikse ve
//! kullanıcı izin verdiyse (varsayılan) resmî GitHub sürümlerinden indirilir; her dosya
//! yayıncının yayımladığı SHA-256 özetiyle doğrulanır, uyuşmazsa kurulmaz.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::error::{NexusError, Result};
use crate::settings::VideoSiteSettings;

const YTDLP_BASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
const FFMPEG_BASE: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest";
const FFMPEG_ZIP: &str = "ffmpeg-master-latest-win64-gpl-shared.zip";
const DENO_BASE: &str = "https://github.com/denoland/deno/releases/latest/download";
const DENO_ZIP: &str = "deno-x86_64-pc-windows-msvc.zip";

/// Bu sistem için Deno paketi (yoksa otomatik kurulmaz).
fn deno_zip() -> Option<&'static str> {
    if cfg!(windows) {
        Some(DENO_ZIP)
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("deno-aarch64-apple-darwin.zip")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("deno-x86_64-apple-darwin.zip")
    } else {
        None
    }
}

/// macOS'ta Finder'dan açılan uygulamalar kabuğun PATH'ini almaz; Homebrew gibi
/// paket yöneticilerinin klasörleri ayrıca aranır.
const EXTRA_BIN_DIRS: &[&str] = if cfg!(target_os = "macos") { &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] } else { &[] };
/// yt-dlp kendiliğinden güncelleme aralığı.
const UPDATE_EVERY: Duration = Duration::from_secs(7 * 24 * 3600);

#[derive(Debug, Clone, PartialEq)]
pub enum JsRuntime {
    Deno(PathBuf),
    Node(PathBuf),
}

impl JsRuntime {
    /// yt-dlp `--js-runtimes` değeri.
    pub fn arg(&self) -> String {
        match self {
            JsRuntime::Deno(p) => format!("deno:{}", p.display()),
            JsRuntime::Node(p) => format!("node:{}", p.display()),
        }
    }
    fn label(&self) -> String {
        match self {
            JsRuntime::Deno(p) => format!("Deno ({})", p.display()),
            JsRuntime::Node(p) => format!("Node.js ({})", p.display()),
        }
    }
}

/// Bulunan araçlar.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub ytdlp: PathBuf,
    /// ffmpeg.exe'nin bulunduğu klasör.
    pub ffmpeg_dir: Option<PathBuf>,
    pub js: Option<JsRuntime>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub tools_dir: String,
    pub ytdlp: Option<String>,
    pub ytdlp_version: Option<String>,
    pub ffmpeg: Option<String>,
    pub js_runtime: Option<String>,
    /// Kurulum/güncelleme sürüyorsa ne yapıldığı.
    pub busy: Option<String>,
    /// Bu işletim sisteminde otomatik kurulum destekleniyor mu?
    pub can_install: bool,
}

pub struct Tools {
    dir: PathBuf,
    busy: Mutex<Option<String>>,
    lock: tokio::sync::Mutex<()>,
    /// Node sürüm denetimi her istekte bir süreç başlatmasın diye kısa süreli önbellek.
    node_ok: Mutex<Option<(std::time::Instant, PathBuf, bool)>>,
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// PATH'te çalıştırılabilir dosya arar.
pub fn which(name: &str) -> Option<PathBuf> {
    let file = exe(name);
    std::env::var_os("PATH")
        .and_then(|p| std::env::split_paths(&p).map(|d| d.join(&file)).find(|c| c.is_file()))
        .or_else(|| EXTRA_BIN_DIRS.iter().map(|d| Path::new(d).join(&file)).find(|c| c.is_file()))
}

/// Konsol penceresi açmadan, uygulama kapanınca öldürülen bir alt süreç komutu.
pub fn command(program: &Path) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(program);
    c.stdin(std::process::Stdio::null()).kill_on_drop(true);
    // yt-dlp (Python) çıktısı her zaman UTF-8 olsun; Türkçe başlıklar bozulmasın.
    c.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

async fn output_line(program: &Path, args: &[&str]) -> Option<String> {
    let out = tokio::time::timeout(Duration::from_secs(20), command(program).args(args).output()).await.ok()?.ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).lines().next().map(|l| l.trim().to_string())
}

impl Tools {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, busy: Mutex::new(None), lock: tokio::sync::Mutex::new(()), node_ok: Mutex::new(None) }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Şu an süren kurulum/güncelleme iletisi (süreç başlatmaz; pencere sık sorabilir).
    pub fn busy(&self) -> Option<String> {
        self.busy.lock().unwrap().clone()
    }

    fn set_busy(&self, m: Option<&str>) {
        *self.busy.lock().unwrap() = m.map(str::to_string);
    }

    /// Tek dosyalık yt-dlp (Linux; Windows'ta eski kurulumlar).
    fn own_ytdlp_onefile(&self) -> PathBuf {
        self.dir.join(exe("yt-dlp"))
    }

    /// Windows'ta klasör sürümü (yt-dlp_win.zip): tek dosyalık sürüm her açılışta kendini
    /// geçici klasöre açtığı için 1-3 sn kaybettirir; klasör sürümü anında başlar.
    /// Çalışan exe'nin klasörü değiştirilemediği için her sürüm ayrı klasöre kurulur,
    /// geçerli olanın adı `yt-dlp.current` dosyasında tutulur.
    fn own_ytdlp_dir(&self) -> Option<PathBuf> {
        let name = std::fs::read_to_string(self.dir.join("yt-dlp.current")).ok()?;
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\']) || name.contains("..") {
            return None;
        }
        let p = self.dir.join(name).join(exe("yt-dlp"));
        p.is_file().then_some(p)
    }

    /// Nexus'un kendi kurduğu yt-dlp (varsa).
    fn own_ytdlp(&self) -> PathBuf {
        self.own_ytdlp_dir().unwrap_or_else(|| self.own_ytdlp_onefile())
    }

    pub fn find_ytdlp(&self) -> Option<PathBuf> {
        let own = self.own_ytdlp();
        if own.is_file() { Some(own) } else { which("yt-dlp") }
    }

    pub fn find_ffmpeg(&self, s: &VideoSiteSettings) -> Option<PathBuf> {
        let custom = s.ffmpeg_dir.trim();
        if !custom.is_empty() {
            let p = PathBuf::from(custom);
            // Kullanıcı ffmpeg.exe'nin kendisini de seçmiş olabilir.
            let dir = if p.is_file() { p.parent().map(Path::to_path_buf) } else { Some(p) };
            if let Some(d) = dir.filter(|d| d.join(exe("ffmpeg")).is_file()) {
                return Some(d);
            }
        }
        let own = self.dir.join("ffmpeg");
        if own.join(exe("ffmpeg")).is_file() {
            return Some(own);
        }
        which("ffmpeg").and_then(|p| p.parent().map(Path::to_path_buf))
    }

    pub async fn find_js(&self) -> Option<JsRuntime> {
        let own = self.dir.join(exe("deno"));
        if own.is_file() {
            return Some(JsRuntime::Deno(own));
        }
        if let Some(d) = which("deno") {
            return Some(JsRuntime::Deno(d));
        }
        // yt-dlp Node 22 ve üstünü destekler.
        let node = which("node")?;
        if let Some((at, p, ok)) = self.node_ok.lock().unwrap().clone() {
            if p == node && at.elapsed() < Duration::from_secs(600) {
                return ok.then_some(JsRuntime::Node(node));
            }
        }
        let ok = match output_line(&node, &["--version"]).await {
            Some(v) => v.trim_start_matches('v').split('.').next().and_then(|m| m.parse::<u32>().ok()).is_some_and(|m| m >= 22),
            None => false,
        };
        *self.node_ok.lock().unwrap() = Some((std::time::Instant::now(), node.clone(), ok));
        ok.then_some(JsRuntime::Node(node))
    }

    pub async fn status(&self, s: &VideoSiteSettings) -> ToolStatus {
        let ytdlp = self.find_ytdlp();
        let ytdlp_version = match &ytdlp {
            Some(p) => output_line(p, &["--version"]).await,
            None => None,
        };
        ToolStatus {
            tools_dir: self.dir.display().to_string(),
            ytdlp: ytdlp.map(|p| p.display().to_string()),
            ytdlp_version,
            ffmpeg: self.find_ffmpeg(s).map(|p| p.display().to_string()),
            js_runtime: self.find_js().await.map(|j| j.label()),
            busy: self.busy.lock().unwrap().clone(),
            can_install: cfg!(windows) || cfg!(target_os = "linux") || cfg!(target_os = "macos"),
        }
    }

    /// Gerekli araçları bulur; eksikse (izin varsa) kurar. yt-dlp olmadan çalışılamaz;
    /// ffmpeg ve JS çalıştırıcısı yoksa yt-dlp kısıtlı çalışır (ör. birleştirme yapılamaz).
    pub async fn ensure(&self, client: &reqwest::Client, s: &VideoSiteSettings) -> Result<Resolved> {
        let _g = self.lock.lock().await;
        let r = self.ensure_inner(client, s).await;
        self.set_busy(None);
        r
    }

    async fn ensure_inner(&self, client: &reqwest::Client, s: &VideoSiteSettings) -> Result<Resolved> {
        let mut ytdlp = self.find_ytdlp();
        if ytdlp.is_none() && s.auto_install {
            self.install_ytdlp(client).await?;
            ytdlp = self.find_ytdlp();
        } else if cfg!(windows) && s.auto_install && self.own_ytdlp_dir().is_none() && self.own_ytdlp_onefile().is_file() {
            // Eski tek dosyalık kurulumu hızlı açılan klasör sürümüne taşı.
            match self.install_ytdlp(client).await {
                Ok(()) => ytdlp = self.find_ytdlp(),
                Err(e) => tracing::warn!("yt-dlp klasör sürümüne geçilemedi: {e}"),
            }
        }
        // Güncelleme artık sessizce yapılmaz: açılışta denetlenir ve kullanıcıya sorulur.
        let _ = s.auto_update;
        let ytdlp = ytdlp.ok_or_else(|| {
            NexusError::Other("Video siteleri için video aracı gerekli ama bulunamadı. Ayarlar > Video siteleri bölümünden kurabilirsiniz.".into())
        })?;
        let mut ffmpeg_dir = self.find_ffmpeg(s);
        if ffmpeg_dir.is_none() && s.auto_install && cfg!(windows) {
            self.install_ffmpeg(client).await?;
            ffmpeg_dir = self.find_ffmpeg(s);
        }
        let mut js = self.find_js().await;
        if js.is_none() && s.auto_install && deno_zip().is_some() {
            self.install_deno(client).await?;
            js = self.find_js().await;
        }
        Ok(Resolved { ytdlp, ffmpeg_dir, js })
    }

    /// Bileşen güncellemesi var mı? Yalnız yayıncının özet dosyası (~birkaç KB) indirilir.
    pub async fn component_update_available(&self, client: &reqwest::Client) -> Result<bool> {
        if !cfg!(windows) || self.own_ytdlp_dir().is_none() {
            return Ok(false);
        }
        let cur = std::fs::read_to_string(self.dir.join("yt-dlp.current")).unwrap_or_default();
        let sums = fetch_text(client, &format!("{YTDLP_BASE}/SHA2-256SUMS")).await?;
        let Some(want) = sum_for(&sums, "yt-dlp_win.zip") else { return Ok(false) };
        Ok(cur.trim() != format!("yt-dlp-{}", &want[..12]))
    }

    #[allow(dead_code)]
    fn ytdlp_is_stale(&self) -> bool {
        let p = self.own_ytdlp_dir().map(|_| self.dir.join("yt-dlp.current")).unwrap_or_else(|| self.own_ytdlp_onefile());
        std::fs::metadata(p)
            .and_then(|m| m.modified())
            .map(|t| SystemTime::now().duration_since(t).unwrap_or_default() > UPDATE_EVERY)
            .unwrap_or(false)
    }

    /// Kullanıcının "Şimdi güncelle" düğmesi: yt-dlp'yi (yalnızca bizim kurduğumuzu) yeniler.
    pub async fn update_ytdlp(&self, client: &reqwest::Client) -> Result<()> {
        let _g = self.lock.lock().await;
        if self.own_ytdlp().is_file() || which("yt-dlp").is_none() {
            let r = self.install_ytdlp(client).await;
            self.set_busy(None);
            r
        } else {
            Err(NexusError::Other("Video bileşeni bilgisayarınızda ayrıca kurulu; onu kendi yöntemiyle güncelleyin ya da kaldırıp Nexus'un kurmasına izin verin.".into()))
        }
    }

    /// Eksik tüm araçları kurar (Ayarlar'daki "Araçları kur" düğmesi).
    pub async fn install_missing(&self, client: &reqwest::Client, s: &VideoSiteSettings) -> Result<()> {
        let mut s = s.clone();
        s.auto_install = true;
        s.auto_update = false;
        self.ensure(client, &s).await.map(|_| ())
    }

    async fn install_ytdlp(&self, client: &reqwest::Client) -> Result<()> {
        let asset = if cfg!(windows) {
            "yt-dlp_win.zip"
        } else if cfg!(target_os = "linux") {
            "yt-dlp_linux"
        } else if cfg!(target_os = "macos") {
            "yt-dlp_macos"
        } else {
            return Err(NexusError::Other("Bu işletim sistemi için video aracı otomatik kurulamıyor; PATH'e kurun.".into()));
        };
        self.set_busy(Some("Video bileşeni indiriliyor…"));
        tokio::fs::create_dir_all(&self.dir).await?;
        let sums = fetch_text(client, &format!("{YTDLP_BASE}/SHA2-256SUMS")).await?;
        let want = sum_for(&sums, asset).ok_or_else(|| NexusError::Other(format!("video aracı özet dosyasında {asset} yok.")))?;
        let tmp = self.dir.join(format!("{asset}.indiriliyor"));
        download_verified(client, &format!("{YTDLP_BASE}/{asset}"), &tmp, &want).await?;
        if asset.ends_with(".zip") {
            self.set_busy(Some("Video bileşeni kuruluyor…"));
            let name = format!("yt-dlp-{}", &want[..12]);
            let dest = self.dir.join(&name);
            let (zip, d2) = (tmp.clone(), dest.clone());
            let res = tokio::task::spawn_blocking(move || {
                let _ = std::fs::remove_dir_all(&d2);
                extract_tree(&zip, &d2)
            })
            .await
            .map_err(|e| NexusError::Other(e.to_string()))?;
            let _ = std::fs::remove_file(&tmp);
            res?;
            if !dest.join(exe("yt-dlp")).is_file() {
                return Err(NexusError::Other("video aracı paketinde araç dosyası yok.".into()));
            }
            std::fs::write(self.dir.join("yt-dlp.current"), &name)?;
            // Eski sürümleri temizle (çalışıyorsa silinemez, bir dahaki kurulumda denenir).
            if let Ok(rd) = std::fs::read_dir(&self.dir) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if n.starts_with("yt-dlp-") && n != name && e.path().is_dir() {
                        let _ = std::fs::remove_dir_all(e.path());
                    }
                }
            }
            let _ = std::fs::remove_file(self.own_ytdlp_onefile());
            tracing::info!("yt-dlp kuruldu: {}", dest.display());
            return Ok(());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        }
        replace(&tmp, &self.own_ytdlp())?;
        tracing::info!("yt-dlp kuruldu: {}", self.own_ytdlp().display());
        Ok(())
    }

    async fn install_ffmpeg(&self, client: &reqwest::Client) -> Result<()> {
        self.set_busy(Some("Birleştirme bileşeni indiriliyor (~95 MB)…"));
        tokio::fs::create_dir_all(&self.dir).await?;
        let sums = fetch_text(client, &format!("{FFMPEG_BASE}/checksums.sha256")).await?;
        let want = sum_for(&sums, FFMPEG_ZIP).ok_or_else(|| NexusError::Other("birleştirme aracı özet dosyasında paket yok.".into()))?;
        let zip = self.dir.join("ffmpeg.zip.indiriliyor");
        download_verified(client, &format!("{FFMPEG_BASE}/{FFMPEG_ZIP}"), &zip, &want).await?;
        self.set_busy(Some("Birleştirme bileşeni kuruluyor…"));
        let dest = self.dir.join("ffmpeg");
        let zip2 = zip.clone();
        let res = tokio::task::spawn_blocking(move || {
            // bin/ altındaki exe ve dll'ler; oynatıcı (ffplay) gerekmez.
            extract(&zip2, &dest, |name| {
                let (dir, file) = name.rsplit_once('/')?;
                let lower = file.to_ascii_lowercase();
                (dir.ends_with("/bin") && !file.is_empty() && lower != "ffplay.exe").then(|| file.to_string())
            })
        })
        .await
        .map_err(|e| NexusError::Other(e.to_string()))?;
        let _ = std::fs::remove_file(&zip);
        res
    }

    async fn install_deno(&self, client: &reqwest::Client) -> Result<()> {
        self.set_busy(Some("Yardımcı bileşen indiriliyor (~45 MB)…"));
        tokio::fs::create_dir_all(&self.dir).await?;
        // Deno'nun özet dosyası PowerShell Get-FileHash biçiminde: "Hash      : ABC..."
        let pkg = deno_zip().ok_or_else(|| NexusError::Other("Bu sistem için yardımcı bileşen otomatik kurulamıyor.".into()))?;
        let txt = fetch_text(client, &format!("{DENO_BASE}/{pkg}.sha256sum")).await?;
        let want = txt
            .lines()
            .find_map(|l| l.trim().strip_prefix("Hash").map(|r| r.trim_start_matches([' ', ':']).trim().to_ascii_lowercase()))
            .or_else(|| sum_for(&txt, pkg))
            .filter(|h| h.len() == 64)
            .ok_or_else(|| NexusError::Other("yardımcı çalıştırıcı özet dosyası okunamadı.".into()))?;
        let zip = self.dir.join("deno.zip.indiriliyor");
        download_verified(client, &format!("{DENO_BASE}/{pkg}"), &zip, &want).await?;
        let dest = self.dir.clone();
        let zip2 = zip.clone();
        let file = exe("deno");
        let res = tokio::task::spawn_blocking(move || {
            extract(&zip2, &dest, |name| name.eq_ignore_ascii_case(&file).then(|| file.clone()))
        })
        .await
        .map_err(|e| NexusError::Other(e.to_string()))?;
        let _ = std::fs::remove_file(&zip);
        res
    }
}

/// `sha256  dosya` biçimli özet listesinden bir dosyanın özetini bulur.
pub fn sum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let h = it.next()?;
        let f = it.next()?.trim_start_matches('*');
        (f == file && h.len() == 64).then(|| h.to_ascii_lowercase())
    })
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<String> {
    let r = client.get(url).send().await.map_err(|e| NexusError::Network(format!("{url}: {e}")))?;
    if !r.status().is_success() {
        return Err(NexusError::Other(format!("{url} alınamadı (HTTP {}).", r.status().as_u16())));
    }
    let b = r.bytes().await.map_err(|e| NexusError::Network(e.to_string()))?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

async fn download_verified(client: &reqwest::Client, url: &str, dest: &Path, want_sha: &str) -> Result<()> {
    let r = client.get(url).send().await.map_err(|e| NexusError::Network(format!("{url}: {e}")))?;
    if !r.status().is_success() {
        return Err(NexusError::Other(format!("{url} indirilemedi (HTTP {}).", r.status().as_u16())));
    }
    let mut f = tokio::fs::File::create(dest).await?;
    let mut h = Sha256::new();
    let mut stream = r.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| NexusError::Network(e.to_string()))?;
        h.update(&chunk);
        f.write_all(&chunk).await?;
    }
    f.flush().await?;
    drop(f);
    let got = hex::encode(h.finalize());
    if got != want_sha {
        let _ = tokio::fs::remove_file(dest).await;
        return Err(NexusError::Other(format!("İndirilen araç doğrulanamadı (SHA-256 uyuşmuyor): {url}. Kurulmadı.")));
    }
    Ok(())
}

/// Var olan dosyayı (çalışıyor olabilir) güvenle değiştirir.
fn replace(tmp: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        // Windows'ta çalışan exe silinemez ama yeniden adlandırılabilir.
        let old = dest.with_extension("eski");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(dest, &old)?;
        let _ = std::fs::remove_file(&old);
    }
    std::fs::rename(tmp, dest)?;
    Ok(())
}

/// Zip'i klasör yapısıyla `dest` altına çıkarır; dışarı taşan yollar (../, mutlak) atlanır.
fn extract_tree(zip_path: &Path, dest: &Path) -> Result<()> {
    let f = std::fs::File::open(zip_path)?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| NexusError::Other(format!("Zip açılamadı: {e}")))?;
    std::fs::create_dir_all(dest)?;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| NexusError::Other(format!("Zip okunamadı: {e}")))?;
        let Some(rel) = e.enclosed_name() else { continue };
        let out = dest.join(rel);
        if e.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut w = std::fs::File::create(&out)?;
        std::io::copy(&mut e, &mut w)?;
    }
    Ok(())
}

/// Zip'ten `pick` ile seçilen girdileri `dest` klasörüne düz olarak çıkarır.
fn extract(zip_path: &Path, dest: &Path, pick: impl Fn(&str) -> Option<String>) -> Result<()> {
    let f = std::fs::File::open(zip_path)?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| NexusError::Other(format!("Zip açılamadı: {e}")))?;
    std::fs::create_dir_all(dest)?;
    let mut n = 0;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| NexusError::Other(format!("Zip okunamadı: {e}")))?;
        if e.is_dir() {
            continue;
        }
        let Ok(name) = e.name().map(|n| n.into_owned()) else { continue };
        let Some(file) = pick(&name) else { continue };
        // Yol aşımı (../) olmasın: yalnızca düz dosya adı.
        if file.contains(['/', '\\']) || file.contains("..") {
            continue;
        }
        let tmp = dest.join(format!("{file}.indiriliyor"));
        let mut out = std::fs::File::create(&tmp)?;
        std::io::copy(&mut e, &mut out)?;
        drop(out);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        }
        replace(&tmp, &dest.join(&file))?;
        n += 1;
    }
    if n == 0 {
        return Err(NexusError::Other("Paketin içinde beklenen dosyalar yok.".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn extract_tree_keeps_folders_and_blocks_escape() {
        use std::io::Write;
        let d = tempfile::tempdir().unwrap();
        let zp = d.path().join("a.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        w.start_file("yt-dlp.exe", o).unwrap();
        w.write_all(b"exe").unwrap();
        w.start_file("_internal/lib/x.pyd", o).unwrap();
        w.write_all(b"lib").unwrap();
        w.start_file("../kacak.txt", o).unwrap();
        w.write_all(b"no").unwrap();
        w.finish().unwrap();
        let out = d.path().join("out");
        super::extract_tree(&zp, &out).unwrap();
        assert_eq!(std::fs::read(out.join("_internal/lib/x.pyd")).unwrap(), b"lib");
        assert!(out.join("yt-dlp.exe").is_file());
        assert!(!d.path().join("kacak.txt").exists());
    }

    use super::*;
    #[test]
    fn parses_sums() {
        let s = "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6  yt-dlp.exe\n57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a  yt-dlp_linux\n";
        assert_eq!(sum_for(s, "yt-dlp.exe").unwrap(), "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6");
        assert!(sum_for(s, "yt-dlp").is_none());
    }

    /// İnternet gerektirir: `cargo test -p nexus-core installs_windows_tools -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn installs_windows_tools() {
        let dir = tempfile::tempdir().unwrap();
        let t = Tools::new(dir.path().to_path_buf());
        let c = reqwest::Client::new();
        t.install_ytdlp(&c).await.unwrap();
        assert!(t.own_ytdlp().is_file());
        #[cfg(windows)]
        assert!(t.own_ytdlp_dir().is_some(), "Windows'ta klasör sürümü kurulmalı");
        t.install_ffmpeg(&c).await.unwrap();
        assert!(dir.path().join("ffmpeg/ffmpeg.exe").is_file());
        assert!(dir.path().join("ffmpeg/ffprobe.exe").is_file());
        assert!(!dir.path().join("ffmpeg/ffplay.exe").exists());
        assert!(std::fs::read_dir(dir.path().join("ffmpeg")).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with("avcodec")));
        t.install_deno(&c).await.unwrap();
        assert!(dir.path().join("deno.exe").is_file());
        assert!(!dir.path().join("ffmpeg.zip.indiriliyor").exists());
    }
}
