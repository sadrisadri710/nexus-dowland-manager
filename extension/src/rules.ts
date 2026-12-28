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

export type CaptureDecision = { capture: true } | { capture: false; reason: string };

export function shouldCapture(s: ExtSettings, d: CaptureInput): CaptureDecision {
  if (!s.captureEnabled || !s.redirectChromeDownloads) return { capture: false, reason: "yakalama kapalı" };
  const u = validUrl(d.finalUrl || d.url);
  if (!u) return { capture: false, reason: "desteklenmeyen adres (blob/data/file)" };
  const hosts = [u.hostname];
  if (d.pageUrl) { const p = validUrl(d.pageUrl); if (p) hosts.push(p.hostname); }
  if (hosts.some((h) => s.excludedSites.some((p) => hostMatches(h, p)))) return { capture: false, reason: "site hariç tutuldu" };
  const forced = hosts.some((h) => s.forcedSites.some((p) => hostMatches(h, p)));
  if (forced) return { capture: true };
  const ext = extensionOf(d.filename || "") ?? extensionOf(u.href);
  if (!ext || !s.captureExtensions.includes(ext)) return { capture: false, reason: `uzantı listede değil (${ext ?? "yok"})` };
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
