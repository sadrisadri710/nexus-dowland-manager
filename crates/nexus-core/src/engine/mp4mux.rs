//! İki fragmanlı MP4 dosyasını (görüntü + ses, DASH/CMAF) tek bir fragmanlı MP4'te birleştirir.
//!
//! Örnek veriye dokunulmaz: yalnızca kutu (box) yapısı yeniden düzenlenir.
//! - `moov`: görüntünün `mvhd`'si, iki `trak` (iz kimlikleri 1 ve 2), iki `trex` içeren `mvex`.
//! - Fragmanlar (`moof` + `mdat`) zamana göre iç içe yazılır; `mfhd` sıra numaraları ve
//!   `tfhd` iz kimlikleri yeniden yazılır. Kutu boyutları değişmediği için `trun` veri
//!   ofsetleri (moof'a göreli) geçerli kalır.
//! `sidx`, `styp`, `emsg` gibi parça düzeyi kutular atılır (birleşik dosyada anlamsızlaşırlar).

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::error::{NexusError, Result};

fn bad(m: &str) -> NexusError {
    NexusError::Other(format!("MP4 birleştirme hatası: {m}"))
}

#[derive(Debug, Clone)]
struct TopBox {
    kind: [u8; 4],
    offset: u64,
    size: u64,
    header: u64,
}

/// Dosyadaki üst düzey kutuları listeler (içeriklerini okumadan).
fn scan(f: &mut File) -> Result<Vec<TopBox>> {
    let len = f.metadata()?.len();
    let mut out = Vec::new();
    let mut pos = 0u64;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos))?;
        let mut h = [0u8; 8];
        f.read_exact(&mut h)?;
        let mut size = u32::from_be_bytes(h[..4].try_into().unwrap()) as u64;
        let kind: [u8; 4] = h[4..8].try_into().unwrap();
        let mut header = 8;
        if size == 1 {
            let mut l = [0u8; 8];
            f.read_exact(&mut l)?;
            size = u64::from_be_bytes(l);
            header = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < header || pos + size > len {
            return Err(bad("bozuk kutu boyutu"));
        }
        out.push(TopBox { kind, offset: pos, size, header });
        pos += size;
    }
    Ok(out)
}

fn read_box(f: &mut File, b: &TopBox) -> Result<Vec<u8>> {
    if b.size > 64 * 1024 * 1024 {
        return Err(bad("üst bilgi kutusu çok büyük"));
    }
    let mut buf = vec![0u8; b.size as usize];
    f.seek(SeekFrom::Start(b.offset))?;
    f.read_exact(&mut buf)?;
    Ok(buf)
}

/// Bellekteki bir kutunun alt kutuları: (tür, başlangıç, bitiş, başlık uzunluğu).
fn kids(buf: &[u8], start: usize, end: usize) -> Vec<([u8; 4], usize, usize, usize)> {
    let mut out = Vec::new();
    let mut p = start;
    while p + 8 <= end {
        let mut size = u32::from_be_bytes(buf[p..p + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = buf[p + 4..p + 8].try_into().unwrap();
        let mut hdr = 8;
        if size == 1 && p + 16 <= end {
            size = u64::from_be_bytes(buf[p + 8..p + 16].try_into().unwrap()) as usize;
            hdr = 16;
        } else if size == 0 {
            size = end - p;
        }
        if size < hdr || p + size > end {
            break;
        }
        out.push((kind, p, p + size, hdr));
        p += size;
    }
    out
}

const CONTAINERS: &[&[u8; 4]] = &[b"moov", b"trak", b"mdia", b"minf", b"stbl", b"mvex", b"moof", b"traf", b"edts", b"dinf"];

/// Kutu ağacını gezer; her kutu için (tür, içerik başlangıcı, bitiş) ile `f` çağrılır.
fn walk(buf: &mut [u8], start: usize, end: usize, f: &mut dyn FnMut(&[u8; 4], &mut [u8])) {
    for (kind, s, e, hdr) in kids(buf, start, end) {
        f(&kind, &mut buf[s + hdr..e]);
        if CONTAINERS.contains(&&kind) {
            walk(buf, s + hdr, e, f);
        }
    }
}

fn set_u32(b: &mut [u8], at: usize, v: u32) {
    if b.len() >= at + 4 {
        b[at..at + 4].copy_from_slice(&v.to_be_bytes());
    }
}

/// trak/trex/tfhd iz kimliklerini `id` yapar.
fn retrack(buf: &mut [u8], id: u32) {
    let len = buf.len();
    walk(buf, 0, len, &mut |kind, body| match kind {
        b"tkhd" => {
            let at = if body.first() == Some(&1) { 4 + 16 } else { 4 + 8 };
            set_u32(body, at, id);
        }
        b"trex" | b"tfhd" => set_u32(body, 4, id),
        _ => {}
    });
}

fn find_child(buf: &[u8], start: usize, end: usize, kind: &[u8; 4]) -> Option<(usize, usize, usize)> {
    kids(buf, start, end).into_iter().find(|(k, ..)| k == kind).map(|(_, s, e, h)| (s, e, h))
}

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(body.len() + 8);
    v.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
    v.extend_from_slice(kind);
    v.extend_from_slice(body);
    v
}

struct Init {
    ftyp: Option<Vec<u8>>,
    mvhd: Vec<u8>,
    trak: Vec<u8>,
    trex: Vec<u8>,
    mehd: Option<Vec<u8>>,
    timescale: u32,
}

fn parse_init(moov: &[u8], ftyp: Option<Vec<u8>>, id: u32) -> Result<Init> {
    let hdr = if u32::from_be_bytes(moov[..4].try_into().unwrap()) == 1 { 16 } else { 8 };
    let (ms, me, mh) = find_child(moov, hdr, moov.len(), b"mvhd").ok_or_else(|| bad("mvhd yok"))?;
    let mvhd = moov[ms..me].to_vec();
    let traks: Vec<_> = kids(moov, hdr, moov.len()).into_iter().filter(|(k, ..)| k == b"trak").collect();
    if traks.len() != 1 {
        return Err(bad("her dosyada tek iz bekleniyor"));
    }
    let (_, ts, te, _) = traks[0];
    let mut trak = moov[ts..te].to_vec();
    retrack(&mut trak, id);
    // İzin zaman ölçeği: trak/mdia/mdhd
    let mut timescale = 0;
    {
        let mut t = trak.clone();
        let l = t.len();
        walk(&mut t, 8, l, &mut |kind, body| {
            if kind == b"mdhd" {
                let at = if body.first() == Some(&1) { 4 + 16 } else { 4 + 8 };
                if body.len() >= at + 4 {
                    timescale = u32::from_be_bytes(body[at..at + 4].try_into().unwrap());
                }
            }
        });
    }
    let (xs, xe, xh) = find_child(moov, hdr, moov.len(), b"mvex").ok_or_else(|| bad("fragmanlı MP4 değil (mvex yok)"))?;
    let (rs, re, _) = find_child(moov, xs + xh, xe, b"trex").ok_or_else(|| bad("trex yok"))?;
    let mut trex = moov[rs..re].to_vec();
    retrack(&mut trex, id);
    let mehd = find_child(moov, xs + xh, xe, b"mehd").map(|(s, e, _)| moov[s..e].to_vec());
    let _ = mh;
    if timescale == 0 {
        return Err(bad("zaman ölçeği okunamadı"));
    }
    Ok(Init { ftyp, mvhd, trak, trex, mehd, timescale })
}

struct Frag {
    moof: TopBox,
    rest: Vec<TopBox>, // moof'u izleyen mdat(lar)
    time: f64,
    track: u8,
}

fn decode_time(moof: &mut [u8]) -> u64 {
    let mut t = 0;
    let l = moof.len();
    walk(moof, 8, l, &mut |kind, body| {
        if kind == b"tfdt" && body.len() >= 8 {
            t = if body[0] == 1 && body.len() >= 12 { u64::from_be_bytes(body[4..12].try_into().unwrap()) } else { u32::from_be_bytes(body[4..8].try_into().unwrap()) as u64 };
        }
    });
    t
}

struct Source {
    file: File,
    init: Init,
    frags: Vec<Frag>,
}

fn load(path: &Path, id: u32, track: u8) -> Result<Source> {
    let mut file = File::open(path)?;
    let boxes = scan(&mut file)?;
    let ftyp = boxes.iter().find(|b| &b.kind == b"ftyp").map(|b| read_box(&mut file, b)).transpose()?;
    let moov_b = boxes.iter().find(|b| &b.kind == b"moov").ok_or_else(|| bad("moov yok"))?.clone();
    let moov = read_box(&mut file, &moov_b)?;
    let init = parse_init(&moov, ftyp, id)?;
    let mut frags: Vec<Frag> = Vec::new();
    for b in &boxes {
        match &b.kind {
            b"moof" => {
                let mut m = read_box(&mut file, b)?;
                let t = decode_time(&mut m) as f64 / init.timescale as f64;
                frags.push(Frag { moof: b.clone(), rest: vec![], time: t, track });
            }
            b"mdat" => match frags.last_mut() {
                Some(f) => f.rest.push(b.clone()),
                None => return Err(bad("moof olmadan mdat")),
            },
            _ => {}
        }
    }
    if frags.is_empty() {
        return Err(bad("fragman bulunamadı"));
    }
    let _ = &file;
    Ok(Source { file, init, frags })
}

fn copy_range(src: &mut File, b: &TopBox, out: &mut impl Write) -> Result<()> {
    src.seek(SeekFrom::Start(b.offset))?;
    let mut take = src.take(b.size);
    std::io::copy(&mut take, out)?;
    Ok(())
}

/// `video` ve `audio` fragmanlı MP4 dosyalarını `out` dosyasında birleştirir. Yazılan bayt sayısını döner.
pub fn mux(video: &Path, audio: &Path, out_path: &Path) -> Result<u64> {
    let mut v = load(video, 1, 0)?;
    let mut a = load(audio, 2, 1)?;

    // moov: mvhd (next_track_ID = 3) + trak×2 + mvex(mehd?, trex×2)
    let mut mvhd = v.init.mvhd.clone();
    let body_at = if u32::from_be_bytes(mvhd[..4].try_into().unwrap()) == 1 { 16 } else { 8 };
    let next_at = body_at + if mvhd[body_at] == 1 { 4 + 8 + 8 + 4 + 8 } else { 4 + 4 + 4 + 4 + 4 } + 4 + 2 + 10 + 36 + 24;
    set_u32(&mut mvhd, next_at, 3);
    let mut mvex_body = Vec::new();
    if let Some(m) = &v.init.mehd {
        mvex_body.extend_from_slice(m);
    }
    mvex_body.extend_from_slice(&v.init.trex);
    mvex_body.extend_from_slice(&a.init.trex);
    let mut moov_body = mvhd;
    moov_body.extend_from_slice(&v.init.trak);
    moov_body.extend_from_slice(&a.init.trak);
    moov_body.extend_from_slice(&boxed(b"mvex", &mvex_body));
    let moov = boxed(b"moov", &moov_body);

    let mut out = BufWriter::with_capacity(1 << 20, File::create(out_path)?);
    let ftyp = v.init.ftyp.clone().unwrap_or_else(|| boxed(b"ftyp", b"iso6\0\0\0\0iso6mp41"));
    out.write_all(&ftyp)?;
    out.write_all(&moov)?;

    let mut order: Vec<(f64, u8, usize)> = v.frags.iter().enumerate().map(|(i, f)| (f.time, f.track, i)).chain(a.frags.iter().enumerate().map(|(i, f)| (f.time, f.track, i))).collect();
    order.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal).then(x.1.cmp(&y.1)));
    let mut seq = 1u32;
    for (_, track, i) in order {
        let (src, id) = if track == 0 { (&mut v, 1) } else { (&mut a, 2) };
        let f = &src.frags[i];
        let mut moof = read_box(&mut src.file, &f.moof)?;
        let l = moof.len();
        let s = seq;
        walk(&mut moof, f.moof.header as usize, l, &mut |kind, body| match kind {
            b"mfhd" => set_u32(body, 4, s),
            b"tfhd" => set_u32(body, 4, id),
            _ => {}
        });
        seq += 1;
        out.write_all(&moof)?;
        let rest = f.rest.clone();
        for b in &rest {
            copy_range(&mut src.file, b, &mut out)?;
        }
    }
    out.flush()?;
    drop(out);
    Ok(std::fs::metadata(out_path)?.len())
}
