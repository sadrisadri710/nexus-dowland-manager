// Sayfadaki <video>/<audio> öğelerini bulur ve özgün bir indirme düğmesi gösterir.
// Arayüz Shadow DOM içinde olduğu için sayfanın stilleri ile çakışmaz.

import type { MediaItem } from "./storage.ts";
import { formatBytes, isVideoSite, isYouTubeVideoPage } from "./rules.ts";


const seen = new Set<string>();

function scan() {
  const items: { url: string; title?: string; resolution?: string; mime?: string }[] = [];
  document.querySelectorAll<HTMLVideoElement | HTMLAudioElement>("video, audio").forEach((el) => {
    const srcs = [el.currentSrc, el.src, ...Array.from(el.querySelectorAll("source")).map((s) => s.src)];
    for (const src of srcs) {
      // blob: adresleri (MSE akışları) doğrudan indirilemez; ağ isteklerinden yakalanır.
      if (!src || !/^https?:/i.test(src) || seen.has(src)) continue;
      seen.add(src);
      const v = el as HTMLVideoElement;
      items.push({
        url: src,
        title: document.title,
        resolution: v.videoWidth ? `${v.videoWidth}×${v.videoHeight}` : undefined,
        mime: el.querySelector<HTMLSourceElement>(`source[src="${CSS.escape(src)}"]`)?.type || undefined,
      });
    }
  });
  if (items.length) chrome.runtime.sendMessage({ type: "page-media", items }).catch(() => {});
}

// ---------- tek yüzer düğme ve pencere (sol alt) ----------
// Video sitelerinde: kaliteler, oynatma listesi, diğer seçenekler (+ varsa sayfadaki diğer medya).
// Diğer sayfalarda: algılanan medya listesi.

declare const __BUILD_ID__: string;

let host: HTMLDivElement | null = null;
let root: ShadowRoot;
let panelOpen = false;
let panelSeq = 0;
let mediaCount = 0;

const CSS_TEXT = `
:host { all: initial; }
.btn { position: fixed; left: 20px; bottom: 20px; z-index: 2147483647; display: flex; align-items: center; gap: 8px;
  padding: 10px 14px 10px 10px; border-radius: 14px; border: 1px solid rgba(34,211,197,.35); cursor: pointer;
  background: rgba(11,22,48,.92); color: #e6ecf8; font: 600 13px "Segoe UI", system-ui, sans-serif;
  box-shadow: 0 12px 32px -10px rgba(0,0,0,.6); backdrop-filter: blur(8px); transition: transform .15s; }
.btn:hover { transform: translateY(-2px); }
.ic { width: 24px; height: 24px; border-radius: 8px; display: grid; place-items: center;
  background: linear-gradient(135deg, #22D3C5, #8B5CF6); color: #061021; }
.cnt { background: #22D3C5; color: #061021; border-radius: 999px; padding: 0 7px; font-size: 11px; }
.cnt:empty { display: none; }
.panel { position: fixed; left: 20px; bottom: 74px; z-index: 2147483647; width: 340px; max-height: 65vh; overflow: auto;
  background: #0b1630; color: #e6ecf8; border: 1px solid #1a2b52; border-radius: 14px; padding: 10px;
  font: 13px "Segoe UI", system-ui, sans-serif; box-shadow: 0 18px 48px -12px rgba(0,0,0,.7); }
.h { font-weight: 700; padding: 4px 6px 10px; display: flex; justify-content: space-between; gap: 8px; }
.h .tt { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.x { cursor: pointer; color: #8a9bbf; }
.it { padding: 8px; border-radius: 10px; background: #0f1d3d; margin-bottom: 6px; }
.t { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.m { color: #8a9bbf; font-size: 11px; margin: 3px 0 6px; word-break: break-all; }
.go { border: 0; border-radius: 8px; padding: 6px 10px; font-weight: 700; cursor: pointer;
  background: linear-gradient(135deg, #22D3C5, #8B5CF6); color: #061021; }
.go[disabled] { opacity: .45; cursor: not-allowed; }
.err { color: #ef4444; font-size: 12px; padding: 4px 6px; }
select { background: #14254b; color: #e6ecf8; border: 1px solid #1a2b52; border-radius: 6px; margin-right: 6px; }
.q { display: flex; justify-content: space-between; align-items: center; gap: 8px; padding: 8px 10px; border-radius: 10px;
  background: #0f1d3d; margin-bottom: 5px; cursor: pointer; }
.q:hover { background: #16294f; }
.q .s { color: #8a9bbf; font-size: 11px; }
.more { color: #8a9bbf; font-size: 12px; padding: 6px 8px; cursor: pointer; text-align: center; }
.more:hover { color: #e6ecf8; }
.wait { color: #8a9bbf; padding: 8px 6px; }
.sec { color: #8a9bbf; font-size: 12px; padding: 8px 6px 4px; cursor: pointer; border-top: 1px solid #1a2b52; margin-top: 6px; }
`;

const ICON = `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v12M6 11l6 6 6-6M5 21h14"/></svg>`;

function kindLabel(m: MediaItem) {
  if (m.kind === "hls") return "HLS akışı (.m3u8)";
  if (m.kind === "dash") return "DASH akışı (.mpd)";
  return (m.mime?.split(";")[0] || m.url.split("?")[0].split(".").pop() || "medya").toUpperCase();
}

async function buttonsAllowed(): Promise<boolean> {
  const { settings } = (await chrome.storage.sync.get("settings")) as { settings?: { showVideoButton?: boolean; videoDetection?: boolean } };
  return !(settings && (settings.showVideoButton === false || settings.videoDetection === false));
}

function ensureHost() {
  if (host) return;
  host = document.createElement("div");
  host.id = "nexus-dm-root";
  root = host.attachShadow({ mode: "closed" });
  const style = document.createElement("style");
  style.textContent = CSS_TEXT;
  root.append(style);
  document.documentElement.append(host);
}

function onVideoSitePage(): boolean {
  const u = location.href;
  if (isYouTubeVideoPage(u)) return true;
  if (/(^|\.)youtube\.com$/i.test(location.hostname)) return false; // ana sayfa, arama…
  return isVideoSite(u) && !!document.querySelector("video");
}

/** Sayfadaki video başlığı (site adı eki olmadan); uygulama dosya adını beklemeden gösterir. */
function videoTitle(): string {
  const og = document.querySelector<HTMLMetaElement>('meta[property="og:title"], meta[name="title"]')?.content;
  const yt = document.querySelector<HTMLElement>("ytd-watch-metadata h1, h1.ytd-watch-metadata")?.innerText;
  const t = (yt || og || document.title || "").trim();
  return t.replace(/\s*[-|–]\s*(YouTube|Vimeo|Dailymotion|Twitch)\s*$/i, "").replace(/^\(\d+\)\s*/, "").trim();
}

/** Düğmeyi duruma göre gösterir/gizler ve etiketini günceller. */
let lastHref = location.href;
async function updateButton() {
  if (location.href !== lastHref) { lastHref = location.href; mediaCount = 0; if (panelOpen) closePanel(); }
  const site = onVideoSitePage();
  const want = (site || mediaCount > 0) && (await buttonsAllowed());
  let btn = host ? root.querySelector<HTMLDivElement>(".btn") : null;
  if (!want) { btn?.remove(); if (panelOpen) closePanel(); return; }
  ensureHost();
  if (!btn) {
    btn = document.createElement("div");
    btn.className = "btn";
    btn.innerHTML = `<span class="ic">${ICON}</span><span class="lbl"></span><span class="cnt"></span>`;
    btn.addEventListener("click", () => (panelOpen ? closePanel() : openPanel()));
    // Fare düğmeye gelince uygulama video bilgisini hazırlamaya başlasın (her izlenen videoda değil).
    btn.addEventListener("mouseenter", () => { if (onVideoSitePage()) chrome.runtime.sendMessage({ type: "prefetch-page", url: location.href }).catch(() => {}); });
    root.append(btn);
  }
  btn.title = site ? "Bu sayfadaki videoyu kalite seçerek indir" : "Algılanan medyayı indir";
  if (!btn.dataset.flash) btn.querySelector(".lbl")!.textContent = site ? "Bu videoyu indir" : "İndir";
  btn.querySelector(".cnt")!.textContent = !site && mediaCount ? String(mediaCount) : "";
}

function flash(text: string) {
  const btn = root?.querySelector<HTMLDivElement>(".btn");
  const lbl = btn?.querySelector(".lbl");
  if (!btn || !lbl) return;
  btn.dataset.flash = "1";
  lbl.textContent = text;
  setTimeout(() => { delete btn.dataset.flash; updateButton(); }, 3000);
}

function closePanel() {
  panelOpen = false;
  panelSeq++;
  root?.querySelector(".panel")?.remove();
}

async function openPanel() {
  panelOpen = true;
  const my = ++panelSeq;
  const panel = document.createElement("div");
  panel.className = "panel";
  root.append(panel);
  if (onVideoSitePage()) await renderSite(panel, my);
  else await renderMedia(panel, my, false);
}

/** Algılanan medya listesi (video sitesi sayfasında katlanmış bölüm olarak). */
async function renderMedia(container: HTMLElement, my: number, nested: boolean) {
  const list: MediaItem[] = (await chrome.runtime.sendMessage({ type: "get-media" }).catch(() => [])) ?? [];
  if (my !== panelSeq) return;
  if (!nested) {
    container.innerHTML = `<div class="h"><span class="tt">Algılanan medya (${list.length})</span><span class="x">✕</span></div>`;
    container.querySelector(".x")!.addEventListener("click", closePanel);
  }
  if (!list.length && !nested) { const w = document.createElement("div"); w.className = "wait"; w.textContent = "Bu sayfada indirilebilir medya bulunamadı."; container.append(w); }
  for (const m of list.slice().reverse()) {
    const div = document.createElement("div");
    div.className = "it";
    const title = m.title || document.title || "Medya";
    div.innerHTML = `<div class="t"></div><div class="m"></div>`;
    div.querySelector(".t")!.textContent = title;
    div.querySelector(".m")!.textContent = [kindLabel(m), m.resolution, m.size ? formatBytes(m.size) : null, m.blocked].filter(Boolean).join(" · ");
    let chosen = m.url;
    if (m.variants?.length) {
      const sel = document.createElement("select");
      for (const v of m.variants) {
        const o = document.createElement("option");
        o.value = v.url;
        o.textContent = v.resolution ?? (v.bandwidth ? `${Math.round(v.bandwidth / 1000)} kbps` : "varsayılan");
        sel.append(o);
      }
      chosen = m.variants[0].url;
      sel.addEventListener("change", () => (chosen = sel.value));
      div.append(sel);
    }
    const b = document.createElement("button");
    b.className = "go";
    b.textContent = m.blocked ? "İndirilemez" : "İndir";
    b.disabled = !!m.blocked;
    b.addEventListener("click", async () => {
      b.disabled = true; b.textContent = "Gönderiliyor…";
      const r = await chrome.runtime.sendMessage({ type: "download-media", url: chosen, title, kind: m.kind });
      b.textContent = r?.ok ? "Gönderildi ✓" : "Hata";
      if (!r?.ok) { const e = document.createElement("div"); e.className = "err"; e.textContent = r?.error ?? "Bilinmeyen hata"; div.append(e); b.disabled = false; }
    });
    div.append(b);
    container.append(div);
  }
}

// IDM gibi: kaliteler sayfada listelenir, seçilen kalite pencere açmadan iner.
type Quality = { id: string; label: string; size?: number | null };
async function renderSite(panel: HTMLElement, my: number) {
  const page = location.href;
  const title = videoTitle();
  const listId = new URL(page).searchParams.get("list");
  panel.innerHTML = `<div class="h"><span class="tt"></span><span class="x">✕</span></div><div class="body"><div class="wait">Kaliteler hazırlanıyor…</div></div>${listId ? `<div class="more list">Oynatma listesinin tamamı (Nexus'ta seç)…</div>` : ""}<div class="more opts">Diğer seçenekler (Nexus'ta aç)…</div><div class="other"></div>`;
  panel.querySelector(".tt")!.textContent = title || "Bu video";
  panel.querySelector(".x")!.addEventListener("click", closePanel);
  let instant: { qualities: Quality[]; fileStem?: string } | null = null;
  panel.querySelector(".more.list")?.addEventListener("click", async () => {
    closePanel();
    const listUrl = `https://www.youtube.com/playlist?list=${encodeURIComponent(listId!)}`;
    const r = await chrome.runtime.sendMessage({ type: "download-page", url: listUrl, title: "" }).catch((e) => ({ ok: false, error: String(e) }));
    if (!r?.ok) flash(`Hata: ${r?.error ?? "bilinmiyor"}`);
  });
  panel.querySelector(".more.opts")!.addEventListener("click", async () => {
    closePanel();
    // Bilinen kaliteler pencereye taşınır: pencere yt-dlp'yi beklemeden dolu açılır.
    const r = await chrome.runtime.sendMessage({ type: "download-page", url: page, title: instant?.fileStem || title, qualities: instant?.qualities }).catch((e) => ({ ok: false, error: String(e) }));
    if (!r?.ok) flash(`Hata: ${r?.error ?? "bilinmiyor"}`);
  });
  // Sayfadaki diğer medya (varsa) katlanmış bölüm olarak.
  if (mediaCount > 0) {
    const other = panel.querySelector<HTMLElement>(".other")!;
    const sec = document.createElement("div");
    sec.className = "sec";
    sec.textContent = `▸ Sayfadaki diğer medya (${mediaCount})`;
    let open = false;
    const box = document.createElement("div");
    sec.addEventListener("click", async () => {
      open = !open;
      sec.textContent = `${open ? "▾" : "▸"} Sayfadaki diğer medya (${mediaCount})`;
      box.innerHTML = "";
      if (open) await renderMedia(box, panelSeq, true);
    });
    other.append(sec, box);
  }
  const body = panel.querySelector(".body")!;
  const r = await chrome.runtime.sendMessage({ type: "site-qualities", url: page }).catch((e) => ({ ok: false, error: String(e) }));
  if (my !== panelSeq) return;
  if (r === undefined || r === null) {
    // Eski arka plan betiği bu isteği bilmiyor: eklenti güncellendi ama tarayıcı yenilemedi.
    body.innerHTML = `<div class="err">Eklenti güncellendi. Araç çubuğundaki Nexus simgesine bir kez tıklayın, sonra sayfayı yenileyin.</div>`;
    return;
  }
  if (!r.ok) { body.innerHTML = `<div class="err"></div>`; body.querySelector(".err")!.textContent = r.error ?? "Bilgi alınamadı."; return; }
  instant = { qualities: r.qualities, fileStem: r.fileStem };
  body.innerHTML = "";
  for (const q of r.qualities as Quality[]) {
    const row = document.createElement("div");
    row.className = "q";
    row.innerHTML = `<span class="l"></span><span class="s"></span>`;
    row.querySelector(".l")!.textContent = q.label;
    row.querySelector(".s")!.textContent = q.size ? `~${formatBytes(q.size)}` : "";
    row.addEventListener("click", async () => {
      closePanel();
      flash("Gönderiliyor…");
      const a = await chrome.runtime.sendMessage({ type: "download-page", url: page, title: r.fileStem || title, quality: q.id }).catch((e) => ({ ok: false, error: String(e) }));
      flash(a?.ok ? "İndirme başladı ✓" : `Hata: ${a?.error ?? "bilinmiyor"}`);
    });
    body.append(row);
  }
}

// Tek sayfa uygulamalarında (YouTube) adres yeniden yüklenmeden değişir.
setInterval(() => { if (location.href !== lastHref) updateButton(); }, 1000);
document.addEventListener("yt-navigate-finish", () => updateButton());
updateButton();

chrome.runtime.onMessage.addListener((msg) => {
  if (msg?.type === "media-updated") {
    mediaCount = msg.count ?? 0;
    updateButton();
    if (panelOpen && !onVideoSitePage()) { closePanel(); openPanel(); }
  }
});

scan();
let scanTimer: ReturnType<typeof setTimeout> | undefined;
new MutationObserver(() => { clearTimeout(scanTimer); scanTimer = setTimeout(() => { scan(); updateButton(); }, 500); }).observe(document.documentElement, { childList: true, subtree: true });
document.addEventListener("loadedmetadata", scan, true);
// Alt + tıklama: bu bağlantıyı yakalama, Chrome indirsin.
document.addEventListener("click", (e) => {
  if (!e.altKey) return;
  const a = (e.target as Element | null)?.closest?.("a[href]") as HTMLAnchorElement | null;
  if (a?.href) chrome.runtime.sendMessage({ type: "bypass-next", url: a.href }).catch(() => {});
}, true);
chrome.runtime.sendMessage({ type: "get-media" }).then((l: MediaItem[]) => { mediaCount = l?.length ?? 0; updateButton(); }).catch(() => {});
void __BUILD_ID__;
