import { DEFAULT_SETTINGS, type AppCapture, type ExtSettings, type MediaKind } from "./rules.ts";

export async function loadSettings(): Promise<ExtSettings> {
  const r = await chrome.storage.sync.get("settings");
  return { ...DEFAULT_SETTINGS, ...((r.settings as Partial<ExtSettings> | undefined) ?? {}) };
}

export async function saveSettings(s: ExtSettings): Promise<void> {
  await chrome.storage.sync.set({ settings: s });
}

export interface MediaItem {
  url: string;
  kind: MediaKind;
  mime?: string;
  size?: number | null;
  title?: string;
  resolution?: string;
  variants?: { url: string; resolution?: string; bandwidth?: number }[];
  /** DRM'li veya şifreli: indirilemez. */
  blocked?: string;
  pageUrl?: string;
  detectedAt: number;
}

// Service worker herhangi bir anda kapanabilir: sekme başına medya listesi session deposunda tutulur.
const key = (tabId: number) => `media:${tabId}`;

export async function getMedia(tabId: number): Promise<MediaItem[]> {
  const r = await chrome.storage.session.get(key(tabId));
  return (r[key(tabId)] as MediaItem[] | undefined) ?? [];
}

export async function addMedia(tabId: number, item: MediaItem): Promise<MediaItem[]> {
  const list = await getMedia(tabId);
  const i = list.findIndex((m) => m.url === item.url);
  if (i >= 0) list[i] = { ...list[i], ...Object.fromEntries(Object.entries(item).filter(([, v]) => v != null)) };
  else list.push(item);
  // Bir sayfada çok sayıda medya olabilir; en yeni 30 kayıt tutulur.
  const trimmed = list.slice(-30);
  await chrome.storage.session.set({ [key(tabId)]: trimmed });
  return trimmed;
}

export async function clearMedia(tabId: number): Promise<void> {
  await chrome.storage.session.remove(key(tabId));
}

/** Uygulamadan son alınan yakalama ayarları (uygulama kapalıyken bunlar kullanılır). */
export async function loadAppCapture(): Promise<AppCapture | null> {
  const r = await chrome.storage.local.get("appCapture");
  return (r.appCapture as AppCapture | undefined) ?? null;
}

export async function saveAppCapture(a: AppCapture): Promise<void> {
  await chrome.storage.local.set({ appCapture: a });
}
