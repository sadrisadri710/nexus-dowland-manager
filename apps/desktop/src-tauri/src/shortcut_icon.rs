//! Dönem simgesi için masaüstü ve Başlat menüsündeki Nexus kısayolları (.lnk).
//!
//! Yalnız hedefi bu uygulamanın exe'si olan kısayollara dokunulur. Önceki simge yolu saklanır,
//! dönem bitince (ya da tema kapatılınca) geri yazılır. Windows dışında bir şey yapmaz.

use std::path::Path;

/// PNG'yi tek görüntülü .ico kabına koyar (Windows Vista ve sonrası PNG'li .ico'yu okur).
pub fn png_to_ico(png: &[u8]) -> Vec<u8> {
    let (w, h) = if png.len() >= 24 && &png[1..4] == b"PNG" {
        (u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap()))
    } else {
        (256, 256)
    };
    let dim = |v: u32| if v >= 256 { 0u8 } else { v as u8 };
    let mut out = Vec::with_capacity(22 + png.len());
    out.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    out.extend_from_slice(&[dim(w), dim(h), 0, 0, 1, 0, 32, 0]);
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(png);
    out
}

#[cfg(windows)]
fn powershell(script: &str, envs: &[(&str, &str)]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut c = std::process::Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    for (k, v) in envs {
        c.env(k, v);
    }
    let out = c.creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Kısayolların simgesini `ico` yapar; ilk kez değiştirilenlerin eski simgesini `state` dosyasına yazar.
/// Yollar komut satırına değil ortam değişkenlerine konur (içerikleri komut olarak yorumlanmaz).
#[cfg(windows)]
pub fn apply(ico: &Path, state: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let script = r#"
$ErrorActionPreference = 'Stop'
$sh = New-Object -ComObject WScript.Shell
$exe = $env:NX_EXE; $ico = $env:NX_ICO; $state = $env:NX_STATE
$saved = @{}
if (Test-Path -LiteralPath $state) { (Get-Content -LiteralPath $state -Raw | ConvertFrom-Json).PSObject.Properties | ForEach-Object { $saved[$_.Name] = $_.Value } }
$dirs = @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('CommonDesktopDirectory'), [Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('CommonPrograms'))
foreach ($d in $dirs) {
  if (-not $d -or -not (Test-Path -LiteralPath $d)) { continue }
  Get-ChildItem -LiteralPath $d -Filter *.lnk -Recurse -Depth 1 -ErrorAction SilentlyContinue | ForEach-Object {
    try {
      $l = $sh.CreateShortcut($_.FullName)
      if ($l.TargetPath -ieq $exe) {
        $old = $l.IconLocation
        # Zaten bizim simgemizse "eski" diye kaydetme (uygulamanın kendi simgesi: ",0").
        if ($old -like "$ico,*") { $old = ',0' }
        if (-not $saved.ContainsKey($_.FullName)) { $saved[$_.FullName] = $old }
        $l.IconLocation = "$ico,0"; $l.Save()
      }
    } catch {}
  }
}
$saved | ConvertTo-Json | Set-Content -LiteralPath $state -Encoding UTF8
Start-Process -FilePath ie4uinit.exe -ArgumentList '-show' -WindowStyle Hidden -ErrorAction SilentlyContinue
"#;
    let (e, i, s) = (exe.to_string_lossy(), ico.to_string_lossy(), state.to_string_lossy());
    powershell(script, &[("NX_EXE", &e), ("NX_ICO", &i), ("NX_STATE", &s)]).map(|_| ())
}

/// Saklanan eski simgeleri geri yazar. Kayıtta olmayan (taşınmış, yeniden adlandırılmış) ama
/// hâlâ bizim simgemizi gösteren Nexus kısayolları da uygulamanın kendi simgesine döner.
#[cfg(windows)]
pub fn restore(ico: &Path, state: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let script = r#"
$ErrorActionPreference = 'Stop'
$sh = New-Object -ComObject WScript.Shell
$exe = $env:NX_EXE; $ico = $env:NX_ICO; $state = $env:NX_STATE
if (Test-Path -LiteralPath $state) {
  (Get-Content -LiteralPath $state -Raw | ConvertFrom-Json).PSObject.Properties | ForEach-Object {
    try { if (Test-Path -LiteralPath $_.Name) { $l = $sh.CreateShortcut($_.Name); $l.IconLocation = [string]$_.Value; $l.Save() } } catch {}
  }
  Remove-Item -LiteralPath $state -Force
}
$dirs = @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('CommonDesktopDirectory'), [Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('CommonPrograms'))
foreach ($d in $dirs) {
  if (-not $d -or -not (Test-Path -LiteralPath $d)) { continue }
  Get-ChildItem -LiteralPath $d -Filter *.lnk -Recurse -Depth 1 -ErrorAction SilentlyContinue | ForEach-Object {
    try { $l = $sh.CreateShortcut($_.FullName); if ($l.TargetPath -ieq $exe -and $l.IconLocation -like "$ico,*") { $l.IconLocation = ',0'; $l.Save() } } catch {}
  }
}
Start-Process -FilePath ie4uinit.exe -ArgumentList '-show' -WindowStyle Hidden -ErrorAction SilentlyContinue
"#;
    let (e, i, s) = (exe.to_string_lossy(), ico.to_string_lossy(), state.to_string_lossy());
    powershell(script, &[("NX_EXE", &e), ("NX_ICO", &i), ("NX_STATE", &s)]).map(|_| ())
}

#[cfg(not(windows))]
pub fn apply(_ico: &Path, _state: &Path) -> Result<(), String> { Ok(()) }
#[cfg(not(windows))]
pub fn restore(_ico: &Path, _state: &Path) -> Result<(), String> { Ok(()) }

#[cfg(test)]
mod tests {
    #[test]
    fn ico_header() {
        let mut png = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];
        png.extend_from_slice(&256u32.to_be_bytes());
        png.extend_from_slice(&48u32.to_be_bytes());
        let ico = super::png_to_ico(&png);
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!(ico[6], 0, "256 piksel 0 yazılır");
        assert_eq!(ico[7], 48);
        assert_eq!(u32::from_le_bytes(ico[18..22].try_into().unwrap()), 22);
        assert_eq!(&ico[22..], &png[..]);
    }
}
