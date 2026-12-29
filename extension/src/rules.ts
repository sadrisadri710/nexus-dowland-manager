// Saf (Chrome API'si kullanmayan) karar mantığı: birim testleri bu dosyayı doğrudan çalıştırır.

export interface ExtSettings {
  captureEnabled: boolean;
  videoDetection: boolean;
  showVideoButton: boolean;
  autoDownload: boolean;
  askBeforeDownload: boolean;
  redirectChromeDownloads: boolean;
  notifications: boolean;
  captureExtensions: string[];
  excludedSites: string[];
  forcedSites: string[];
  minSizeKb: number;
  /** Hiç yakalanmayacak uzantılar (uygulamadan gelir). */
  excludedExtensions: string[];
}

/** Masaüstü uygulamasının Ayarlar > Tarayıcı değerleri (tek kaynak). */
export interface AppCapture {
  enabled: boolean;
  extensions: string[];
  excludedExtensions: string[];
  minSizeKb: number;
  ask: boolean;
  excludedSites: string[];
  forcedSites: string[];
}

/** Uygulamanın ayarları eklentininkilerin üzerine yazılır; site listeleri birleştirilir
 *  (eklentide önceden girilmiş kurallar sessizce kaybolmasın). Yakalama ikisinden biri kapatırsa kapalıdır. */
export function mergeAppCapture(s: ExtSettings, a: AppCapture | null | undefined): ExtSettings {
  if (!a) return s;
  const norm = (l: string[]) => l.map((x) => x.trim().toLowerCase().replace(/^\./, "")).filter(Boolean);
  const union = (x: string[], y: string[]) => [...new Set([...norm(x), ...norm(y)])];
  return {
    ...s,
    captureEnabled: s.captureEnabled && a.enabled,
    captureExtensions: norm(a.extensions),
    excludedExtensions: norm(a.excludedExtensions),
    minSizeKb: Math.max(0, Number(a.minSizeKb) || 0),
    autoDownload: !a.ask,
    excludedSites: union(s.excludedSites, a.excludedSites),
    forcedSites: union(s.forcedSites, a.forcedSites),
  };
}

export const DEFAULT_SETTINGS: ExtSettings = {
  captureEnabled: true,
  videoDetection: true,
  showVideoButton: true,
  autoDownload: false,
  askBeforeDownload: false,
  redirectChromeDownloads: true,
  notifications: true,
  captureExtensions: ["zip", "rar", "exe", "msi", "pdf", "mp4", "mkv", "mp3", "iso", "7z", "docx", "xlsx", "pptx", "jpg", "png"],
  excludedSites: [],
  forcedSites: [],
  minSizeKb: 0,
  excludedExtensions: [],
};

/** Yalnızca http/https/ftp/ftps; javascript:, data:, blob:, file: reddedilir. */
export function validUrl(raw: string): URL | null {
  const s = raw.trim();
  if (!s || /\s/.test(s)) return null;
  try {
    const u = new URL(s);
    if (!["http:", "https:", "ftp:", "ftps:"].includes(u.protocol)) return null;
    if (!u.hostname || !u.hostname.includes(".") && u.hostname !== "localhost") return null;
    return u;
  } catch {
    return null;
  }
}

/** Seçili metinden URL çıkarır ("www.ornek.com/a.zip" → https://...). */
export function urlFromSelection(text: string): URL | null {
  const t = text.trim().replace(/^[<("']+|[>)"'.,;]+$/g, "");
  return validUrl(t) ?? (/^[\w-]+(\.[\w-]+)+\//.test(t) ? validUrl(`https://${t}`) : null);
}

export function extensionOf(nameOrUrl: string): string | null {
  let path = nameOrUrl;
  try { path = new URL(nameOrUrl).pathname; } catch { /* dosya adı */ }
  const last = decodeURIComponent(path.split(/[\\/]/).pop() ?? "");
  const i = last.lastIndexOf(".");
  if (i <= 0 || i === last.length - 1) return null;
  const ext = last.slice(i + 1).toLowerCase();
  return ext.length <= 10 ? ext : null;
}

/** "example.com" hem example.com hem alt alan adlarını kapsar; "*.example.com" yalnızca alt alanları. */
export function hostMatches(host: string, pattern: string): boolean {
  const h = host.toLowerCase().replace(/\.$/, "");
  let p = pattern.trim().toLowerCase();
  if (!p) return false;
  p = p.replace(/^https?:\/\//, "").replace(/\/.*$/, "");
  if (p.startsWith("*.")) return h.endsWith(p.slice(1));
  return h === p || h.endsWith(`.${p}`);
}

export interface CaptureInput {
  url: string;
  finalUrl?: string;
  filename?: string;
  mime?: string;
  fileSize?: number; // -1/0 = bilinmiyor
  pageUrl?: string;
}

export type CaptureDecision = { capture: true } | { capture: false; reason: string; waitForName?: boolean };

/** Adı/uzantısı olmayan bağlantılarda (ör. /indir?id=5) sunucunun bildirdiği türden uzantı. */
const MIME_EXT: Record<string, string> = {
  "application/zip": "zip", "application/x-zip-compressed": "zip", "application/x-rar-compressed": "rar", "application/vnd.rar": "rar",
  "application/x-7z-compressed": "7z", "application/gzip": "gz", "application/x-gzip": "gz", "application/x-tar": "tar",
  "application/x-msdownload": "exe", "application/vnd.microsoft.portable-executable": "exe", "application/x-msi": "msi",
  "application/x-ms-installer": "msi", "application/pdf": "pdf", "application/x-iso9660-image": "iso", "application/x-apple-diskimage": "dmg",
  "application/vnd.android.package-archive": "apk", "video/mp4": "mp4", "video/x-matroska": "mkv", "video/webm": "webm",
  "audio/mpeg": "mp3", "audio/flac": "flac", "audio/x-flac": "flac",
};
export function extFromMime(mime: string | undefined | null): string | null {
  if (!mime) return null;
  return MIME_EXT[mime.split(";")[0].trim().toLowerCase()] ?? null;
}

export function shouldCapture(s: ExtSettings, d: CaptureInput): CaptureDecision {
  if (!s.captureEnabled || !s.redirectChromeDownloads) return { capture: false, reason: "yakalama kapalı" };
  const u = validUrl(d.finalUrl || d.url);
  if (!u) return { capture: false, reason: "desteklenmeyen adres (blob/data/file)" };
  const hosts = [u.hostname];
  if (d.pageUrl) { const p = validUrl(d.pageUrl); if (p) hosts.push(p.hostname); }
  if (hosts.some((h) => s.excludedSites.some((p) => hostMatches(h, p)))) return { capture: false, reason: "site hariç tutuldu" };
  const forced = hosts.some((h) => s.forcedSites.some((p) => hostMatches(h, p)));
  if (forced) return { capture: true };
  const ext = extensionOf(d.filename || "") ?? extensionOf(u.href) ?? extFromMime(d.mime);
  if (!ext) return { capture: false, reason: "uzantı yok", waitForName: !d.filename };
  if ((s.excludedExtensions ?? []).includes(ext)) return { capture: false, reason: `uzantı hariç tutuldu (${ext})` };
  if (!s.captureExtensions.includes(ext)) return { capture: false, reason: `uzantı listede değil (${ext})` };
  if (s.minSizeKb > 0 && d.fileSize && d.fileSize > 0 && d.fileSize < s.minSizeKb * 1024) return { capture: false, reason: "dosya çok küçük" };
  return { capture: true };
}

// ---------- medya ----------

export type MediaKind = "file" | "hls" | "dash";

// ---------- video siteleri (uygulamada yt-dlp ile çözülür) ----------

const VIDEO_SITES = ["youtube.com", "youtu.be", "youtube-nocookie.com", "vimeo.com", "dailymotion.com", "dai.ly", "x.com", "twitter.com",
  "instagram.com", "tiktok.com", "facebook.com", "fb.watch", "twitch.tv", "soundcloud.com", "reddit.com", "bilibili.com", "rumble.com",
  "streamable.com", "kick.com", "vk.com", "ok.ru", "bandcamp.com", "mixcloud.com", "ted.com", "nicovideo.jp", "pinterest.com"];

function hostIn(url: string | undefined | null, list: string[]): boolean {
  if (!url) return false;
  try {
    const h = new URL(url).hostname.toLowerCase();
    return list.some((d) => h === d || h.endsWith("." + d));
  } catch { return false; }
}

/** Bilinen bir video sitesi mi? (Sayfa adresi uygulamaya "site" olarak gönderilir.) */
export function isVideoSite(url: string | undefined | null): boolean {
  return hostIn(url, VIDEO_SITES);
}

/** YouTube'un tek bir videoyu oynatan sayfası mı? (ana sayfa, arama vb. değil) */
export function isYouTubeVideoPage(url: string | undefined | null): boolean {
  if (!url) return false;
  try {
    const u = new URL(url);
    const h = u.hostname.toLowerCase();
    if (h === "youtu.be") return u.pathname.length > 1;
    if (!hostIn(url, ["youtube.com", "youtube-nocookie.com"])) return false;
    return (u.pathname === "/watch" && u.searchParams.has("v")) || /^\/(shorts|embed|live)\/[^/]+/.test(u.pathname);
  } catch { return false; }
}

/** youtu.be/ID → youtube.com/watch?v=ID: oturum çerezleri youtube.com'a aittir. */
export function canonicalVideoPage(url: string): string {
  try {
    const u = new URL(url);
    if (u.hostname.toLowerCase() === "youtu.be" && u.pathname.length > 1) {
      const w = new URL("https://www.youtube.com/watch");
      w.searchParams.set("v", u.pathname.slice(1).split("/")[0]);
      const t = u.searchParams.get("t");
      if (t) w.searchParams.set("t", t);
      return w.href;
    }
  } catch { /* olduğu gibi */ }
  return url;
}

/** Video sitelerinin oynatıcı parçaları (ör. googlevideo videoplayback): tek başına
 *  oynatılamayan, süreli adresler. Algılanan medya listesine eklenmez; onun yerine sayfa indirilir. */
export function isStreamFragmentHost(url: string | undefined | null): boolean {
  return hostIn(url, ["googlevideo.com"]);
}

export function mediaKindFrom(contentType: string | undefined, url: string): MediaKind | null {
  const ct = (contentType ?? "").split(";")[0].trim().toLowerCase();
  const ext = extensionOf(url);
  if (ct === "application/vnd.apple.mpegurl" || ct === "application/x-mpegurl" || ext === "m3u8") return "hls";
  if (ct === "application/dash+xml" || ext === "mpd") return "dash";
  if (ct.startsWith("video/") || ct.startsWith("audio/")) {
    // HLS parçaları (.ts) ve DASH parçaları (.m4s) tek başına medya değildir.
    if (ext === "ts" || ext === "m4s" || ct === "video/mp2t") return null;
    return "file";
  }
  if (ext && ["mp4", "webm", "ogg", "ogv", "mkv", "mov", "mp3", "m4a", "oga", "flac", "wav"].includes(ext)) return "file";
  return null;
}

export interface HlsVariant { url: string; bandwidth?: number; resolution?: string; }
export interface HlsInfo { master: boolean; variants: HlsVariant[]; encrypted: boolean; drm: boolean; }

/** HLS oynatma listesini çözümler. DRM (SAMPLE-AES / FairPlay / Widevine) varsa drm=true. */
export function parseM3u8(text: string, base: string): HlsInfo {
  const lines = text.split(/\r?\n/).map((l) => l.trim());
  const info: HlsInfo = { master: false, variants: [], encrypted: false, drm: false };
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    if (l.startsWith("#EXT-X-KEY") || l.startsWith("#EXT-X-SESSION-KEY")) {
      const method = /METHOD=([A-Z0-9-]+)/.exec(l)?.[1];
      if (method && method !== "NONE") info.encrypted = true;
      if (method === "SAMPLE-AES" || method === "SAMPLE-AES-CTR" || /KEYFORMAT="(?!identity)/.test(l)) info.drm = true;
    }
    if (l.startsWith("#EXT-X-STREAM-INF")) {
      info.master = true;
      const next = lines.slice(i + 1).find((x) => x && !x.startsWith("#"));
      if (next) {
        info.variants.push({
          url: new URL(next, base).href,
          bandwidth: Number(/BANDWIDTH=(\d+)/.exec(l)?.[1]) || undefined,
          resolution: /RESOLUTION=(\d+x\d+)/.exec(l)?.[1],
        });
      }
    }
  }
  info.variants.sort((a, b) => (b.bandwidth ?? 0) - (a.bandwidth ?? 0));
  return info;
}

export function formatBytes(n: number | null | undefined): string {
  if (n == null || n < 0) return "Bilinmiyor";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let v = n, i = 0;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return `${v.toLocaleString("tr-TR", { maximumFractionDigits: i ? 1 : 0 })} ${u[i]}`;
}

export interface DashInfo { drm: boolean; representations: { height?: number; bandwidth?: number; mime?: string }[]; }

/** DASH manifestinde ContentProtection varsa içerik DRM'lidir ve desteklenmez. */
export function parseMpd(xml: string): DashInfo {
  const drm = /<(?:\w+:)?ContentProtection\b/i.test(xml);
  const representations = [...xml.matchAll(/<(?:\w+:)?Representation\b([^>]*)>/gi)].map((m) => ({
    height: Number(/\bheight="(\d+)"/.exec(m[1])?.[1]) || undefined,
    bandwidth: Number(/\bbandwidth="(\d+)"/.exec(m[1])?.[1]) || undefined,
    mime: /\bmimeType="([^"]+)"/.exec(m[1])?.[1],
  }));
  return { drm, representations };
}

/** YouTube oynatıcısının verdiği biçimlerden (getPlayerResponse) kalite listesi; IDM gibi anında gösterilir. */
export type PlayerFormat = { height?: number; mimeType?: string; contentLength?: string; bitrate?: number };
export type InstantQuality = { id: string; label: string; size: number | null; ext: string };

export function qualityLabel(h: number): string {
  if (h >= 2160) return `${h}p (4K)`;
  if (h >= 1440) return `${h}p (2K)`;
  if (h >= 1080) return `${h}p (Full HD)`;
  if (h >= 720) return `${h}p (HD)`;
  return `${h}p`;
}

export function qualitiesFromPlayer(formats: PlayerFormat[]): InstantQuality[] {
  const len = (f: PlayerFormat) => Number(f.contentLength) || 0;
  const audio = formats.filter((f) => f.mimeType?.startsWith("audio/"));
  const bestAudio = audio.filter((f) => f.mimeType?.includes("mp4")).sort((a, b) => (b.bitrate ?? 0) - (a.bitrate ?? 0))[0] ?? audio.sort((a, b) => (b.bitrate ?? 0) - (a.bitrate ?? 0))[0];
  const byHeight = new Map<number, { size: number; muxed: boolean; mp4: boolean }>();
  for (const f of formats) {
    if (!f.mimeType?.startsWith("video/") || !f.height) continue;
    // Uygulama H.264'ü (mp4) tercih eder; boyut tahmini de ondan.
    const mp4 = f.mimeType.includes("avc1");
    // Sesli birleşik biçim (ör. 18: 360p avc1+mp4a): ayrı ses eklenmez; uyarlamalı (yalnız görüntü) varsa o tercih edilir.
    const muxed = /mp4a|opus|vorbis/.test(f.mimeType);
    const cur = byHeight.get(f.height);
    const better = !cur || (cur.muxed && !muxed) || (cur.muxed === muxed && mp4 && !cur.mp4);
    if (better) byHeight.set(f.height, { size: len(f), muxed, mp4 });
  }
  const out: InstantQuality[] = [...byHeight.entries()].sort((a, b) => b[0] - a[0]).map(([h, v]) => ({
    id: String(h), label: qualityLabel(h), size: v.size ? v.size + (bestAudio && !v.muxed ? len(bestAudio) : 0) : null, ext: "mp4",
  }));
  if (bestAudio) out.push({ id: "audio", label: "Yalnızca ses (m4a)", size: len(bestAudio) || null, ext: "m4a" });
  return out;
}
