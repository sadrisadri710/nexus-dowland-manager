import { pushUndo } from "./undo";
// Görsel temalar: arka plan resmi + buzlu cam paneller. Yalnız bu bilgisayarda saklanır
// (tercihler localStorage'da, kullanıcının kendi görseli IndexedDB'de).
import { useSyncExternalStore } from "react";
import { api } from "./api";

export type Rgb = [number, number, number];
export interface WallTheme {
  id: string;
  name: string;
  src: string;
  mode: "dark" | "light";
  /** Okunurluk için en az karartma */
  minDim?: number;
  /** Arka plan açık/parlaksa soluk yazıyı aç */
  brightMuted?: boolean;
  accent: string;
  accent2: string;
  /** Panellerin temel rengi */
  base: Rgb;
}

export const WALL_THEMES: WallTheme[] = [
  { id: "kutup", name: "Kutup ışıkları", src: "/temalar/kutup.jpg", mode: "dark", accent: "#3ff0b0", accent2: "#8b7bff", base: [8, 20, 32] },
  { id: "uzay", name: "Derin uzay", src: "/temalar/uzay.jpg", mode: "dark", accent: "#c79bff", accent2: "#ff6fb5", base: [18, 12, 38] },
  { id: "okyanus", name: "Okyanus", src: "/temalar/okyanus.jpg", mode: "dark", accent: "#4fe3f5", accent2: "#6aa2ff", base: [3, 26, 42] },
  { id: "bogaz", name: "Boğaz'da akşam", src: "/temalar/bogaz.jpg", mode: "dark", accent: "#ffb25e", accent2: "#ff6f91", base: [36, 16, 46] },
  { id: "kiraz", name: "Kiraz çiçeği", src: "/temalar/kiraz.jpg", mode: "light", accent: "#d9577f", accent2: "#7a86d8", base: [255, 250, 250] },
  { id: "neon", name: "Neon şehir", src: "/temalar/neon.jpg", mode: "dark", accent: "#29e7ff", accent2: "#ff3fb4", base: [14, 8, 34] },
  { id: "gece", name: "Gece şehri", src: "/temalar/gece-sehri.svg", mode: "dark", accent: "#ffc86b", accent2: "#8fa2ff", base: [9, 14, 38] },
  { id: "orman", name: "Sisli orman", src: "/temalar/sisli-orman.svg", mode: "light", accent: "#2f6b4f", accent2: "#7c9c88", base: [246, 250, 246] },
  { id: "gunbatimi", name: "Gün batımı denizi", src: "/temalar/gun-batimi.svg", mode: "dark", accent: "#ff9e6e", accent2: "#7cc4ff", base: [10, 36, 58], minDim: 0.3, brightMuted: true },
  { id: "kagit", name: "Kâğıt ve mürekkep", src: "/temalar/kagit.svg", mode: "light", accent: "#c0563b", accent2: "#3f5b9a", base: [255, 252, 245] },
];

export const CUSTOM_ID = "ozel";
const DEFAULT_ALPHA = 0.72;

export interface WallPrefs {
  /** "" = görsel yok (klasik tema) */
  id: string;
  /** Tema başına panel saydamlığı (0,3 – 1; 1 = opak) */
  alpha: Record<string, number>;
  /** Arka plan bulanıklığı (px) ve karartma (0 – 0,8) */
  blur: number;
  dim: number;
  /** Kendi görselinden çıkarılan palet */
  custom?: { mode: "dark" | "light"; accent: string; accent2: string; base: Rgb } | null;
  /** Geçici dönem teması (yılbaşı vb.): bitiş günü geçince önceki temaya dönülür. */
  seasonal?: SeasonalPrefs | null;
  /** Sorulmuş dönem temaları (bir daha sorulmaz). */
  seasonalSeen?: string[];
}

export interface SeasonalPrefs {
  id: string; name: string; ends: string; mode: "dark" | "light"; accent: string; accent2: string; base: Rgb;
  /** Uygulamada hazır süslemeler: santa-hat, snow-cap, snowfall */
  decorations?: string[];
  /** Dönem simgesi (önbellekteki dosya adı ve özeti) */
  icon?: string | null;
  iconSha256?: string | null;
  /** Dönem teması açılmadan önceki tema kimliği */
  prev: string;
}

export const SEASONAL_ID = "donem";
export const DECORATIONS = ["santa-hat", "snow-cap", "snowfall"];

const KEY = "nexus.wallpaper";
const DEFAULTS: WallPrefs = { id: "", alpha: {}, blur: 16, dim: 0.15, custom: null };

function load(): WallPrefs {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "null");
    return v && typeof v === "object" ? { ...DEFAULTS, ...v } : DEFAULTS;
  } catch { return DEFAULTS; }
}

let prefs: WallPrefs = load();
let customUrl: string | null = null;
let seasonalUrl: string | null = null;
/** En son uygulanan dönem simgesi ("" = varsayılan, null = henüz hiç ayarlanmadı) */
let appliedIcon: string | null = null;
const listeners = new Set<() => void>();
const emit = () => { for (const l of listeners) l(); };

export function getWallPrefs(): WallPrefs { return prefs; }
export function setWallPrefs(patch: Partial<WallPrefs>) {
  const before = prefs;
  pushUndo(`tema:${Object.keys(patch).sort().join(",")}:${patch.alpha ? prefs.id : ""}`, () => setWallPrefs(before));
  prefs = { ...prefs, ...patch };
  localStorage.setItem(KEY, JSON.stringify(prefs));
  apply();
  emit();
}
export function useWallPrefs(): WallPrefs {
  return useSyncExternalStore((cb) => { listeners.add(cb); return () => listeners.delete(cb); }, () => prefs);
}
export function alphaOf(id: string): number {
  if (id === SEASONAL_ID && prefs.seasonal) return prefs.alpha[id] ?? (prefs.seasonal.mode === "dark" ? 0.66 : 0.74);
  const t = id === CUSTOM_ID ? null : WALL_THEMES.find((x) => x.id === id);
  const def = t ? (t.mode === "dark" ? 0.66 : 0.74) : prefs.custom ? (prefs.custom.mode === "dark" ? 0.66 : 0.74) : DEFAULT_ALPHA;
  return prefs.alpha[id] ?? def;
}
export function customImageUrl(): string | null { return customUrl; }

/** Etkin görsel temanın kipi (yoksa null): uygulamanın açık/koyu ayarının yerine geçer. */
export function wallMode(): "dark" | "light" | null {
  const t = activeTheme();
  return t ? t.mode : null;
}

function activeTheme(): WallTheme | null {
  if (!prefs.id) return null;
  if (prefs.id === SEASONAL_ID) {
    const s = prefs.seasonal;
    if (!seasonalUrl || !s || seasonalExpired(s)) return null;
    return { id: SEASONAL_ID, name: s.name, src: seasonalUrl, mode: s.mode, accent: s.accent, accent2: s.accent2, base: s.base };
  }
  if (prefs.id === CUSTOM_ID) {
    if (!customUrl || !prefs.custom) return null;
    return { id: CUSTOM_ID, name: "Kendi görselin", src: customUrl, ...prefs.custom };
  }
  return WALL_THEMES.find((t) => t.id === prefs.id) ?? null;
}

const rgba = (c: Rgb, a: number) => `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${a})`;

/** Seçili temayı CSS değişkenleriyle sayfaya uygular. */
export function apply() {
  const el = document.documentElement;
  const t = activeTheme();
  const vars = ["--wall-image", "--wall-dim", "--wall-blur", "--surface", "--surface-2", "--border", "--bg", "--surface-solid", "--color-accent", "--color-violet", "--color-accent-strong", "--text", "--muted", "--shell", "--accent-text"];
  const deco = t && t.id === SEASONAL_ID ? (prefs.seasonal?.decorations ?? []).filter((d) => DECORATIONS.includes(d)) : [];
  if (deco.length) el.dataset.deco = deco.join(" "); else delete el.dataset.deco;
  // Dönem simgesi yalnız dönem teması görünürken (pencere, görev çubuğu, tepsi, kısayollar).
  const s = t && t.id === SEASONAL_ID ? prefs.seasonal : null;
  const wantIcon = s?.icon && s.iconSha256 ? `${s.icon}|${s.iconSha256}` : "";
  if (wantIcon !== appliedIcon && (wantIcon || appliedIcon !== null)) {
    appliedIcon = wantIcon;
    if ("__TAURI_INTERNALS__" in window) api.setSeasonalIcon(s?.icon && wantIcon ? s.icon : null, s?.iconSha256 && wantIcon ? s.iconSha256 : null).catch(() => {});
  }
  if (!t) {
    delete el.dataset.wall;
    for (const v of vars) el.style.removeProperty(v);
    return;
  }
  const a = Math.min(1, Math.max(0.15, alphaOf(t.id)));
  const dark = t.mode === "dark";
  el.dataset.wall = "on";
  el.dataset.theme = t.mode;
  el.style.setProperty("--wall-image", `url("${t.src}")`);
  el.style.setProperty("--wall-dim", String(Math.max(dark ? prefs.dim : prefs.dim * 0.5, t.minDim ?? 0)));
  el.style.setProperty("--wall-blur", `${a >= 0.98 ? 0 : prefs.blur}px`);
  el.style.setProperty("--surface", rgba(t.base, a));
  el.style.setProperty("--bg", rgba(t.base, Math.max(0, a - 0.25)));
  el.style.setProperty("--surface-solid", rgba(t.base, Math.max(a, 0.94)));
  el.style.setProperty("--surface-2", dark ? "rgba(255, 255, 255, 0.075)" : "rgba(20, 24, 40, 0.05)");
  el.style.setProperty("--border", dark ? "rgba(255, 255, 255, 0.12)" : "rgba(20, 24, 40, 0.12)");
  el.style.setProperty("--shell", "transparent");
  el.style.setProperty("--color-accent", t.accent);
  el.style.setProperty("--color-accent-strong", t.accent);
  el.style.setProperty("--color-violet", t.accent2);
  // Açık zeminde vurgu rengini yazı için koyulaştır (okunurluk, en az ~4.5:1)
  const [ah, as] = rgbToHsl(parseHex(t.accent));
  el.style.setProperty("--accent-text", dark ? t.accent : hex(hslToRgb([ah, Math.max(as, 0.45), 0.36])));
  // Soluk yazı: panel saydamlaştıkça ya da tema açık tonluysa daha belirgin
  const clear = a < 0.5;
  if (!dark) { el.style.setProperty("--text", clear ? "#10141f" : "#1b2133"); el.style.setProperty("--muted", clear ? "#363d50" : "#555e74"); }
  else { el.style.removeProperty("--text"); el.style.setProperty("--muted", t.brightMuted || clear ? "#c9d2e2" : "#9aa6bb"); }
}

// ---------------- kendi görselin ----------------

const DB = "nexus-tema";
function idb(): Promise<IDBDatabase> {
  return new Promise((res, rej) => {
    const r = indexedDB.open(DB, 1);
    r.onupgradeneeded = () => r.result.createObjectStore("gorsel");
    r.onsuccess = () => res(r.result);
    r.onerror = () => rej(r.error);
  });
}
async function idbPut(v: string | null, key = "ozel") {
  const db = await idb();
  await new Promise<void>((res, rej) => {
    const tx = db.transaction("gorsel", "readwrite");
    if (v === null) tx.objectStore("gorsel").delete(key); else tx.objectStore("gorsel").put(v, key);
    tx.oncomplete = () => res();
    tx.onerror = () => rej(tx.error);
  });
}
async function idbGet(key = "ozel"): Promise<string | null> {
  const db = await idb();
  return new Promise((res) => {
    const r = db.transaction("gorsel").objectStore("gorsel").get(key);
    r.onsuccess = () => res(typeof r.result === "string" ? r.result : null);
    r.onerror = () => res(null);
  });
}

/** Açılışta: kayıtlı görseli yükle ve temayı uygula. Görsel bozuksa/yoksa klasik temaya dönülür. */
export async function initWallpaper() {
  if (prefs.id === CUSTOM_ID) {
    customUrl = await idbGet().catch(() => null);
    if (!customUrl) prefs = { ...prefs, id: "" };
  }
  if (prefs.seasonal) {
    seasonalUrl = await idbGet("donem").catch(() => null);
    if (!seasonalUrl || seasonalExpired(prefs.seasonal)) await endSeasonal();
  }
  apply();
  emit();
  // Uygulama günlerce açık kalabilir: dönem bitişi saatte bir denetlenir.
  setInterval(() => { if (prefs.seasonal && seasonalExpired(prefs.seasonal)) void endSeasonal(); }, 60 * 60 * 1000);
}

// ---------------- dönem temaları ----------------

const today = () => { const d = new Date(); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`; };
export const seasonalExpired = (s: { ends: string }) => today() > s.ends;

/** Bu tema daha önce soruldu mu (ya da şu an açık mı)? */
export function seasonalAsked(id: string): boolean {
  return (prefs.seasonalSeen ?? []).includes(id) || prefs.seasonal?.id === id;
}

export function markSeasonalAsked(id: string) {
  const seen = [...new Set([...(prefs.seasonalSeen ?? []), id])].slice(-20);
  prefs = { ...prefs, seasonalSeen: seen };
  localStorage.setItem(KEY, JSON.stringify(prefs));
  emit();
}

/** Kullanıcı kabul etti: görseli saklar ve temayı dönem sonuna kadar açar. */
export async function startSeasonal(t: { id: string; name: string; ends: string; mode: "dark" | "light"; accent: string; accent2: string; base: Rgb; decorations?: string[]; icon?: string | null; iconSha256?: string | null }, image: string) {
  if (!/^data:image\/(jpeg|png|webp);base64,/.test(image)) throw new Error("Tema görseli geçersiz.");
  await idbPut(image, "donem");
  seasonalUrl = image;
  const prev = prefs.id === SEASONAL_ID ? (prefs.seasonal?.prev ?? "") : prefs.id;
  markSeasonalAsked(t.id);
  setWallPrefs({ id: SEASONAL_ID, seasonal: { id: t.id, name: t.name, ends: t.ends, mode: t.mode, accent: t.accent, accent2: t.accent2, base: t.base, decorations: (t.decorations ?? []).filter((d) => DECORATIONS.includes(d)), icon: t.icon ?? null, iconSha256: t.iconSha256 ?? null, prev } });
}

/** Dönem temasını bitirir; kullanıcı arada başka tema seçmediyse önceki temaya döner. */
export async function endSeasonal() {
  const s = prefs.seasonal;
  await idbPut(null, "donem").catch(() => {});
  seasonalUrl = null;
  appliedIcon = "";
  if ("__TAURI_INTERNALS__" in window) api.setSeasonalIcon(null, null).catch(() => {});
  const back = prefs.id === SEASONAL_ID ? (s?.prev ?? "") : prefs.id;
  const ok = back === CUSTOM_ID ? !!customUrl : back === "" || WALL_THEMES.some((t) => t.id === back);
  prefs = { ...prefs, id: ok ? back : "", seasonal: null };
  localStorage.setItem(KEY, JSON.stringify(prefs));
  apply();
  emit();
}

export function seasonalImageUrl(): string | null { return seasonalUrl; }

const MAX_BYTES = 20 * 1024 * 1024;

/** Kullanıcının seçtiği görseli 2560 px'e küçültüp saklar, paletini çıkarır ve uygular. */
export async function setCustomImage(file: File) {
  if (!/^image\/(jpeg|png|webp)$/.test(file.type)) throw new Error("Yalnız JPG, PNG ya da WebP görsel seçilebilir.");
  if (file.size > MAX_BYTES) throw new Error("Görsel 20 MB'tan büyük olamaz.");
  const img = await loadImage(await readAsDataUrl(file));
  const scale = Math.min(1, 2560 / Math.max(img.naturalWidth, img.naturalHeight));
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(img.naturalWidth * scale));
  c.height = Math.max(1, Math.round(img.naturalHeight * scale));
  c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
  const data = c.toDataURL("image/jpeg", 0.86);
  const palette = paletteFrom(c);
  await idbPut(data);
  customUrl = data;
  setWallPrefs({ id: CUSTOM_ID, custom: palette });
}

export async function removeCustomImage() {
  await idbPut(null).catch(() => {});
  customUrl = null;
  setWallPrefs({ id: prefs.id === CUSTOM_ID ? "" : prefs.id, custom: null });
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result));
    r.onerror = () => rej(new Error("Görsel okunamadı."));
    r.readAsDataURL(file);
  });
}

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((res, rej) => {
    const i = new Image();
    i.onload = () => res(i);
    i.onerror = () => rej(new Error("Görsel açılamadı; dosya bozuk olabilir."));
    i.src = src;
  });
}

// ---------------- palet: görselden pastel tonlar ----------------

type Hsl = [number, number, number];
function rgbToHsl([r, g, b]: Rgb): Hsl {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === r ? ((g - b) / d + (g < b ? 6 : 0)) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, s, l];
}
function hslToRgb([h, s, l]: Hsl): Rgb {
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return [Math.round(f(0) * 255), Math.round(f(8) * 255), Math.round(f(4) * 255)];
}
const parseHex = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
const hex = (c: Rgb) => `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;

/** Görselin renklerinden palet: vurgu renkleri öncelikle pastel tonlardan (orta doygunluk, yüksek açıklık)
 *  seçilir; görselde pastel yoksa baskın renk tonları pastele çevrilir. Açık/koyu kip görselin parlaklığından. */
export function paletteFrom(canvas: HTMLCanvasElement): { mode: "dark" | "light"; accent: string; accent2: string; base: Rgb } {
  const s = document.createElement("canvas");
  s.width = 64; s.height = 64;
  const ctx = s.getContext("2d")!;
  ctx.drawImage(canvas, 0, 0, 64, 64);
  const px = ctx.getImageData(0, 0, 64, 64).data;
  const pixels: Rgb[] = [];
  for (let i = 0; i < px.length; i += 4) pixels.push([px[i], px[i + 1], px[i + 2]]);
  return paletteFromPixels(pixels);
}

export function paletteFromPixels(pixels: Rgb[]) {
  let lum = 0;
  // 24 ton kovası; her kovada ağırlık ve pastel ağırlığı
  const bins = Array.from({ length: 24 }, () => ({ w: 0, pw: 0, h: 0, s: 0, l: 0 }));
  for (const p of pixels) {
    const [h, sat, l] = rgbToHsl(p);
    lum += 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
    if (sat < 0.12 || l < 0.08 || l > 0.97) continue; // gri, siyah, beyaz ton sayılmaz
    const b = bins[Math.floor(h / 15) % 24];
    const pastel = sat >= 0.2 && sat <= 0.7 && l >= 0.6 && l <= 0.9;
    const w = sat; // canlı renk daha çok sayılır
    b.w += w; b.h += h * w; b.s += sat * w; b.l += l * w;
    if (pastel) b.pw += 1;
  }
  lum /= Math.max(1, pixels.length) * 255;
  const mode: "dark" | "light" = lum > 0.6 ? "light" : "dark";
  // Önce pastel tonu çok olan kovalar, sonra genel ağırlık
  const ranked = bins.map((b, i) => ({ ...b, i })).filter((b) => b.w > 0)
    .sort((a, b) => (b.pw * 4 + b.w) - (a.pw * 4 + a.w));
  const pastelize = (b: { h: number; w: number } | undefined, fallbackHue: number): Rgb => {
    const hue = b ? b.h / b.w : fallbackHue;
    // Pastel: orta doygunluk, yüksek açıklık (düğmelerde koyu yazıyla okunur)
    return hslToRgb([hue, 0.6, mode === "dark" ? 0.76 : 0.7]);
  };
  const first = ranked[0];
  const firstHue = first ? first.h / first.w : 190;
  const second = ranked.find((b) => {
    const h = b.h / b.w;
    const d = Math.abs(h - firstHue);
    return Math.min(d, 360 - d) >= 40;
  });
  const accent = pastelize(first, 190);
  const accent2 = pastelize(second, (firstHue + 150) % 360);
  // Panel zemini: baskın tonun çok koyu (koyu kip) ya da çok açık (açık kip) hâli
  const base = hslToRgb([firstHue, 0.3, mode === "dark" ? 0.1 : 0.97]);
  return { mode, accent: hex(accent), accent2: hex(accent2), base };
}
