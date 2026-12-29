//! MPEG-DASH (.mpd) indirme: şifresiz, bitmiş (static) sunumlar.
//!
//! En yüksek bant genişlikli görüntü ve ses temsilleri seçilir, parçaları HLS ile aynı
//! parça indiricisiyle indirilir. İkisi de fragmanlı MP4 ise tek bir MP4 dosyasında
//! birleştirilir (`mp4mux`); WebM gibi diğer kaplarda görüntü ve ses ayrı dosyalara yazılır.
//! DRM (ContentProtection) içeren ya da canlı (dynamic) sunumlar bilinçli olarak reddedilir.

use roxmltree::{Document, Node};

use crate::error::{NexusError, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub kind: &'static str, // "video" | "audio"
    pub mime: String,
    pub codecs: Option<String>,
    pub bandwidth: u64,
    pub height: Option<u32>,
    pub init: Option<String>,
    pub segments: Vec<String>,
}

impl Track {
    pub fn is_mp4(&self) -> bool {
        self.mime.contains("mp4")
    }
    pub fn ext(&self) -> &'static str {
        match (self.kind, self.mime.as_str()) {
            (_, m) if m.contains("webm") => "webm",
            ("audio", _) => "m4a",
            _ => "mp4",
        }
    }
    pub fn urls(&self) -> Vec<String> {
        self.init.iter().cloned().chain(self.segments.iter().cloned()).collect()
    }
}

#[derive(Debug, PartialEq)]
pub struct Plan {
    pub video: Option<Track>,
    pub audio: Option<Track>,
}

fn err(m: &str) -> NexusError {
    NexusError::Other(m.into())
}

/// ISO 8601 süre (PT1H2M3.5S, P1DT2H) → saniye.
pub fn iso_duration(s: &str) -> Option<f64> {
    let s = s.trim().strip_prefix('P')?;
    let (date, time) = s.split_once('T').unwrap_or((s, ""));
    let mut total = 0.0;
    let mut num = String::new();
    for c in date.chars() {
        match c {
            'D' => { total += num.parse::<f64>().ok()? * 86400.0; num.clear(); }
            'W' => { total += num.parse::<f64>().ok()? * 604800.0; num.clear(); }
            'Y' | 'M' => return None, // takvim tabanlı süreler sunumlarda kullanılmaz
            _ => num.push(c),
        }
    }
    for c in time.chars() {
        let mul = match c { 'H' => 3600.0, 'M' => 60.0, 'S' => 1.0, _ => { num.push(c); continue; } };
        total += num.parse::<f64>().ok()? * mul;
        num.clear();
    }
    Some(total)
}

fn child<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}
fn children<'a>(n: Node<'a, 'a>, name: &'a str) -> impl Iterator<Item = Node<'a, 'a>> + 'a {
    n.children().filter(move |c| c.is_element() && c.tag_name().name() == name)
}

fn join(base: &url::Url, n: Node) -> Result<url::Url> {
    match child(n, "BaseURL").and_then(|b| b.text()).map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => base.join(t).map_err(|_| NexusError::InvalidUrl(t.into())),
        None => Ok(base.clone()),
    }
}

/// `$Number%05d$` gibi biçimli yer tutucuları doldurur.
fn fill(tpl: &str, rep_id: &str, bandwidth: u64, number: Option<u64>, time: Option<u64>) -> String {
    let mut out = String::new();
    let mut rest = tpl;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let Some(j) = after.find('$') else { out.push_str(&rest[i..]); return out };
        let token = &after[..j];
        rest = &after[j + 1..];
        if token.is_empty() {
            out.push('$');
            continue;
        }
        let (name, fmt) = token.split_once('%').map(|(a, b)| (a, Some(b))).unwrap_or((token, None));
        let val = match name {
            "RepresentationID" => { out.push_str(rep_id); continue; }
            "Number" => number,
            "Time" => time,
            "Bandwidth" => Some(bandwidth),
            _ => { out.push('$'); out.push_str(token); out.push('$'); continue; }
        };
        let v = val.unwrap_or(0);
        let width = fmt.and_then(|f| f.trim_start_matches('0').trim_end_matches('d').parse::<usize>().ok()).unwrap_or(0);
        out.push_str(&format!("{v:0width$}"));
    }
    out.push_str(rest);
    out
}

/// AdaptationSet ve Representation düzeyindeki SegmentTemplate özniteliklerini birleştirir (temsil önceliklidir).
fn template_attr<'a>(rep: Node<'a, 'a>, aset: Node<'a, 'a>, period: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    [rep, aset, period].into_iter().filter_map(|n| child(n, "SegmentTemplate")).find_map(|t| t.attribute(name))
}
fn template_node<'a>(rep: Node<'a, 'a>, aset: Node<'a, 'a>, period: Node<'a, 'a>) -> Option<Node<'a, 'a>> {
    [rep, aset, period].into_iter().find_map(|n| child(n, "SegmentTemplate"))
}

fn has_drm(n: Node) -> bool {
    children(n, "ContentProtection").next().is_some()
}

fn segments_for(rep: Node, aset: Node, period: Node, base: &url::Url, period_secs: Option<f64>) -> Result<(Option<String>, Vec<String>)> {
    let rep_id = rep.attribute("id").unwrap_or("");
    let bw: u64 = rep.attribute("bandwidth").and_then(|b| b.parse().ok()).unwrap_or(0);
    let abs = |u: &str| base.join(u).map(|x| x.to_string()).map_err(|_| NexusError::InvalidUrl(u.into()));

    // 1) SegmentTemplate
    if let Some(media) = template_attr(rep, aset, period, "media") {
        let init = template_attr(rep, aset, period, "initialization").map(|i| abs(&fill(i, rep_id, bw, None, None))).transpose()?;
        let start: u64 = template_attr(rep, aset, period, "startNumber").and_then(|v| v.parse().ok()).unwrap_or(1);
        let timescale: f64 = template_attr(rep, aset, period, "timescale").and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let timeline = template_node(rep, aset, period).and_then(|t| child(t, "SegmentTimeline"));
        let mut segs = Vec::new();
        if let Some(tl) = timeline {
            let mut t: u64 = 0;
            let mut number = start;
            for s in children(tl, "S") {
                if let Some(v) = s.attribute("t").and_then(|v| v.parse().ok()) {
                    t = v;
                }
                let d: u64 = s.attribute("d").and_then(|v| v.parse().ok()).ok_or_else(|| err("DASH: SegmentTimeline süresi eksik."))?;
                let r: i64 = s.attribute("r").and_then(|v| v.parse().ok()).unwrap_or(0);
                if r < 0 {
                    return Err(err("DASH: sonu belirsiz parça tekrarı (r=-1) desteklenmiyor."));
                }
                for _ in 0..=r {
                    segs.push(abs(&fill(media, rep_id, bw, Some(number), Some(t)))?);
                    t += d;
                    number += 1;
                }
            }
        } else {
            let dur: f64 = template_attr(rep, aset, period, "duration").and_then(|v| v.parse().ok()).ok_or_else(|| err("DASH: parça süresi belirtilmemiş."))?;
            let total = period_secs.ok_or_else(|| err("DASH: sunum süresi bilinmiyor."))?;
            let count = (total / (dur / timescale)).ceil().max(1.0) as u64;
            if count > 100_000 {
                return Err(err("DASH: parça sayısı makul değil."));
            }
            for k in 0..count {
                segs.push(abs(&fill(media, rep_id, bw, Some(start + k), None))?);
            }
        }
        return Ok((init, segs));
    }
    // 2) SegmentList
    if let Some(list) = [rep, aset].into_iter().find_map(|n| child(n, "SegmentList")) {
        if children(list, "SegmentURL").any(|s| s.attribute("mediaRange").is_some()) {
            return Err(err("DASH: bayt aralıklı SegmentList henüz desteklenmiyor."));
        }
        let init = child(list, "Initialization").and_then(|i| i.attribute("sourceURL")).map(abs).transpose()?;
        let segs = children(list, "SegmentURL").filter_map(|s| s.attribute("media")).map(abs).collect::<Result<Vec<_>>>()?;
        return Ok((init, segs));
    }
    // 3) Tek dosya (SegmentBase ya da yalnızca BaseURL): dosyanın tamamı indirilir.
    Ok((None, vec![base.to_string()]))
}

pub fn parse_mpd(text: &str, mpd_url: &url::Url) -> Result<Plan> {
    let doc = Document::parse(text).map_err(|_| err("Geçerli bir DASH (MPD) dosyası değil."))?;
    let mpd = doc.root_element();
    if mpd.tag_name().name() != "MPD" {
        return Err(err("Geçerli bir DASH (MPD) dosyası değil."));
    }
    if mpd.attribute("type") == Some("dynamic") {
        return Err(err("Canlı DASH yayınları desteklenmez."));
    }
    let periods: Vec<Node> = children(mpd, "Period").collect();
    if periods.len() != 1 {
        return Err(err("Birden çok bölümlü (Period) DASH sunumları henüz desteklenmiyor."));
    }
    let period = periods[0];
    let period_secs = period.attribute("duration").or(mpd.attribute("mediaPresentationDuration")).and_then(iso_duration);
    let base = join(&join(mpd_url, mpd)?, period)?;

    let mut best: [Option<Track>; 2] = [None, None];
    for aset in children(period, "AdaptationSet") {
        let aset_base = join(&base, aset)?;
        for rep in children(aset, "Representation") {
            let mime = rep.attribute("mimeType").or(aset.attribute("mimeType")).unwrap_or("").to_string();
            let ctype = aset.attribute("contentType").unwrap_or("");
            let kind = if mime.starts_with("video/") || ctype == "video" {
                "video"
            } else if mime.starts_with("audio/") || ctype == "audio" {
                "audio"
            } else {
                continue; // altyazı, görsel vb.
            };
            if has_drm(aset) || has_drm(rep) {
                return Err(err("DRM korumalı DASH içerikleri indirilemez."));
            }
            let bandwidth = rep.attribute("bandwidth").and_then(|b| b.parse().ok()).unwrap_or(0);
            let slot = if kind == "video" { 0 } else { 1 };
            if best[slot].as_ref().is_some_and(|b| b.bandwidth >= bandwidth) {
                continue;
            }
            let rep_base = join(&aset_base, rep)?;
            let (init, segments) = segments_for(rep, aset, period, &rep_base, period_secs)?;
            best[slot] = Some(Track {
                kind,
                mime,
                codecs: rep.attribute("codecs").or(aset.attribute("codecs")).map(str::to_string),
                bandwidth,
                height: rep.attribute("height").and_then(|h| h.parse().ok()),
                init,
                segments,
            });
        }
    }
    let [video, audio] = best;
    if video.is_none() && audio.is_none() {
        return Err(err("DASH sunumunda indirilebilir görüntü ya da ses bulunamadı."));
    }
    Ok(Plan { video, audio })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MPD: &str = r#"<?xml version="1.0"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT0H0M9.5S">
 <BaseURL>https://cdn.ornek.com/v/</BaseURL>
 <Period>
  <AdaptationSet contentType="video" mimeType="video/mp4">
   <SegmentTemplate timescale="1000" duration="4000" startNumber="1" initialization="init-$RepresentationID$.m4s" media="chunk-$RepresentationID$-$Number%05d$.m4s"/>
   <Representation id="v0" bandwidth="500000" height="360" codecs="avc1.4d401e"/>
   <Representation id="v1" bandwidth="2000000" height="720" codecs="avc1.64001f"/>
  </AdaptationSet>
  <AdaptationSet contentType="audio" mimeType="audio/mp4">
   <Representation id="a0" bandwidth="128000">
    <SegmentTemplate timescale="48000" initialization="a/init.mp4" media="a/$Time$.m4s">
     <SegmentTimeline><S t="0" d="96000" r="1"/><S d="48000"/></SegmentTimeline>
    </SegmentTemplate>
   </Representation>
  </AdaptationSet>
 </Period>
</MPD>"#;

    #[test]
    fn parses_template_and_timeline() {
        let p = parse_mpd(MPD, &url::Url::parse("https://site.com/izle/manifest.mpd").unwrap()).unwrap();
        let v = p.video.unwrap();
        assert_eq!((v.bandwidth, v.height), (2_000_000, Some(720)));
        assert_eq!(v.init.as_deref(), Some("https://cdn.ornek.com/v/init-v1.m4s"));
        assert_eq!(v.segments, vec![
            "https://cdn.ornek.com/v/chunk-v1-00001.m4s",
            "https://cdn.ornek.com/v/chunk-v1-00002.m4s",
            "https://cdn.ornek.com/v/chunk-v1-00003.m4s",
        ]);
        let a = p.audio.unwrap();
        assert_eq!(a.segments, vec!["https://cdn.ornek.com/v/a/0.m4s", "https://cdn.ornek.com/v/a/96000.m4s", "https://cdn.ornek.com/v/a/192000.m4s"]);
        assert_eq!(a.ext(), "m4a");
    }

    #[test]
    fn rejects_drm_and_live() {
        let base = url::Url::parse("https://x.com/m.mpd").unwrap();
        let drm = MPD.replace("<Representation id=\"v0\"", "<ContentProtection schemeIdUri=\"urn:mpeg:dash:mp4protection:2011\"/><Representation id=\"v0\"");
        assert!(parse_mpd(&drm, &base).unwrap_err().user_message().contains("DRM"));
        let live = MPD.replace("type=\"static\"", "type=\"dynamic\"");
        assert!(parse_mpd(&live, &base).unwrap_err().user_message().contains("Canlı"));
    }

    #[test]
    fn durations_and_templates() {
        assert_eq!(iso_duration("PT1H2M3.5S"), Some(3723.5));
        assert_eq!(iso_duration("P1DT1S"), Some(86401.0));
        assert_eq!(fill("s_$Number%03d$_$$_$Bandwidth$", "r", 9, Some(7), None), "s_007_$_9");
    }
}

// ---------------- indirme ----------------

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use tokio::io::AsyncWriteExt;

use super::hls::{download_parts, get_text};
use super::job::{JobCtx, Outcome};
use crate::models::DownloadStatus;

async fn concat(dir: &Path, range: std::ops::Range<usize>, out: &Path) -> Result<u64> {
    let mut o = tokio::fs::File::create(out).await?;
    let mut n = 0;
    for i in range {
        let mut f = tokio::fs::File::open(dir.join(format!("{i:06}.seg"))).await?;
        n += tokio::io::copy(&mut f, &mut o).await?;
    }
    o.flush().await?;
    Ok(n)
}

async fn place(from: &Path, save_dir: &str, name: &str, policy: &str) -> Result<PathBuf> {
    let target = super::job::resolve_target(Path::new(save_dir), name, policy)?;
    tokio::fs::create_dir_all(save_dir).await?;
    if tokio::fs::rename(from, &target).await.is_err() {
        tokio::fs::copy(from, &target).await?;
        tokio::fs::remove_file(from).await?;
    }
    Ok(target)
}

pub async fn run(ctx: Arc<JobCtx>, id: String) -> Result<Outcome> {
    let mut d = ctx.db.get_download(&id)?;
    ctx.db.set_status(&id, DownloadStatus::Probing, None)?;
    let mpd_url = url::Url::parse(&d.url).map_err(|_| NexusError::InvalidUrl(d.url.clone()))?;
    let text = get_text(&ctx, mpd_url.as_str()).await?;
    let plan = parse_mpd(&text, &mpd_url)?;
    let tracks: Vec<Track> = [plan.video.clone(), plan.audio.clone()].into_iter().flatten().collect();
    let both = tracks.len() == 2;
    let muxable = both && tracks.iter().all(Track::is_mp4);

    let mut urls = Vec::new();
    let mut ranges = Vec::new();
    for t in &tracks {
        let s = urls.len();
        urls.extend(t.urls());
        ranges.push(s..urls.len());
    }
    let ext = if muxable { "mp4" } else { tracks[0].ext() };
    let stem = d.file_name.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(d.file_name.clone());
    d.file_name = format!("{stem}.{ext}");
    d.final_url = Some(mpd_url.to_string());
    d.status = DownloadStatus::Downloading;
    d.resumable = true;
    ctx.db.update_download(&d)?;
    (ctx.on_started)();

    let desc = tracks.iter().map(|t| format!("{} {}{} ({} parça)", t.kind, t.mime, t.height.map(|h| format!(" {h}p")).unwrap_or_default(), t.segments.len())).collect::<Vec<_>>().join(" + ");
    let dir = ctx.cfg.temp_dir.join(format!("{id}.dash"));
    if let Some(stopped) = download_parts(&ctx, &id, &urls, &dir, &format!("DASH: {desc}"), d.connections).await? {
        return Ok(stopped);
    }

    ctx.progress.phase.store(2, Ordering::Release);
    let mut parts = Vec::new();
    for (k, r) in ranges.iter().enumerate() {
        let p = dir.join(format!("track{k}.{}", tracks[k].ext()));
        concat(&dir, r.clone(), &p).await?;
        parts.push(p);
    }
    // MP4 dışı kaplar (WebM vb.): ffmpeg varsa kopyalayarak (yeniden kodlamadan) tek dosyada birleştir.
    let mut ff_merged = false;
    if both && !muxable {
        if let Some(ff_dir) = ctx.tools.find_ffmpeg(&ctx.video) {
            let ext = if tracks.iter().all(|t| t.ext() == "webm") { "webm" } else { "mkv" };
            let out = dir.join(format!("birlesik.{ext}"));
            let ff = ff_dir.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
            let st = super::tools::command(&ff)
                .args(["-y", "-loglevel", "error", "-i"])
                .arg(&parts[0])
                .arg("-i")
                .arg(&parts[1])
                .args(["-map", "0:v:0", "-map", "1:a:0", "-c", "copy"])
                .arg(&out)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .await;
            if matches!(st, Ok(s) if s.success()) && out.is_file() {
                parts[0] = out;
                d.file_name = format!("{stem}.{ext}");
                ff_merged = true;
            } else {
                tracing::warn!("ffmpeg ile birleştirilemedi, ses ayrı dosyaya yazılacak");
            }
        }
    }
    let main_tmp = if muxable {
        let out = dir.join("birlesik.mp4");
        let (v, a, o) = (parts[0].clone(), parts[1].clone(), out.clone());
        tokio::task::spawn_blocking(move || super::mp4mux::mux(&v, &a, &o))
            .await
            .map_err(|e| NexusError::Other(format!("birleştirme görevi: {e}")))??;
        out
    } else {
        parts[0].clone()
    };
    let target = place(&main_tmp, &d.save_dir, &d.file_name, &ctx.cfg.overwrite_policy).await?;
    let mut total = tokio::fs::metadata(&target).await?.len();
    if both && !muxable && !ff_merged {
        // ffmpeg yoksa WebM gibi kaplarda ses ayrı dosyaya yazılır.
        let audio_name = format!("{stem} (ses).{}", tracks[1].ext());
        let at = place(&parts[1], &d.save_dir, &audio_name, &ctx.cfg.overwrite_policy).await?;
        total += tokio::fs::metadata(&at).await?.len();
        ctx.db.add_history(&id, "note", Some(&format!("Ses ayrı dosyaya yazıldı: {}", at.display())), 0)?;
    }
    let _ = tokio::fs::remove_dir_all(&dir).await;
    d.file_name = target.file_name().unwrap().to_string_lossy().into_owned();
    d.total_size = Some(total);
    d.downloaded = total;
    d.status = DownloadStatus::Completed;
    d.completed_at = Some(chrono::Utc::now());
    if ctx.cfg.verify_sha256 {
        d.sha256 = super::job::sha256_file(&target, &ctx.cancel).await.ok();
    }
    ctx.db.update_download(&d)?;
    ctx.db.add_history(&id, "completed", Some(&target.display().to_string()), total)?;
    Ok(Outcome::Completed(d))
}
