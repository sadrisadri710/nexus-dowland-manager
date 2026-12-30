import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AfterDone, Schedule, AppInfo, Category, Download, DownloadDetail, EngineEvent, ErrorLog, NewDownload, ProbeResult, Queue, ExtensionSetup, PlaylistInfo, Settings, SiteInfo, SiteRule, Stats, ToolStatus, UpdateInfo, FinishedEntry, SeasonalTheme, UiConfig } from "./types";

/** Uygulama Tauri dışında (düz tarayıcıda) açıldıysa false. Sahte veri üretmeyiz. */
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri) throw new Error("Bu ekran yalnızca masaüstü uygulamasında çalışır.");
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : (e as Error)?.message ?? "Bilinmeyen hata");
  }
}

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  checkAllUpdates: (includePrerelease: boolean) => call<{ app: UpdateInfo | null; components: boolean }>("check_all_updates", { includePrerelease }),
  applyUpdates: (components: boolean, appUpdate: boolean, includePrerelease: boolean) => call<void>("apply_updates", { components, appUpdate, includePrerelease }),
  reportInfo: () => call<{ id: string; version: string; os: string; canSend: boolean }>("report_info"),
  resetInstallId: () => call<string>("reset_install_id"),
  reportPreview: (kind: string, message: string, errors: string[]) => call<string>("report_preview", { kind, message, errors }),
  reportSend: (kind: string, message: string, errors: string[]) => call<void>("report_send", { kind, message, errors }),
  uiConfig: () => call<UiConfig | null>("ui_config"),
  uiConfigValid: (config: UiConfig) => call<boolean>("ui_config_valid", { config }),
  seasonalTheme: () => call<{ theme: SeasonalTheme; image: string; icon?: string | null }[]>("seasonal_theme"),
  setSeasonalIcon: (name: string | null, sha256: string | null) => call<boolean>("set_seasonal_icon", { name, sha256 }),
  checkUpdate: (includePrerelease: boolean) => call<UpdateInfo>("check_update", { includePrerelease }),
  siteInfo: (url: string, token?: string | null) => call<SiteInfo>("site_info", { url, token: token ?? null }),
  extensionSetup: () => call<ExtensionSetup>("extension_setup"),
  openExtensionsPage: (browser: string) => call<void>("open_extensions_page", { browser }),
  toolStatus: () => call<ToolStatus>("tool_status"),
  addMany: (requests: NewDownload[], token?: string) => call<number>("add_many", { requests, token }),
  playlistInfo: (url: string, token?: string) => call<PlaylistInfo>("playlist_info", { url, token }),
  toolBusy: () => call<string | null>("tool_busy"),
  installTools: () => call<void>("install_tools"),
  updateYtdlp: () => call<void>("update_ytdlp"),
  listDownloads: () => call<Download[]>("list_downloads"),
  stats: () => call<Stats>("get_stats"),
  getSettings: () => call<Settings>("get_settings"),
  saveSettings: (settings: Settings) => call<Settings>("save_settings", { settings }),
  listCategories: () => call<Category[]>("list_categories"),
  saveCategory: (category: Category) => call<void>("save_category", { category }),
  deleteCategory: (id: string) => call<void>("delete_category", { id }),
  listQueues: () => call<Queue[]>("list_queues"),
  saveQueue: (queue: Queue) => call<void>("save_queue", { queue }),
  deleteQueue: (id: string) => call<void>("delete_queue", { id }),
  listSiteRules: () => call<SiteRule[]>("list_site_rules"),
  addSiteRule: (pattern: string, action: string) => call<number>("add_site_rule", { pattern, action }),
  deleteSiteRule: (id: number) => call<void>("delete_site_rule", { id }),
  probe: (url: string, token?: string | null, referrer?: string | null) => call<ProbeResult>("probe_url", { url, referrer: referrer ?? null, token: token ?? null }),
  add: (request: NewDownload, token?: string | null) => call<Download>("add_download", { request: { source: "manual", startPaused: false, ...request }, token: token ?? null }),
  pendingExternal: () => call<ExternalAdd[]>("pending_external"),
  discardPending: (token: string) => call<void>("discard_pending", { token }),
  start: (id: string) => call<void>("start_download", { id }),
  pause: (id: string) => call<void>("pause_download", { id }),
  cancel: (id: string) => call<void>("cancel_download", { id }),
  restart: (id: string) => call<void>("restart_download", { id }),
  remove: (id: string, deleteFile: boolean) => call<void>("remove_download", { id, deleteFile }),
  setLimit: (id: string, bytesPerSec: number) => call<void>("set_download_limit", { id, bytesPerSec }),
  detail: (id: string) => call<DownloadDetail>("download_detail", { id }),
  pauseAll: () => call<number>("pause_all"),
  resumeAll: () => call<number>("resume_all"),
  listSchedules: () => call<Schedule[]>("list_schedules"),
  addSchedule: (schedule: Omit<Schedule, "id" | "lastRun">) => call<number>("add_schedule", { schedule: { id: 0, lastRun: null, ...schedule } }),
  deleteSchedule: (id: number) => call<void>("delete_schedule", { id }),
  toggleSchedule: (id: number, enabled: boolean) => call<void>("toggle_schedule", { id, enabled }),
  getAfterDone: () => call<AfterDone>("get_after_done"),
  setAfterDone: (action: AfterDone) => call<void>("set_after_done", { action }),
  performAfterDone: () => call<void>("perform_after_done"),
  exportConfig: (path: string) => call<void>("export_config", { path }),
  importConfig: (path: string) => call<Settings>("import_config", { path }),
  setProxyPassword: (password: string) => call<void>("set_proxy_password", { password }),
  testProxy: (settings: Settings) => call<number>("test_proxy", { settings }),
  recentErrors: (downloadId?: string) => call<ErrorLog[]>("recent_errors", { downloadId: downloadId ?? null }),
  clipboardRead: () => call<string>("clipboard_read"),
  clipboardWrite: (text: string) => call<void>("clipboard_write", { text }),
  finishedLog: () => call<FinishedEntry[]>("finished_log"),
  clearFinishedLog: () => call<number>("clear_finished_log"),
  clearErrors: () => call<number>("clear_errors"),
  removeMany: (ids: string[], deleteFile: boolean) => call<{ removed: number; failed: string[] }>("remove_many", { ids, deleteFile }),
};

export function onEngine(cb: (e: EngineEvent) => void): () => void {
  if (!inTauri) return () => {};
  const p = listen<EngineEvent>("engine", (ev) => cb(ev.payload));
  return () => { p.then((un) => un()); };
}

export function onDownloadAlert(cb: (name: string) => void): () => void {
  if (!inTauri) return () => {};
  const p = listen<string>("download-alert", (ev) => cb(ev.payload));
  return () => { p.then((un) => un()); };
}

export function onAfterDone(cb: (action: AfterDone) => void): () => void {
  if (!inTauri) return () => {};
  const p = listen<AfterDone>("after-done", (ev) => cb(ev.payload));
  return () => { p.then((un) => un()); };
}

export interface ExternalAdd { token: string; url: string; fileName: string | null; referrer: string | null; source: string; mediaKind: string | null; startPaused: boolean; fileSize?: number | null; mime?: string | null; qualities?: { id: string; label: string; size: number | null; ext?: string | null }[] | null; }
export function onExternalAdd(cb: (e: ExternalAdd) => void): () => void {
  if (!inTauri) return () => {};
  const p = listen<ExternalAdd>("external-add", (ev) => cb(ev.payload));
  return () => { p.then((un) => un()); };
}
