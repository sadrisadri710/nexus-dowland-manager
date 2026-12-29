import { useEffect, useRef, useState } from "react";
import { FolderOpen, Loader2, Play, Clock, Film } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { Modal } from "./Modal";
import { Field } from "./ui";
import { api, type ExternalAdd } from "../lib/api";
import { bytes, fileType } from "../lib/format";
import type { PlaylistInfo, ProbeResult, Queue, Settings, SiteInfo } from "../lib/types";

/** Bilinen video siteleri: adres yapıştırılınca doğrudan yt-dlp ile çözülür. */
const SITE_HOSTS = ["youtube.com", "youtu.be", "youtube-nocookie.com", "vimeo.com", "dailymotion.com", "dai.ly", "x.com", "twitter.com",
  "instagram.com", "tiktok.com", "facebook.com", "fb.watch", "twitch.tv", "soundcloud.com", "reddit.com", "bilibili.com", "rumble.com",
  "streamable.com", "kick.com", "vk.com", "ok.ru", "bandcamp.com", "mixcloud.com", "ted.com", "archive.org", "nicovideo.jp", "pinterest.com"];
export function isSitePage(u: string): boolean {
  try {
    const h = new URL(u).hostname.toLowerCase();
    return SITE_HOSTS.some((d) => h === d || h.endsWith("." + d));
  } catch { return false; }
}
/** Oynatma listesi adresi mi; `pure`: tek bir video seçili değil (yalnız liste). */
export function playlistKind(u: string): "none" | "withVideo" | "pure" {
  try {
    const x = new URL(u);
    const list = x.searchParams.get("list");
    if (x.pathname.includes("/playlist") && list) return "pure";
    if (list) return x.searchParams.get("v") ? "withVideo" : "pure";
  } catch { /* geçersiz */ }
  return "none";
}
const LIST_QUALITIES: [string, string][] = [["best", "En iyi"], ["2160", "2160p (4K)"], ["1440", "1440p"], ["1080", "1080p"], ["720", "720p"], ["480", "480p"], ["360", "360p"], ["audio", "Yalnızca ses"]];

function duration(sec: number | null): string {
  if (!sec) return "—";
  const s = Math.round(sec), h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
  return h ? `${h}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}` : `${m}:${String(r).padStart(2, "0")}`;
}
/** Dil kodunu Türkçe adıyla gösterir ("en" → "İngilizce"); bilinmiyorsa sitenin verdiği ad. */
function langName(code: string, fallback: string): string {
  try {
    const n = new Intl.DisplayNames(["tr"], { type: "language" }).of(code.replace(/-orig$/, ""));
    if (n && n !== code) return n.charAt(0).toLocaleUpperCase("tr") + n.slice(1);
  } catch { /* geçersiz kod */ }
  return fallback || code;
}

function pickQuality(info: SiteInfo, pref: string): string {
  const q = info.qualities;
  if (pref === "audio" && q.some((x) => x.id === "audio")) return "audio";
  const max = parseInt(pref, 10);
  const vids = q.filter((x) => x.height != null);
  if (!isNaN(max)) {
    const fit = vids.find((x) => (x.height ?? 0) <= max);
    if (fit) return fit.id;
  }
  return (vids[0] ?? q[0])?.id ?? "best";
}

export function NewDownloadDialog({ initialUrl, queues, settings, onClose, onAdded, external }: {
  initialUrl: string; queues: Queue[]; settings: Settings; onClose: () => void; onAdded: () => void;
  external?: ExternalAdd | null;
}) {
  const [url, setUrl] = useState(initialUrl);
  // Tarayıcıdan gelen istekte ad/boyut/tür hemen gösterilir; sunucu yoklaması arkada doğrular.
  const browserInfo: ProbeResult | null = external && (external.fileSize || external.mime) ? {
    url: initialUrl, finalUrl: initialUrl, fileName: external.fileName ?? "", totalSize: external.fileSize ?? null, resumable: false,
    mimeType: external.mime ?? null, etag: null, lastModified: null, headers: [],
  } : null;
  const [info, setInfo] = useState<ProbeResult | null>(browserInfo);
  // Tarayıcıdan gelen dosyada yoklama hemen başlar; ilk karede "Range yok" uyarısı görünmesin.
  const [probing, setProbing] = useState(!!external && !external.mediaKind);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [fileName, setFileName] = useState(external?.fileName ?? "");
  // Kullanıcı adı elle değiştirmediyse sunucunun verdiği ad (Content-Disposition) tarayıcının tahmininin yerine geçer.
  const nameEdited = useRef(false);
  const isHls = external?.mediaKind === "hls" || external?.mediaKind === "dash";
  const isDash = external?.mediaKind === "dash";
  const [saveDir, setSaveDir] = useState("");
  const [connections, setConnections] = useState(settings.connection.defaultConnections);
  const [queueId, setQueueId] = useState("main");
  const [sha, setSha] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);
  // Video sitesi (yt-dlp) kipi
  const [siteMode, setSiteMode] = useState(external?.mediaKind === "site" || isSitePage(initialUrl));
  // Eklenti sayfadaki oynatıcıdan kaliteleri getirdiyse pencere yt-dlp'yi beklemeden dolu açılır.
  const instantSite: SiteInfo | null = external?.qualities?.length ? {
    title: external.fileName ?? "", site: "", pageUrl: initialUrl, duration: null, thumbnail: null, uploader: null, fileStem: external.fileName ?? "",
    qualities: external.qualities.map((q) => ({ id: q.id, label: q.label, height: /^\d+$/.test(q.id) ? Number(q.id) : null, size: q.size ?? null, ext: q.ext ?? "mp4" })),
  } : null;
  const [site, setSite] = useState<SiteInfo | null>(instantSite);
  const qualityTouched = useRef(false);
  // Altyazı (isteğe bağlı): "" yok, yoksa "tr" / "tr:auto"
  const [subLang, setSubLang] = useState("");
  const [siteBusy, setSiteBusy] = useState(false);
  const [siteError, setSiteError] = useState<string | null>(null);
  const [toolMsg, setToolMsg] = useState<string | null>(null);
  const [quality, setQuality] = useState(instantSite ? pickQuality(instantSite, settings.videoSites?.defaultQuality ?? "1080") : settings.videoSites?.defaultQuality ?? "best");
  const [forceFile, setForceFile] = useState(false);
  // Oynatma listesi kipi
  const [listMode, setListMode] = useState(playlistKind(initialUrl) === "pure");
  const [list, setList] = useState<PlaylistInfo | null>(null);
  const [listBusy, setListBusy] = useState(false);
  const [listError, setListError] = useState<string | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [listQuality, setListQuality] = useState(settings.videoSites?.defaultQuality ?? "1080");
  useEffect(() => {
    const u = url.trim();
    if (!listMode || playlistKind(u) === "none") return;
    let alive = true;
    setList(null); setListError(null); setListBusy(true);
    api.playlistInfo(u, external?.token)
      .then((p) => { if (alive) { setList(p); setPicked(new Set(p.entries.map((_, i) => i))); } })
      .catch((e) => { if (alive) setListError((e as Error).message); })
      .finally(() => { if (alive) setListBusy(false); });
    return () => { alive = false; };
  }, [url, listMode]);

  useEffect(() => {
    const u = url.trim();
    if (!siteMode || listMode || !/^https?:\/\/\S+/i.test(u)) return;
    // Anında gelen kaliteler aynı adres için gösterilmeye devam eder; tam bilgi arkada tamamlanır.
    const keepInstant = !!instantSite && u === initialUrl.trim();
    setSite(keepInstant ? instantSite : null); setSiteError(null);
    const my = ++seq.current;
    setSiteBusy(true);
    // İlk kullanımda araçlar indirilirken ne yapıldığını göster.
    const poll = setInterval(() => { api.toolBusy().then(setToolMsg).catch(() => {}); }, 1000);
    const t = setTimeout(async () => {
      try {
        const r = await api.siteInfo(u, external?.token);
        if (my === seq.current) {
          setSite(r);
          // Kullanıcı kaliteyi seçtiyse ve yeni listede de varsa seçimini bozma.
          setQuality((cur) => (qualityTouched.current && r.qualities.some((q) => q.id === cur) ? cur : pickQuality(r, settings.videoSites?.defaultQuality ?? "1080")));
          // Tarayıcıdan gelen başlık zaten gösteriliyorsa kullanıcının düzenlemesini ezme.
          setFileName((f) => (external?.fileName && f ? f : r.fileStem));
        }
      } catch (e) {
        // Anında kaliteler varsa indirme yine başlatılabilir (uygulama bilgiyi indirirken yeniden alır).
        if (my === seq.current && !keepInstant) setSiteError((e as Error).message);
      } finally {
        if (my === seq.current) { setSiteBusy(false); setToolMsg(null); }
        clearInterval(poll);
      }
    }, external ? 0 : 500);
    return () => { clearTimeout(t); clearInterval(poll); };
  }, [url, siteMode, listMode]);

  // URL değiştikçe (gecikmeli) sunucudan dosya bilgilerini al.
  useEffect(() => {
    const u = url.trim();
    setInfo(u === initialUrl ? browserInfo : null); setProbeError(null);
    if (isSitePage(u) && !siteMode && !forceFile) { setSiteMode(true); return; }
    if (!/^(https?|ftps?):\/\/\S+/i.test(u) || isHls || siteMode) return;
    const my = ++seq.current;
    setProbing(true);
    const t = setTimeout(async () => {
      try {
        const r = await api.probe(u, external?.token, external?.referrer);
        if (my === seq.current) { setInfo(r); setFileName((f) => (nameEdited.current ? f : r.fileName || f)); }
      } catch (e) {
        if (my === seq.current) setProbeError((e as Error).message);
      } finally {
        if (my === seq.current) setProbing(false);
      }
    }, external && u === initialUrl ? 0 : 400);
    return () => clearTimeout(t);
  }, [url, siteMode]);

  const pick = async () => {
    const d = await open({ directory: true, multiple: false });
    if (typeof d === "string") setSaveDir(d);
  };

  const submit = async (startPaused: boolean) => {
    setBusy(true); setError(null);
    if (listMode && list) {
      try {
        const reqs = list.entries.filter((_, i) => picked.has(i)).map((e) => ({
          url: e.url, fileName: e.fileStem, saveDir: saveDir.trim() || null, connections, queueId, startPaused,
          referrer: null, mediaKind: `site:${listQuality}`,
        }));
        await api.addMany(reqs, external?.token);
        onAdded(); onClose();
      } catch (e) { setError((e as Error).message); } finally { setBusy(false); }
      return;
    }
    try {
      await api.add({
        url: url.trim(), fileName: fileName.trim() || null, saveDir: saveDir.trim() || null,
        connections, queueId, expectedSha256: siteMode ? null : sha.trim() || null, startPaused,
        referrer: external?.referrer ?? null,
        mediaKind: siteMode ? `site:${quality}` : undefined,
      }, external?.token);
      // Altyazı seçildiyse ayrı bir indirme olarak "Video adı.<dil>.srt" iner.
      if (siteMode && subLang) {
        await api.add({
          url: url.trim(), fileName: fileName.trim() || site?.fileStem || null, saveDir: saveDir.trim() || null,
          connections, queueId, expectedSha256: null, startPaused, referrer: null, mediaKind: `site:sub:${subLang}`,
        });
      }
      onAdded(); onClose();
    } catch (e) { setError((e as Error).message); } finally { setBusy(false); }
  };

  // IDM gibi: bilgi gelmeden de başlatılabilir (varsayılan kaliteyle); bilgi gelince kalite seçilebilir.
  const validUrl = listMode ? !!list && picked.size > 0 : /^(https?|ftps?):\/\/\S+/i.test(url.trim()) && (!siteMode || !!site || (siteBusy && !siteError));
  const isWebPage = !!info?.mimeType?.toLowerCase().startsWith("text/html");
  return (
    <Modal title={siteMode ? "Video sitesinden indirme" : external ? (isHls ? `Tarayıcıdan video (${isDash ? "DASH" : "HLS"})` : "Tarayıcıdan indirme") : "Yeni indirme"} onClose={() => { if (external) api.discardPending(external.token); onClose(); }} width={620} footer={<>
      <button className="btn btn-ghost" onClick={() => { if (external) api.discardPending(external.token); onClose(); }}>İptal</button>
      <button className="btn btn-ghost" disabled={!validUrl || busy} onClick={() => submit(true)} title="Listeye ekle, sonra başlat"><Clock size={15} /> Daha sonra</button>
      <button className="btn btn-primary" disabled={!validUrl || busy} onClick={() => submit(false)}>
        {busy ? <Loader2 size={15} className="animate-spin" /> : <Play size={15} />} {listMode ? `${picked.size} videoyu başlat` : "Başlat"}
      </button>
    </>}>
      <Field label="İndirme adresi (URL)">
        <input autoFocus className="field font-mono text-[12px]" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://…" />
      </Field>
      {siteMode && playlistKind(url) !== "none" && <div className="my-2 flex items-center gap-2 text-[12px]">
        {listMode
          ? playlistKind(url) === "withVideo" && <button className="btn btn-ghost text-[12px]" onClick={() => setListMode(false)}>Yalnız bu videoyu indir</button>
          : <button className="btn btn-ghost text-[12px]" onClick={() => setListMode(true)}><Film size={13} /> Oynatma listesinin tamamını indir…</button>}
      </div>}
      {siteMode && listMode && <>
        {listBusy && <div className="my-2 flex items-center gap-2 text-[12px] muted"><Loader2 size={13} className="animate-spin" /> Liste alınıyor…</div>}
        {listError && <div className="my-2 text-[12px] text-bad">{listError}</div>}
        {list && <div className="my-2 rounded-xl surface-2 p-3 text-[12px]">
          <div className="mb-2 flex items-center justify-between gap-2">
            <div className="min-w-0 truncate font-semibold" title={list.title}>{list.title} · {list.entries.length} video</div>
            <button className="btn btn-ghost text-[12px]" onClick={() => setPicked(picked.size === list.entries.length ? new Set() : new Set(list.entries.map((_, i) => i)))}>
              {picked.size === list.entries.length ? "Hiçbiri" : "Tümü"}
            </button>
          </div>
          <div className="max-h-56 overflow-y-auto pr-1">
            {list.entries.map((e, i) => <label key={i} className="flex cursor-pointer items-center gap-2 py-1">
              <input type="checkbox" checked={picked.has(i)} onChange={() => { const n = new Set(picked); if (n.has(i)) n.delete(i); else n.add(i); setPicked(n); }} />
              <span className="w-6 shrink-0 text-right muted tabular-nums">{i + 1}</span>
              <span className="min-w-0 flex-1 truncate" title={e.title}>{e.title}</span>
              <span className="shrink-0 muted tabular-nums">{duration(e.duration)}</span>
            </label>)}
          </div>
          <div className="mt-2"><Field label="Kalite (her video için; yoksa en yakın düşük kalite)">
            <select className="field" value={listQuality} onChange={(e) => setListQuality(e.target.value)}>
              {LIST_QUALITIES.map(([id, l]) => <option key={id} value={id}>{l}</option>)}
            </select>
          </Field></div>
        </div>}
      </>}
      {siteMode && !listMode && <>
        {siteBusy && !site && <div className="my-2 flex items-center gap-2 text-[12px] muted"><Loader2 size={13} className="animate-spin" /> {toolMsg ?? "Kaliteler alınıyor… Beklemeden Başlat'a basarsanız varsayılan kaliteyle iner."}</div>}
        {siteError && <div className="my-2 text-[12px] text-bad">{siteError}</div>}
        {site && <div className="my-2 rounded-xl surface-2 p-3 text-[12px]">
          <div className="flex items-start gap-2"><Film size={16} className="mt-0.5 shrink-0" /><div className="min-w-0">
            <div className="font-semibold truncate" title={site.title}>{site.title}</div>
            <div className="muted">{site.site}{site.uploader ? ` · ${site.uploader}` : ""} · Süre {duration(site.duration)}</div>
          </div></div>
          <div className="mt-2"><Field label="Kalite">
            <select className="field" value={quality} onChange={(e) => { qualityTouched.current = true; setQuality(e.target.value); }}>
              {site.qualities.map((q) => <option key={q.id} value={q.id}>{q.label}{q.size ? ` · ~${bytes(q.size)}` : ""}</option>)}
            </select>
          </Field></div>
          {!!site.subtitles?.length && <div className="mt-2"><Field label="Altyazı (SRT)">
            <select className="field" value={subLang} onChange={(e) => setSubLang(e.target.value)}>
              <option value="">İndirme</option>
              {site.subtitles.map((t) => { const v = `${t.lang}${t.auto ? ":auto" : ""}`; return <option key={v} value={v}>{langName(t.lang, t.name)}{t.auto ? " (otomatik)" : ""}</option>; })}
            </select>
          </Field></div>}
        </div>}
        {!external && <button className="btn btn-ghost mb-2 text-[12px]" onClick={() => { setForceFile(true); setSiteMode(false); setSite(null); setSiteError(null); }}>Doğrudan dosya olarak indir</button>}
      </>}
      {!siteMode && <>
      <div className="my-2 grid grid-cols-3 gap-3 rounded-xl surface-2 p-3 text-[12px]">
        <div><div className="muted">Boyut</div><div className="font-semibold">{info?.totalSize ? bytes(info.totalSize) : probing ? "…" : info ? bytes(info.totalSize) : "—"}</div></div>
        <div><div className="muted">Tür</div><div className="font-semibold">{info ? `${fileType(info.fileName)}${info.mimeType ? ` · ${info.mimeType}` : ""}` : "—"}</div></div>
        <div><div className="muted">Devam ettirme</div><div className="font-semibold">{probing ? "…" : info ? (info.resumable ? <span className="text-ok">Destekleniyor</span> : <span className="text-wait">Desteklenmiyor (tek bağlantı)</span>) : "—"}</div></div>
      </div>
      {isHls && <div className="mb-2 text-[12px] muted">Akış parçaları indirilip tek dosyada birleştirilecek{isDash ? " (en yüksek kalitedeki görüntü ve ses)" : ""}. Toplam boyut indirme sırasında tahmin edilir.</div>}
      {probing && !info && <div className="flex items-center gap-2 text-[12px] muted"><Loader2 size={13} className="animate-spin" /> Dosya bilgileri alınıyor…</div>}
      {probeError && <div className="text-[12px] text-wait">Bilgi alınamadı: {probeError}. Yine de eklenebilir.</div>}
      {isWebPage && <div className="my-1 flex items-center gap-2 text-[12px]"><span className="muted">Bu adres bir web sayfası.</span>
        <button className="btn btn-ghost text-[12px]" onClick={() => setSiteMode(true)}><Film size={13} /> Sayfadaki videoyu bul</button></div>}
      </>}
      {!listMode && <Field label="Dosya adı"><input className="field" value={fileName} onChange={(e) => { nameEdited.current = true; setFileName(e.target.value); }} placeholder="Sunucudan alınacak" /></Field>}
      <Field label="Kaydedilecek klasör" hint={settings.download.useCategoryFolders ? "Boş bırakılırsa dosya türüne göre kategori klasörü seçilir." : undefined}>
        <div className="flex gap-2">
          <input className="field" value={saveDir} onChange={(e) => setSaveDir(e.target.value)} placeholder="Otomatik" />
          <button className="btn btn-ghost" onClick={pick}><FolderOpen size={15} /></button>
        </div>
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Bağlantı sayısı" hint={info && !probing && !info.resumable ? "Sunucu Range desteklemediği için 1 bağlantı kullanılacak." : undefined}>
          <select className="field" value={connections} onChange={(e) => setConnections(+e.target.value)}>
            {[1, 2, 4, 8, 16, 32].map((n) => <option key={n} value={n}>{n}</option>)}
          </select>
        </Field>
        <Field label="Kuyruk">
          <select className="field" value={queueId} onChange={(e) => setQueueId(e.target.value)}>
            {queues.map((q) => <option key={q.id} value={q.id}>{q.name}</option>)}
          </select>
        </Field>
      </div>
      {!siteMode && <Field label="Beklenen SHA-256 (isteğe bağlı)"><input className="field font-mono text-[11px]" value={sha} onChange={(e) => setSha(e.target.value)} placeholder="Doğrulama için" /></Field>}
      {error && <div className="mt-2 text-[13px] text-bad">{error}</div>}
    </Modal>
  );
}
