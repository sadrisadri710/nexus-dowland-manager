import type { AppCapture } from "./rules.ts";
// Uzantı ↔ native host ↔ masaüstü uygulaması mesaj sözleşmesi.
// Chrome → host mesajları en fazla 4 MB, host → Chrome en fazla 1 MB olabilir.

export const PROTOCOL_VERSION = 1;

export interface AddRequest {
  type: "add";
  url: string;
  fileName?: string | null;
  referrer?: string | null;
  /** Yalnızca bu indirme için; uygulama bunu diske yazmaz. */
  cookies?: string | null;
  userAgent?: string | null;
  startPaused?: boolean;
  queueId?: string | null;
  /** "browser" | "context_menu" | "video" | "popup" */
  source: string;
  /** Ekle penceresi gösterilsin mi (kullanıcı onayı masaüstünde) */
  interactive?: boolean;
  /** "site": video sitesi sayfası (YouTube vb.); uygulama yt-dlp ile çözer. */
  mediaKind?: "file" | "hls" | "dash" | "site" | `site:${string}` | null;
  /** Sayfadaki oynatıcıdan zaten bilinen kaliteler: pencere yt-dlp'yi beklemeden gösterir. */
  qualities?: { id: string; label: string; size: number | null; ext: string }[] | null;
  /** Tarayıcının bildiği boyut ve tür (pencere hemen gösterir). */
  fileSize?: number | null;
  mime?: string | null;
}

export type HostRequest =
  | { type: "hello"; protocol: number; browser: string; extensionId?: string; extensionVersion: string }
  | { type: "ping" }
  | AddRequest
  | { type: "status" }
  | { type: "open_app" }
  | { type: "prefetch"; url: string; cookies: string | null }
  | { type: "site_info"; url: string; cookies: string | null }
  | { type: "capture_settings" };

export interface StatusResponse {
  type: "status";
  active: number;
  queued: number;
  totalSpeed: number;
  recent: { id: string; fileName: string; status: string; totalSize: number | null; downloaded: number }[];
}

export type HostResponse =
  | { id: number; type: "pong" | "hello"; version: string; appRunning?: boolean }
  | { id: number; type: "added"; downloadId: string; fileName: string }
  | ({ id: number } & StatusResponse)
  | { id: number; type: "ok" }
  | { id: number; type: "site_info"; pending: boolean; title?: string; fileStem?: string; qualities?: { id: string; label: string; size?: number | null; ext: string }[]; subtitles?: Subtitle[] }
  | ({ id: number; type: "capture_settings" } & AppCapture)
  | { id: number; type: "error"; code?: string; message: string };

/** Sayfadaki altyazı: dil kodu, görünen ad, otomatik (konuşma tanıma) mı. */
export interface Subtitle { lang: string; name: string; auto: boolean }
