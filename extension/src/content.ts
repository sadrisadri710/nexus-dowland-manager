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
  if (items.length) send({ type: "page-media", items }).catch(() => {});
}

/** Eklenti yenilenince bu (eski) betiğin bağlantısı kopar; sendMessage o zaman eşzamanlı hata fırlatır.
 *  Hata yakalanır ve kullanıcıya sayfayı yenilemesi söylenir; düğme sessizce ölmez. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function send(msg: unknown): Promise<any> {
  try {
    return chrome.runtime.sendMessage(msg);
  } catch {
    return Promise.reject(new Error("Eklenti güncellendi. Sayfayı yenileyin."));
  }
}
// Eklenti güncellenip bu betik yeniden yüklendiyse eskisinin düğmesini kaldır.
document.getElementById("nexus-dm-root")?.remove();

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
.btn { position: fixed; left: 20px; top: 20px; cursor: grab; z-index: 2147483647; display: flex; align-items: center; gap: 8px;
  padding: 10px 14px 10px 10px; border-radius: 14px; border: 1px solid rgba(34,211,197,.35); cursor: pointer;
  background: rgba(11,22,48,.92); color: #e6ecf8; font: 600 13px "Segoe UI", system-ui, sans-serif;
  box-shadow: 0 12px 32px -10px rgba(0,0,0,.6); backdrop-filter: blur(8px); transition: transform .15s; }
.btn:hover { transform: translateY(-2px); }
.ic { width: 24px; height: 24px; border-radius: 8px; display: grid; place-items: center;
  background: linear-gradient(135deg, #22D3C5, #8B5CF6); color: #061021; }
.cnt { background: #22D3C5; color: #061021; border-radius: 999px; padding: 0 7px; font-size: 11px; }
.cnt:empty { display: none; }
.btn:hover .lbl { color: #ff6b6b; }
.hide { color: #8a9bbf; font-size: 11px; padding: 0 2px 0 4px; }
.hide:hover { color: #e6ecf8; }
.panel { position: fixed; left: 20px; top: 20px; z-index: 2147483647; width: 340px; min-width: 260px; min-height: 150px;
  max-width: min(640px, 90vw); max-height: 85vh; scrollbar-width: thin; scrollbar-color: #2a3d6b #0b1630; color-scheme: dark; overflow: auto; resize: both; box-sizing: border-box;
  background: #0b1630; color: #e6ecf8; border: 1px solid #1a2b52; border-radius: 14px; padding: 10px;
  font: 13px "Segoe UI", system-ui, sans-serif; box-shadow: 0 18px 48px -12px rgba(0,0,0,.7); }
.h { font-weight: 700; padding: 4px 6px 10px; display: flex; justify-content: space-between; gap: 8px; cursor: move; user-select: none; }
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
  if (location.href !== lastHref) { lastHref = location.href; mediaCount = 0; btnManual = null; if (panelOpen) closePanel(); }
  const site = onVideoSitePage();
  const want = (site || mediaCount > 0) && hiddenHere !== location.href && (await buttonsAllowed());
  let btn = host ? root.querySelector<HTMLDivElement>(".btn") : null;
  if (!want) { btn?.remove(); if (panelOpen) closePanel(); return; }
  ensureHost();
  if (!btn) {
    btn = document.createElement("div");
    btn.className = "btn";
    btn.innerHTML = `<span class="ic">${ICON}</span><span class="lbl"></span><span class="cnt"></span><span class="hide" title="Bu sayfada gizle">✕</span>`;
    btn.title = "";
    btn.addEventListener("click", () => {
      if (btnDragged) { btnDragged = false; return; } // sürükleme tıklama sayılmaz
      if (panelOpen) closePanel(); else openPanel();
    });
    makeDraggable(btn, btn, (x, y) => { btnManual = { x, y }; btnDragged = true; if (panelOpen && !panelManual) placePanel(); }, () => { if (btnManual) rememberButton(btnManual.x, btnManual.y); btnManual = null; });
    btn.addEventListener("dblclick", (e) => { e.preventDefault(); resetButton(); });
    btn.querySelector(".hide")!.addEventListener("click", (e) => { e.stopPropagation(); hiddenHere = location.href; btn!.remove(); closePanel(); });
    // Fare düğmeye gelince uygulama video bilgisini hazırlamaya başlasın (her izlenen videoda değil).
    btn.addEventListener("mouseenter", () => { if (onVideoSitePage()) send({ type: "prefetch-page", url: location.href }).catch(() => {}); });
    root.append(btn);
    schedulePlace();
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

// ---------- konumlandırma: düğme videonun köşesine, videonun DIŞINA; ikisi de taşınabilir ----------
let btnManual: { x: number; y: number } | null = null;
let panelManual: { x: number; y: number } | null = null;
let btnDragged = false;
let hiddenHere = "";
const GAP = 6;
const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, Math.max(lo, hi)));

/** Sayfadaki asıl video alanı (YouTube oynatıcısı ya da görünen en büyük video). */
function mainVideo(): DOMRect | null {
  const yt = document.querySelector<HTMLElement>("#movie_player");
  const ytr = yt?.getBoundingClientRect();
  if (ytr && ytr.width > 200 && ytr.height > 120) return ytr;
  let best: DOMRect | null = null;
  for (const v of Array.from(document.querySelectorAll("video"))) {
    const r = v.getBoundingClientRect();
    if (r.width >= 200 && r.height >= 120 && (!best || r.width * r.height > best.width * best.height)) best = r;
  }
  return best;
}

const SITE_KEY = `btnOffset:${location.hostname}`;
let siteOffset: { dx: number; dy: number } | null = null;
chrome.storage.local.get(SITE_KEY).then((v) => { siteOffset = (v[SITE_KEY] as typeof siteOffset) ?? null; schedulePlace(); }).catch(() => {});

/** IDM gibi: düğme videonun DIŞINDA durur. Sıra: sağ üst dış, sağ alt dış, sol üst dış, altta, üstte.
 *  Hiçbiri sığmazsa ekranın sol altı. Tam ekranda gizlenir. Kullanıcı taşıdıysa videoya göre o kaymada durur. */
function placeButton() {
  const btn = root?.querySelector<HTMLElement>(".btn");
  if (!btn) return;
  btn.style.display = document.fullscreenElement ? "none" : "";
  if (document.fullscreenElement) return;
  const bw = btn.offsetWidth || 170, bh = btn.offsetHeight || 44;
  const vw = innerWidth, vh = innerHeight;
  const r = mainVideo();
  const onScreen = !!r && r.bottom > 0 && r.top < vh;
  let x = 20, y = vh - bh - 20;
  if (btnManual) {
    ({ x, y } = btnManual);
  } else if (r && onScreen && siteOffset) {
    x = r.left + siteOffset.dx; y = r.top + siteOffset.dy;
  } else if (r && onScreen) {
    const fits = (cx: number, cy: number) =>
      cx >= 4 && cy >= 4 && cx + bw <= vw - 4 && cy + bh <= vh - 4 &&
      (cx + bw <= r.left || cx >= r.right || cy + bh <= r.top || cy >= r.bottom); // videoyla kesişmesin
    const cands: [number, number][] = [
      [r.right + 8, Math.max(r.top, 4)],          // sağ üst dış
      [r.right + 8, r.bottom - bh],               // sağ alt dış
      [r.left - 8 - bw, Math.max(r.top, 4)],      // sol üst dış
      [r.right - bw, r.bottom + GAP],             // altta, sağa yaslı
      [r.right - bw, r.top - GAP - bh],           // üstte, sağa yaslı
    ];
    const hit = cands.find(([cx, cy]) => fits(cx, cy));
    if (hit) [x, y] = hit;
  }
  btn.style.left = `${clamp(x, 4, vw - bw - 4)}px`;
  btn.style.top = `${clamp(y, 4, vh - bh - 4)}px`;
}

/** Kullanıcının bıraktığı yer, videoya göre kayma olarak bu site için hatırlanır. */
function rememberButton(x: number, y: number) {
  const r = mainVideo();
  if (!r) return;
  siteOffset = { dx: Math.round(x - r.left), dy: Math.round(y - r.top) };
  chrome.storage.local.set({ [SITE_KEY]: siteOffset }).catch(() => {});
}
function resetButton() {
  btnManual = null; siteOffset = null;
  chrome.storage.local.remove(SITE_KEY).catch(() => {});
  schedulePlace();
}

/** Pencere düğmenin yanında açılır (altta yer varsa altına, yoksa üstüne); kullanıcı taşıdıysa orada kalır. */
function placePanel() {
  const panel = root?.querySelector<HTMLElement>(".panel");
  const btn = root?.querySelector<HTMLElement>(".btn");
  if (!panel || !btn) return;
  const pw = panel.offsetWidth, ph = panel.offsetHeight;
  const vw = innerWidth, vh = innerHeight;
  let x: number, y: number;
  if (panelManual) {
    ({ x, y } = panelManual);
  } else {
    const b = btn.getBoundingClientRect();
    x = b.left;
    // Videonun üstüne binmesin: sağda yer azsa pencereyi daraltarak sığdır (en az 260 px).
    const v = mainVideo();
    if (v && b.left >= v.right && b.left + pw > vw - 4) {
      const room = vw - 4 - b.left;
      if (room >= 260) panel.style.width = `${room}px`;
    }
    const below = vh - b.bottom - GAP - 4, above = b.top - GAP - 4;
    if (ph <= below || below >= above) { y = b.bottom + GAP; if (ph > below) panel.style.height = `${Math.max(150, below)}px`; }
    else { if (ph > above) panel.style.height = `${Math.max(150, above)}px`; y = b.top - GAP - panel.offsetHeight; }
  }
  panel.style.left = `${clamp(x, 4, vw - panel.offsetWidth - 4)}px`;
  panel.style.top = `${clamp(y, 4, vh - panel.offsetHeight - 4)}px`;
}

let placeQueued = false;
function schedulePlace() {
  if (placeQueued) return;
  placeQueued = true;
  requestAnimationFrame(() => { placeQueued = false; placeButton(); if (panelOpen && !panelManual) placePanel(); });
}
addEventListener("scroll", schedulePlace, { capture: true, passive: true });
addEventListener("resize", schedulePlace, { passive: true });
document.addEventListener("fullscreenchange", schedulePlace);
document.addEventListener("yt-navigate-finish", schedulePlace);
setInterval(schedulePlace, 1000); // oynatıcı boyutu değişirse (sinema modu vb.)

/** Fareyle sürükleme; 4 pikselden az hareket tıklama sayılır. */
function startDrag(e: PointerEvent, el: HTMLElement, onMove: (x: number, y: number) => void, onEnd?: () => void) {
  if (e.button !== 0) return;
  const r = el.getBoundingClientRect();
  const dx = e.clientX - r.left, dy = e.clientY - r.top;
  const sx = e.clientX, sy = e.clientY;
  let moved = false;
  const move = (m: PointerEvent) => {
    if (!moved && Math.hypot(m.clientX - sx, m.clientY - sy) < 5) return;
    moved = true;
    const x = clamp(m.clientX - dx, 4, innerWidth - el.offsetWidth - 4);
    const y = clamp(m.clientY - dy, 4, innerHeight - el.offsetHeight - 4);
    el.style.left = `${x}px`; el.style.top = `${y}px`;
    onMove(x, y);
  };
  const up = () => { removeEventListener("pointermove", move, true); removeEventListener("pointerup", up, true); if (moved) onEnd?.(); };
  addEventListener("pointermove", move, true);
  addEventListener("pointerup", up, true);
  e.preventDefault();
}
function makeDraggable(handle: HTMLElement, el: HTMLElement, onMove: (x: number, y: number) => void, onEnd?: () => void) {
  handle.addEventListener("pointerdown", (e) => { if (!(e.target as Element).closest(".hide")) startDrag(e, el, onMove, onEnd); });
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
  const saved = (await chrome.storage.local.get("panelSize")).panelSize as { w?: number; h?: number } | undefined;
  if (saved?.w && saved?.h) { panel.style.width = `${saved.w}px`; panel.style.height = `${saved.h}px`; }
  root.append(panel);
  panelManual = null;
  placePanel();
  // Kullanıcının verdiği boyut hatırlanır.
  // Yalnız kullanıcı köşeden boyutlandırınca (içerik değişince değil) kaydedilir.
  let resizing = false;
  panel.addEventListener("pointerdown", (e) => {
    const r = panel.getBoundingClientRect();
    resizing = e.clientX > r.right - 18 && e.clientY > r.bottom - 18;
  });
  addEventListener("pointerup", () => {
    if (!resizing || !panel.isConnected) return;
    resizing = false;
    chrome.storage.local.set({ panelSize: { w: panel.offsetWidth, h: panel.offsetHeight } }).catch(() => {});
  }, true);
  // Başlıktan tutup taşınır.
  panel.addEventListener("pointerdown", (e) => {
    const h = (e.target as Element).closest(".h");
    if (!h || (e.target as Element).closest(".x")) return;
    startDrag(e, panel, (x, y) => { panelManual = { x, y }; });
  });
  if (onVideoSitePage()) await renderSite(panel, my);
  else await renderMedia(panel, my, false);
}

/** Algılanan medya listesi (video sitesi sayfasında katlanmış bölüm olarak). */
async function renderMedia(container: HTMLElement, my: number, nested: boolean) {
  const list: MediaItem[] = (await send({ type: "get-media" }).catch(() => [])) ?? [];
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
      const r = await send({ type: "download-media", url: chosen, title, kind: m.kind });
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
    const r = await send({ type: "download-page", url: listUrl, title: "" }).catch((e) => ({ ok: false, error: String(e) }));
    if (!r?.ok) flash(`Hata: ${r?.error ?? "bilinmiyor"}`);
  });
  panel.querySelector(".more.opts")!.addEventListener("click", async () => {
    closePanel();
    // Bilinen kaliteler pencereye taşınır: pencere yt-dlp'yi beklemeden dolu açılır.
    const r = await send({ type: "download-page", url: page, title: instant?.fileStem || title, qualities: instant?.qualities }).catch((e) => ({ ok: false, error: String(e) }));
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
  const r = await send({ type: "site-qualities", url: page }).catch((e) => ({ ok: false, error: String(e) }));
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
      const a = await send({ type: "download-page", url: page, title: r.fileStem || title, quality: q.id }).catch((e) => ({ ok: false, error: String(e) }));
      flash(a?.ok ? "İndirme başladı ✓" : `Hata: ${a?.error ?? "bilinmiyor"}`);
    });
    body.append(row);
  }
  // Altyazılar: katlanmış bölüm; seçilen dil "Video adı.<dil>.srt" olarak iner.
  const subs = (r.subtitles ?? []) as { lang: string; name: string; auto: boolean }[];
  if (subs.length) {
    const sec = document.createElement("div");
    sec.className = "sec";
    let open = false;
    const box = document.createElement("div");
    const label = () => `${open ? "▾" : "▸"} Altyazılar (${subs.length})`;
    sec.textContent = label();
    sec.addEventListener("click", () => {
      open = !open;
      sec.textContent = label();
      box.innerHTML = "";
      if (!open) return;
      for (const t of subs) {
        const row = document.createElement("div");
        row.className = "q";
        row.innerHTML = `<span class="l"></span><span class="s"></span>`;
        row.querySelector(".l")!.textContent = t.name || t.lang;
        row.querySelector(".s")!.textContent = t.auto ? "otomatik · SRT" : "SRT";
        row.addEventListener("click", async () => {
          closePanel();
          flash("Gönderiliyor…");
          const a = await send({ type: "download-page", url: page, title: r.fileStem || title, quality: `sub:${t.lang}${t.auto ? ":auto" : ""}` }).catch((e) => ({ ok: false, error: String(e) }));
          flash(a?.ok ? "Altyazı indiriliyor ✓" : `Hata: ${a?.error ?? "bilinmiyor"}`);
        });
        box.append(row);
      }
    });
    body.append(sec, box);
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
  if (a?.href) send({ type: "bypass-next", url: a.href }).catch(() => {});
}, true);
send({ type: "get-media" }).then((l: MediaItem[]) => { mediaCount = l?.length ?? 0; updateButton(); }).catch(() => {});
void __BUILD_ID__;
