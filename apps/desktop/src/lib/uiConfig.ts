import { useSyncExternalStore } from "react";
import { api, inTauri } from "./api";
import { setTextOverrides } from "./i18n";
import type { UiConfig } from "./types";

/** Yönetici paneli: yayımlanan arayüz ayarı ve bu bilgisayardaki taslak/önizleme.
 *  Taslak yalnız önizleme açıkken görünür; kullanıcılara ancak depoya konunca gider. */
export const TOOLBAR = ["new", "paste", "search", "speed", "theme", "bell"] as const;
export type ToolId = (typeof TOOLBAR)[number];
export const TOOL_LABEL: Record<ToolId, string> = {
  new: "Yeni İndirme", paste: "URL Yapıştır", search: "Arama kutusu", speed: "Toplam hız", theme: "Tema düğmesi", bell: "Hata kayıtları",
};

export const emptyConfig = (): UiConfig => ({
  version: 1,
  brand: { name: "", subtitle: "", poweredBy: "", poweredByUrl: "" },
  texts: {},
  layout: { sidebar: "", toolbar: [...TOOLBAR], toolbarHidden: [] },
});

const DRAFT_KEY = "nexus.ui.draft";
const PREVIEW_KEY = "nexus.ui.preview";
const load = (): UiConfig | null => { try { const v = localStorage.getItem(DRAFT_KEY); return v ? normalize(JSON.parse(v)) : null; } catch { return null; } };

let published: UiConfig | null = null;
let draft: UiConfig | null = load();
let preview = localStorage.getItem(PREVIEW_KEY) === "1" && !!draft;
let version = 0;
const subs = new Set<() => void>();
const emit = () => { version++; setTextOverrides(effective().texts); subs.forEach((f) => f()); };

/** Bilinmeyen ya da bozuk alanları atar, sıra listesini tamamlar. */
export function normalize(c: Partial<UiConfig> | null | undefined): UiConfig {
  const e = emptyConfig();
  if (!c || typeof c !== "object") return e;
  const str = (v: unknown, max: number) => (typeof v === "string" ? v.replace(/[<>\u0000-\u001f]/g, "").slice(0, max) : "");
  const b = c.brand ?? ({} as UiConfig["brand"]);
  e.brand = { name: str(b.name, 40), subtitle: str(b.subtitle, 40), poweredBy: str(b.poweredBy, 60), poweredByUrl: str(b.poweredByUrl, 200) };
  for (const l of ["tr", "en"] as const) {
    const m = c.texts?.[l];
    if (m && typeof m === "object") {
      const out: Record<string, string> = {};
      for (const [k, v] of Object.entries(m)) { const s = str(v, 80); if (/^[a-z0-9.-]{1,40}$/.test(k) && s.trim()) out[k] = s; }
      if (Object.keys(out).length) e.texts[l] = out;
    }
  }
  const l = c.layout ?? ({} as UiConfig["layout"]);
  e.layout.sidebar = l.sidebar === "right" || l.sidebar === "left" ? l.sidebar : "";
  const order = (Array.isArray(l.toolbar) ? l.toolbar : []).filter((x, i, a): x is ToolId => (TOOLBAR as readonly string[]).includes(x) && a.indexOf(x) === i);
  e.layout.toolbar = [...order, ...TOOLBAR.filter((x) => !order.includes(x))];
  e.layout.toolbarHidden = (Array.isArray(l.toolbarHidden) ? l.toolbarHidden : []).filter((x, i, a) => (TOOLBAR as readonly string[]).includes(x) && x !== "new" && a.indexOf(x) === i);
  return e;
}

export const effective = (): UiConfig => (preview && draft ? draft : published ?? emptyConfig());
export const publishedConfig = () => published;
export const draftConfig = () => draft ?? normalize(published);
export const isPreview = () => preview;

export function setDraft(c: UiConfig) {
  draft = normalize(c);
  localStorage.setItem(DRAFT_KEY, JSON.stringify(draft));
  emit();
}
export function setPreview(on: boolean) {
  preview = on;
  localStorage.setItem(PREVIEW_KEY, on ? "1" : "0");
  emit();
}
/** Taslağı siler; görünüm yayımlanan ayara döner. */
export function discardDraft() {
  draft = null; preview = false;
  localStorage.removeItem(DRAFT_KEY); localStorage.setItem(PREVIEW_KEY, "0");
  emit();
}

export async function initUiConfig() {
  setTextOverrides(effective().texts);
  if (!inTauri) return;
  try { const c = await api.uiConfig(); published = c ? normalize(c) : null; } catch { published = null; }
  emit();
}

export const useUiVersion = () => useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, () => version, () => 0);

export function useUiConfig(): UiConfig {
  useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, () => version, () => 0);
  return effective();
}

/** Depoya konacak dosya: boş alanlar ve varsayılan sıra yazılmaz. */
export function toFile(c: UiConfig): string {
  const n = normalize(c);
  const out: Record<string, unknown> = { version: 1 };
  const brand = Object.fromEntries(Object.entries(n.brand).filter(([, v]) => v.trim()));
  if (Object.keys(brand).length) out.brand = brand;
  if (Object.keys(n.texts).length) out.texts = n.texts;
  const layout: Record<string, unknown> = {};
  if (n.layout.sidebar === "right") layout.sidebar = "right";
  if (n.layout.toolbar.join() !== TOOLBAR.join()) layout.toolbar = n.layout.toolbar;
  if (n.layout.toolbarHidden.length) layout.toolbarHidden = n.layout.toolbarHidden;
  if (Object.keys(layout).length) out.layout = layout;
  return JSON.stringify(out, null, 2) + "\n";
}

// Yönetici sekmesi normal kullanıcılara görünmesin diye Ctrl+Shift+Y ile açılır. Güvenlik
// önlemi değildir: sekme yalnız bu bilgisayardaki taslağı değiştirir, yayın GitHub'dadır.
const ADMIN_KEY = "nexus.admin";
let adminTab = localStorage.getItem(ADMIN_KEY) === "1";
const adminSubs = new Set<() => void>();
export function setAdminTab(on: boolean) {
  adminTab = on; localStorage.setItem(ADMIN_KEY, on ? "1" : "0"); adminSubs.forEach((f) => f());
}
export function useAdminTab() {
  return useSyncExternalStore((f) => { adminSubs.add(f); return () => adminSubs.delete(f); }, () => adminTab, () => false);
}
