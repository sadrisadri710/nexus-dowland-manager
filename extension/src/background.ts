// Service worker: indirme yakalama, sağ tık menüsü, medya algılama ve masaüstü bağlantısı.

import { NativeClient } from "./native.ts";
import type { AddRequest, HostResponse, StatusResponse, Subtitle } from "./protocol.ts";
import { qualitiesFromPlayer, type InstantQuality, type PlayerFormat, canonicalVideoPage, extensionOf, isYouTubeVideoPage, isStreamFragmentHost, isVideoSite, mediaKindFrom, mergeAppCapture, parseM3u8, parseMpd, shouldCapture, urlFromSelection, validUrl } from "./rules.ts";
import { addMedia, clearMedia, getMedia, loadAppCapture, loadSettings, saveAppCapture, type MediaItem } from "./storage.ts";

declare const __PRODUCT__: string;
declare const __BUILD_ID__: string;
const native = new NativeClient();

/** Diskteki eklenti bu betikten yeniyse (güncelleme sonrası tarayıcı eskiyi çalıştırıyorsa) kendini yenile.
 *  Sonsuz döngüye karşı aynı kimlik için yalnızca bir kez denenir. */
async function reloadIfStale() {
  try {
    const r = await fetch(chrome.runtime.getURL("build.json"), { cache: "no-store" });
    const { id } = (await r.json()) as { id?: string };
    if (!id || id === __BUILD_ID__) return;
    const { reloadedFor } = await chrome.storage.local.get("reloadedFor");
    if (reloadedFor === id || native.busy) return;
    await chrome.storage.local.set({ reloadedFor: id });
    chrome.runtime.reload();
  } catch { /* build.json yoksa (geliştirme) sorun değil */ }
}
void reloadIfStale();
// Tarayıcı açıkken arka plan betiği uzun yaşayabilir: güncellemeyi ara ara ve uygulamaya bağlanınca da denetle.
let lastStaleCheck = Date.now();
function checkStaleSoon() {
  if (Date.now() - lastStaleCheck < 30_000) return;
  lastStaleCheck = Date.now();
  void reloadIfStale();
}
setInterval(checkStaleSoon, 60_000);

// ---------------- yardımcılar ----------------

async function notify(title: string, message: string) {
  const s = await loadSettings();
  if (!s.notifications) return;
  chrome.notifications.create({ type: "basic", iconUrl: "icons/128.png", title, message });
}

/** Oturum gerektiren indirmeler için o adresin çerezleri. Diske yazılmaz, yalnızca uygulamaya iletilir. */
async function cookieHeader(url: string): Promise<string | null> {
  try {
    const list = await chrome.cookies.getAll({ url });
    return list.length ? list.map((c) => `${c.name}=${c.value}`).join("; ") : null;
  } catch { return null; }
}

async function sendToApp(req: Omit<AddRequest, "type" | "cookies" | "userAgent">): Promise<HostResponse> {
  const cookies = await cookieHeader(req.url);
  return native.request({ type: "add", cookies, userAgent: navigator.userAgent, ...req }, 15000);
}

function updateBadge(tabId: number, n: number) {
  chrome.action.setBadgeBackgroundColor({ color: "#22D3C5", tabId }).catch(() => {});
  chrome.action.setBadgeText({ text: n ? String(n) : "", tabId }).catch(() => {});
}

// ---------------- indirme yakalama ----------------

// Uygulamaya aktarılamayan ve Chrome'a geri verilen indirmeler tekrar yakalanmasın.
const passThrough = new Set<string>();
/** Alt tuşuyla tıklanan bağlantılar: kullanıcı bu kez Chrome'un indirmesini istiyor (10 sn geçerli). */
const bypass = new Map<string, number>();
function consumeBypass(...urls: (string | undefined)[]): boolean {
  const now = Date.now();
  for (const [u, t] of bypass) if (now - t > 10_000) bypass.delete(u);
  return urls.some((u) => u != null && bypass.delete(u));
}
const confirmations = new Map<number, (choice: "nexus" | "chrome") => void>();

async function askUser(item: chrome.downloads.DownloadItem): Promise<"nexus" | "chrome"> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => { confirmations.delete(item.id); resolve("chrome"); }, 60_000);
    confirmations.set(item.id, (c) => { clearTimeout(timer); confirmations.delete(item.id); resolve(c); });
    const q = new URLSearchParams({ id: String(item.id), url: item.finalUrl || item.url, name: item.filename || "", size: String(item.totalBytes || item.fileSize || -1) });
    chrome.windows.create({ url: `confirm.html?${q}`, type: "popup", width: 460, height: 300, focused: true });
  });
}

/** Chrome indirmenin adını belirleyince (sunucunun Content-Disposition'ı dahil) döndürür. */
async function waitForFilename(id: number, timeoutMs: number): Promise<string | null> {
  const [cur] = await chrome.downloads.search({ id });
  if (cur?.filename) return cur.filename;
  return new Promise((resolve) => {
    const done = (v: string | null) => { chrome.downloads.onChanged.removeListener(on); clearTimeout(t); resolve(v); };
    const on = (d: chrome.downloads.DownloadDelta) => { if (d.id === id && d.filename?.current) done(d.filename.current); };
    const t = setTimeout(() => done(null), timeoutMs);
    chrome.downloads.onChanged.addListener(on);
  });
}

/** Adresin son yol parçası, anlamlı bir uzantısı varsa (ör. dosya.zip). */
function nameFromUrl(u: string): string | null {
  try {
    const last = decodeURIComponent(new URL(u).pathname.split("/").pop() || "");
    return /\.[a-z0-9]{1,6}$/i.test(last) ? last : null;
  } catch {
    return null;
  }
}

/** Yakalama kararı için ayarlar: uygulamanın Ayarlar > Tarayıcı değerleri esas alınır.
 *  Uygulama kapalıysa ya da yanıt gecikirse son bilinen değerler kullanılır. */
async function captureSettings() {
  const [s, cached] = await Promise.all([loadSettings(), loadAppCapture()]);
  try {
    const r = await native.request({ type: "capture_settings" }, 500);
    if (r.type === "capture_settings") {
      const { id: _id, type: _t, ...app } = r;
      void saveAppCapture(app);
      return mergeAppCapture(s, app);
    }
  } catch { /* son bilinen */ }
  return mergeAppCapture(s, cached);
}

chrome.downloads.onCreated.addListener(async (item) => {
  const url = item.finalUrl || item.url;
  if (passThrough.delete(url) || item.state !== "in_progress") return;
  if (consumeBypass(item.url, item.finalUrl)) return;
  const s = await captureSettings();
  const input = {
    url: item.url, finalUrl: item.finalUrl, filename: item.filename, mime: item.mime,
    fileSize: item.totalBytes > 0 ? item.totalBytes : item.fileSize, pageUrl: item.referrer,
  };
  let decision = shouldCapture(s, input);
  if (!decision.capture && decision.waitForName) {
    // Adı yalnız Content-Disposition'da olan bağlantılar (ör. /indir?id=5): Chrome adı belirleyince
    // yeniden karar ver; yakalanmazsa indirme Chrome'da sürer.
    // Duraklatılmış indirmede Chrome adı belirlemiyor; ad genelde birkaç ms içinde gelir.
    const name = await waitForFilename(item.id, 3000);
    decision = name ? shouldCapture(s, { ...input, filename: name }) : decision;
    if (!decision.capture) return;
    item = { ...item, filename: name ?? item.filename };
  }
  if (!decision.capture) return;

  // Karar verilirken Chrome'un veri indirmesini durdur.
  await chrome.downloads.pause(item.id).catch(() => {});
  // Küçük dosyalar duraklatılamadan bitmiş olabilir: Chrome zaten indirdiyse ikinci kez indirme.
  const [now] = await chrome.downloads.search({ id: item.id });
  if (!now || now.state === "complete") return;
  if (s.askBeforeDownload && (await askUser(item)) === "chrome") {
    await chrome.downloads.resume(item.id).catch(() => {});
    return;
  }
  try {
    // onCreated anında Chrome adı henüz belirlememiş olabilir: duraklatma sonrası güncel ad, yoksa adresin son parçası.
    const full = now.filename || item.filename;
    const name = full ? full.split(/[\\/]/).pop() || null : nameFromUrl(url);
    const size = item.totalBytes > 0 ? item.totalBytes : item.fileSize > 0 ? item.fileSize : null;
    const r = await sendToApp({ url, fileName: name, referrer: item.referrer || null, source: "browser", interactive: !s.autoDownload, fileSize: size, mime: item.mime || null });
    if (r.type === "error") throw new Error(r.message);
    await chrome.downloads.cancel(item.id).catch(() => {});
    await chrome.downloads.erase({ id: item.id }).catch(() => {});
    if (r.type === "added") notify(__PRODUCT__, `İndirme aktarıldı: ${r.fileName}`);
  } catch (e) {
    // Uygulama yoksa veya hata verdiyse indirme Chrome'da devam eder: kullanıcı dosyasını kaybetmez.
    await chrome.downloads.resume(item.id).catch(() => {});
    notify(__PRODUCT__, `Masaüstüne aktarılamadı, Chrome ile indiriliyor. (${(e as Error).message})`);
  }
});

// ---------------- sağ tık menüsü ----------------

const MENU = {
  download: "nexus-download",
  direct: "nexus-direct",
  queue: "nexus-queue",
  later: "nexus-later",
  copy: "nexus-copy",
  selection: "nexus-selection",
  media: "nexus-media",
  page: "nexus-page-video",
} as const;

function buildMenus() {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({ id: MENU.download, title: `${__PRODUCT__} ile indir`, contexts: ["link"] });
    chrome.contextMenus.create({ id: MENU.direct, title: "Bağlantıyı hemen indir", contexts: ["link"] });
    chrome.contextMenus.create({ id: MENU.queue, title: "Bağlantıyı kuyruğa ekle", contexts: ["link"] });
    chrome.contextMenus.create({ id: MENU.later, title: "Bağlantıyı daha sonra indir", contexts: ["link"] });
    chrome.contextMenus.create({ id: MENU.copy, title: "Bağlantı adresini kopyala", contexts: ["link"] });
    chrome.contextMenus.create({ id: MENU.selection, title: "Seçili metni URL olarak indir", contexts: ["selection"] });
    chrome.contextMenus.create({ id: MENU.media, title: `Medyayı ${__PRODUCT__} ile indir`, contexts: ["video", "audio", "image"] });
    chrome.contextMenus.create({ id: MENU.page, title: `Bu sayfadaki videoyu ${__PRODUCT__} ile indir`, contexts: ["page", "video", "audio"] });
  });
}
chrome.runtime.onInstalled.addListener(buildMenus);
// Güncellemeden sonra açık sekmelerdeki eski içerik betiği bağlantısızdır: yenisini ekle (sayfa yenilemeye gerek kalmasın).
chrome.runtime.onInstalled.addListener(async (d) => {
  if (d.reason !== "update") return;
  const tabs = await chrome.tabs.query({ url: ["http://*/*", "https://*/*"] }).catch(() => []);
  for (const t of tabs) {
    if (t.id !== undefined && !t.discarded) chrome.scripting.executeScript({ target: { tabId: t.id }, files: ["content.js"] }).catch(() => {});
  }
});
chrome.runtime.onStartup.addListener(buildMenus);

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const referrer = info.pageUrl ?? tab?.url ?? null;
  let raw: string | undefined;
  if (info.menuItemId === MENU.page) {
    const page = validUrl(info.pageUrl ?? tab?.url ?? "")?.href;
    if (!page) { notify(__PRODUCT__, "Bu sayfanın adresi indirilemez."); return; }
    await sendPage(page, tab?.title);
    return;
  }
  // Video sitelerinde oynatıcıya sağ tıklamak: parçayı değil sayfadaki videoyu indir.
  if (info.menuItemId === MENU.media && isVideoSite(info.pageUrl) && (!info.srcUrl || !/^https?:/i.test(info.srcUrl) || isStreamFragmentHost(info.srcUrl))) {
    await sendPage(info.pageUrl!, tab?.title);
    return;
  }
  if (info.menuItemId === MENU.selection) {
    const u = urlFromSelection(info.selectionText ?? "");
    if (!u) { notify(__PRODUCT__, "Seçili metin geçerli bir indirme adresi değil."); return; }
    raw = u.href;
  } else if (info.menuItemId === MENU.media) {
    raw = info.srcUrl;
  } else {
    raw = info.linkUrl;
  }
  const url = raw ? validUrl(raw)?.href : null;
  if (!url) { notify(__PRODUCT__, "Bu adres indirilemez (blob/data adresleri desteklenmez)."); return; }

  if (info.menuItemId === MENU.copy) {
    if (tab?.id != null) {
      await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: (t: string) => navigator.clipboard.writeText(t), args: [url] }).catch(() => {});
    }
    return;
  }
  const opts: Partial<AddRequest> = { source: "context_menu" };
  if (info.menuItemId === MENU.download || info.menuItemId === MENU.selection || info.menuItemId === MENU.media) opts.interactive = true;
  if (info.menuItemId === MENU.queue) opts.queueId = "main";
  if (info.menuItemId === MENU.later) opts.startPaused = true;
  try {
    const r = await sendToApp({ url, referrer, source: "context_menu", ...opts });
    if (r.type === "error") throw new Error(r.message);
  } catch (e) {
    notify(__PRODUCT__, (e as Error).message);
  }
});

// ---------------- medya algılama ----------------

async function enrich(item: MediaItem): Promise<MediaItem> {
  if (item.kind === "file") {
    // Sayfada bulunan seslerin boyutu bilinmez: küçük arayüz seslerini elemek için sunucuya sor (yalnız başlık).
    if (!item.size && (item.mime?.startsWith("audio/") || /\.(mp3|m4a|aac|ogg|opus|wav|flac)(\?|$)/i.test(item.url))) {
      try {
        const r = await fetch(item.url, { method: "HEAD", credentials: "include" });
        const n = Number(r.headers.get("content-length"));
        if (n > 0) item.size = n;
      } catch { /* boyut bilinmiyorsa listelenir */ }
    }
    return item;
  }
  try {
    const res = await fetch(item.url, { credentials: "include" });
    const text = (await res.text()).slice(0, 2_000_000);
    if (item.kind === "hls") {
      const h = parseM3u8(text, item.url);
      if (h.drm) item.blocked = "DRM korumalı";
      else if (h.encrypted) item.blocked = "Şifreli akış (desteklenmiyor)";
      item.variants = h.variants;
      item.resolution = h.variants[0]?.resolution;
    } else {
      const d = parseMpd(text);
      if (d.drm) item.blocked = "DRM korumalı";
      const best = d.representations.filter((r) => r.height).sort((a, b) => (b.height ?? 0) - (a.height ?? 0))[0];
      if (best?.height) item.resolution = `${best.height}p`;
    }
  } catch { /* bilgi alınamadı, öğe yine listelenir */ }
  return item;
}

async function recordMedia(tabId: number, item: MediaItem) {
  const s = await loadSettings();
  if (!s.videoDetection || tabId < 0) return;
  // Video sitelerinde (YouTube vb.) sayfa kendisi indirilir; ağdan yakalanan parçalar/ses efektleri gürültüdür.
  const tab = await chrome.tabs.get(tabId).catch(() => null);
  if (tab?.url && isVideoSite(tab.url)) return;
  const existing = (await getMedia(tabId)).find((m) => m.url === item.url);
  const full = existing ? item : await enrich(item);
  // Çok küçük sesler (bildirim/arayüz sesleri) listelenmez; boyut sayfadan değil sunucudan öğrenildikten sonra bakılır.
  const audio = full.mime?.startsWith("audio/") || /\.(mp3|m4a|aac|ogg|opus|wav|flac)(\?|$)/i.test(full.url);
  if (full.kind === "file" && audio && full.size && full.size < 200 * 1024) return;
  const list = await addMedia(tabId, full);
  updateBadge(tabId, list.length);
  chrome.tabs.sendMessage(tabId, { type: "media-updated", count: list.length }).catch(() => {});
}

/** Video sayfası açılınca uygulamadan bilgiyi önceden hazırlamasını ister (aynı sayfa için 10 dk'da bir). */
const prefetched = new Map<string, number>();
async function prefetchPage(pageUrl: string) {
  const url = canonicalVideoPage(pageUrl);
  const now = Date.now();
  for (const [k, t] of prefetched) if (now - t > 10 * 60_000) prefetched.delete(k);
  if (prefetched.has(url) || native.state === "not_found") return;
  prefetched.set(url, now);
  try {
    await native.request({ type: "prefetch", url, cookies: await cookieHeader(url) }, 5000);
  } catch {
    prefetched.delete(url); // uygulama kapalıysa sonra yeniden denensin
  }
}

/** YouTube sayfasının oynatıcısından başlık ve biçimleri okur (anında). Video, adresteki videoyla aynı değilse boş döner. */
async function playerQualities(tabId: number, pageUrl: string): Promise<{ title: string; qualities: InstantQuality[]; subtitles: Subtitle[] } | null> {
  const want = new URL(pageUrl).searchParams.get("v") ?? pageUrl.match(/\/shorts\/([\w-]{6,})/)?.[1] ?? null;
  if (!want) return null;
  try {
    const [res] = await chrome.scripting.executeScript({
      target: { tabId },
      world: "MAIN",
      func: () => {
        type Name = { simpleText?: string; runs?: { text?: string }[] };
        type PR = {
          videoDetails?: { videoId?: string; title?: string; isLive?: boolean }; streamingData?: { adaptiveFormats?: unknown[]; formats?: unknown[] };
          captions?: { playerCaptionsTracklistRenderer?: { captionTracks?: { languageCode?: string; kind?: string; name?: Name }[] } };
        };
        const el = document.querySelector("#movie_player") as unknown as { getPlayerResponse?: () => PR } | null;
        const pr = el?.getPlayerResponse?.();
        if (!pr?.videoDetails) return null;
        const fm = [...(pr.streamingData?.adaptiveFormats ?? []), ...(pr.streamingData?.formats ?? [])] as { height?: number; mimeType?: string; contentLength?: string; bitrate?: number }[];
        // Yalnız sayfada gerçekten olan altyazılar (otomatik çeviri seçenekleri değil).
        const tracks = pr.captions?.playerCaptionsTracklistRenderer?.captionTracks ?? [];
        const subs = tracks.filter((t) => t.languageCode).map((t) => ({
          lang: t.languageCode!, auto: t.kind === "asr", name: t.name?.simpleText ?? t.name?.runs?.map((x) => x.text ?? "").join("") ?? t.languageCode!,
        }));
        return { id: pr.videoDetails.videoId, title: pr.videoDetails.title, live: !!pr.videoDetails.isLive, subs, formats: fm.map((f) => ({ height: f.height, mimeType: f.mimeType, contentLength: f.contentLength, bitrate: f.bitrate })) };
      },
    });
    const r = res?.result as { id?: string; title?: string; live?: boolean; formats: PlayerFormat[]; subs?: Subtitle[] } | null;
    if (!r || r.id !== want || r.live) return null;
    const qualities = qualitiesFromPlayer(r.formats);
    const subtitles = (r.subs ?? []).filter((x) => /^[\w-]{1,20}$/.test(x.lang)).slice(0, 40);
    return qualities.length ? { title: r.title ?? "", qualities, subtitles } : null;
  } catch {
    return null;
  }
}

/** Sayfadaki kalite menüsü için bilgiyi uygulamadan alır; hazırlanıyorsa kısa aralıklarla yeniden sorar. */
async function siteQualities(pageUrl: string): Promise<{ ok: boolean; error?: string; qualities?: unknown[]; fileStem?: string; subtitles?: Subtitle[] }> {
  const url = canonicalVideoPage(pageUrl);
  const cookies = await cookieHeader(url);
  const start = Date.now();
  let delay = 250;
  while (Date.now() - start < 120_000) {
    try {
      const r = await native.request({ type: "site_info", url, cookies }, 8000);
      if (r.type === "error") return { ok: false, error: r.message };
      if (r.type === "site_info" && !r.pending) return { ok: true, qualities: r.qualities, fileStem: r.fileStem, subtitles: r.subtitles ?? [] };
    } catch (e) {
      return { ok: false, error: (e as Error).message };
    }
    await new Promise((res) => setTimeout(res, delay));
    delay = Math.min(delay * 1.5, 1000);
  }
  return { ok: false, error: "Video bilgisi 2 dakikada alınamadı." };
}

/** Sayfadaki videoyu (YouTube vb.) uygulamaya gönderir; uygulama kalite sorar. */
async function sendPage(pageUrl: string, title?: string, quality?: string, qualities?: InstantQuality[] | null): Promise<{ ok: boolean; error?: string }> {
  try {
    // Kalite seçildiyse (sayfadaki menüden) pencere açmadan doğrudan indir.
    const r = await sendToApp({ url: canonicalVideoPage(pageUrl), fileName: title?.trim() || null, referrer: null, source: "video", interactive: !quality, mediaKind: quality ? `site:${quality}` : "site", qualities: quality ? null : qualities ?? null });
    if (r.type === "error") throw new Error(r.message);
    return { ok: true };
  } catch (e) {
    notify(__PRODUCT__, (e as Error).message || `${title ?? "Video"} gönderilemedi.`);
    return { ok: false, error: (e as Error).message };
  }
}

chrome.webRequest.onHeadersReceived.addListener(
  (d) => {
    if (d.tabId < 0 || d.statusCode >= 400) return;
    const h = (n: string) => d.responseHeaders?.find((x) => x.name.toLowerCase() === n)?.value;
    const kind = mediaKindFrom(h("content-type"), d.url);
    if (!kind || !validUrl(d.url) || isStreamFragmentHost(d.url)) return;
    // Parçalı oynatıcıların Range istekleri de buraya düşer; toplam boyutu Content-Range'den al.
    const cr = h("content-range");
    const size = cr ? Number(cr.split("/")[1]) || null : Number(h("content-length")) || null;
    recordMedia(d.tabId, { url: d.url, kind, mime: h("content-type"), size, detectedAt: Date.now() });
  },
  { urls: ["http://*/*", "https://*/*"], types: ["media", "xmlhttprequest", "other", "object"] },
  ["responseHeaders"],
);

chrome.tabs.onUpdated.addListener((tabId, change) => {
  // Tam yükleme ya da sayfa içi geçiş (YouTube): önceki sayfanın medyası ve sayacı sıfırlanır.
  if (change.url) {
    clearMedia(tabId);
    updateBadge(tabId, 0);
    chrome.tabs.sendMessage(tabId, { type: "media-updated", count: 0 }).catch(() => {});
  }
});
chrome.tabs.onRemoved.addListener((tabId) => { clearMedia(tabId); });

// ---------------- popup / içerik betiği mesajları ----------------

export type BgMessage =
  | { type: "get-state" }
  | { type: "add-url"; url: string }
  | { type: "open-app" }
  | { type: "get-media"; tabId?: number }
  | { type: "download-media"; url: string; title?: string; kind: string; tabId?: number }
  | { type: "page-media"; items: { url: string; title?: string; resolution?: string; mime?: string }[] }
  | { type: "confirm-choice"; id: number; choice: "nexus" | "chrome" }
  | { type: "reconnect" }
  | { type: "get-build" }
  | { type: "bypass-next"; url: string }
  | { type: "download-page"; url: string; title?: string; quality?: string; qualities?: InstantQuality[] }
  | { type: "site-qualities"; url: string }
  | { type: "prefetch-page"; url: string };

chrome.runtime.onMessage.addListener((msg: BgMessage, sender, reply) => {
  checkStaleSoon();
  (async () => {
    switch (msg.type) {
      case "get-build":
        return { id: __BUILD_ID__ };
      case "get-state": {
        let status: StatusResponse | null = null;
        if (native.state !== "not_found") {
          try { const r = await native.request({ type: "status" }, 3000); if (r.type === "status") status = r; } catch { /* aşağıda durum bilgisi döner */ }
        }
        return { state: native.state, lastError: native.lastError, appVersion: native.appVersion, status, settings: await loadSettings() };
      }
      case "reconnect": return { ok: await native.hello(), state: native.state, lastError: native.lastError };
      case "add-url": {
        const u = validUrl(msg.url);
        if (!u) return { ok: false, error: "Geçerli bir http/https adresi girin." };
        try { const r = await sendToApp({ url: u.href, source: "popup", interactive: true }); return r.type === "error" ? { ok: false, error: r.message } : { ok: true }; }
        catch (e) { return { ok: false, error: (e as Error).message }; }
      }
      case "open-app":
        try { await native.request({ type: "open_app" }); return { ok: true }; } catch (e) { return { ok: false, error: (e as Error).message }; }
      case "bypass-next": {
        bypass.set(msg.url, Date.now());
        return { ok: true };
      }
      case "get-media": {
        const tabId = msg.tabId ?? sender.tab?.id;
        return tabId == null ? [] : getMedia(tabId);
      }
      case "page-media": {
        const tabId = sender.tab?.id;
        if (tabId == null) return { ok: false };
        for (const m of msg.items) {
          const kind = mediaKindFrom(m.mime, m.url) ?? "file";
          await recordMedia(tabId, { url: m.url, kind, title: m.title, resolution: m.resolution, pageUrl: sender.tab?.url, detectedAt: Date.now() });
        }
        return { ok: true };
      }
      case "download-media": {
        const tabId = msg.tabId ?? sender.tab?.id;
        const item = tabId != null ? (await getMedia(tabId)).find((m) => m.url === msg.url) : undefined;
        if (item?.blocked) return { ok: false, error: `${item.blocked}: bu içerik indirilemez.` };
        const ext = item?.kind === "hls" || item?.kind === "dash" ? "mp4" : extensionOf(msg.url) ?? "mp4";
        const safeTitle = msg.title?.replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_").trim().slice(0, 150);
        try {
          const r = await sendToApp({
            url: msg.url, fileName: safeTitle ? `${safeTitle}.${ext}` : null, referrer: sender.tab?.url ?? item?.pageUrl ?? null,
            source: "video", interactive: true, mediaKind: item?.kind ?? "file",
          });
          return r.type === "error" ? { ok: false, error: r.message } : { ok: true };
        } catch (e) { return { ok: false, error: (e as Error).message }; }
      }
      case "download-page": {
        const page = validUrl(msg.url)?.href;
        if (!page) return { ok: false, error: "Geçersiz sayfa adresi." };
        if (msg.quality && !/^(best|audio|\d{2,4}|sub:[\w-]{1,20}(:auto)?)$/.test(msg.quality)) return { ok: false, error: "Geçersiz kalite." };
        return sendPage(page, msg.title, msg.quality, Array.isArray(msg.qualities) ? msg.qualities.slice(0, 20) : null);
      }
      case "site-qualities": {
        const page = validUrl(msg.url)?.href;
        if (!page) return { ok: false, error: "Geçersiz sayfa adresi." };
        // YouTube: kaliteler oynatıcıdan anında; uygulama arka planda hazırlansın (indirme hemen başlasın).
        // Sayfa içi geçişte/reklamda oynatıcı bir an boş olabilir: 300 ms arayla en çok 3 sn dene.
        let instant: Awaited<ReturnType<typeof playerQualities>> = null;
        if (sender.tab?.id !== undefined && isYouTubeVideoPage(page)) {
          for (let i = 0; i < 10 && !instant; i++) {
            instant = await playerQualities(sender.tab.id, page);
            if (!instant) await new Promise((r) => setTimeout(r, 300));
          }
        }
        if (instant) {
          void prefetchPage(page);
          return { ok: true, qualities: instant.qualities, fileStem: instant.title, subtitles: instant.subtitles, instant: true };
        }
        return siteQualities(page);
      }
      case "prefetch-page": {
        const page = validUrl(msg.url)?.href;
        if (page && (await loadSettings()).captureEnabled !== false) void prefetchPage(page);
        return { ok: true };
      }
      case "confirm-choice":
        confirmations.get(msg.id)?.(msg.choice);
        return { ok: true };
    }
  })().then(reply);
  return true; // yanıt eşzamansız
});

// Uzantı yüklendiğinde bağlantıyı dene; başarısızsa popup durumu gösterir.
native.hello();
