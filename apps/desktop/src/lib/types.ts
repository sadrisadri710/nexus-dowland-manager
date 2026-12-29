// Rust tarafındaki modellerle (nexus-core/src/models.rs) birebir eşleşir.
export type DownloadStatus =
  | "queued" | "probing" | "downloading" | "paused" | "completed"
  | "failed" | "cancelled" | "scheduled" | "retrying";

export interface Download {
  id: string; url: string; finalUrl: string | null; fileName: string; saveDir: string;
  category: string; mimeType: string | null; totalSize: number | null; downloaded: number;
  status: DownloadStatus; resumable: boolean; connections: number; queueId: string | null;
  priority: number; speedLimit: number; etag: string | null; lastModified: string | null;
  referrer: string | null; expectedSha256: string | null; sha256: string | null;
  error: string | null; retryCount: number; source: string;
  createdAt: string; updatedAt: string; completedAt: string | null;
}

export interface Category {
  id: string; name: string; folder: string; extensions: string[];
  icon: string; sortOrder: number; builtin: boolean;
}

export interface Queue {
  id: string; name: string; maxConcurrent: number; speedLimit: number;
  startTime: string | null; stopTime: string | null; days: number[];
  enabled: boolean; builtin: boolean; sortOrder: number;
}

export interface SiteRule { id: number; pattern: string; action: "exclude" | "force"; enabled: boolean; }
export interface ErrorLog { id: number; downloadId: string | null; code: string; message: string; createdAt: string; }

export interface Stats {
  totalCompleted: number; totalBytes: number; active: number; queued: number; failed: number;
  dailyBytes: [string, number][];
}

export interface Settings {
  general: {
    launchOnStartup: boolean; runInTray: boolean; closeToTray: boolean; language: string;
    theme: "dark" | "light" | "system"; notifications: boolean; notifyOnComplete: boolean; notifyOnError: boolean; preventSleep: boolean; checkUpdates: boolean; includePrerelease: boolean; seasonalThemes: boolean;
  };
  videoSites: { enabled: boolean; autoInstall: boolean; autoUpdate: boolean; ffmpegDir: string; defaultQuality: string; useBrowserCookies: boolean; };
  connection: {
    defaultConnections: number; maxConcurrentDownloads: number; timeoutSecs: number;
    maxRetries: number; retryDelaySecs: number; userAgent: string;
  };
  download: {
    defaultDir: string; tempDir: string; segmented: boolean; autoRetry: boolean; useCategoryFolders: boolean;
    overwritePolicy: "rename" | "overwrite" | "ask" | "skip"; verifySha256: boolean; onComplete: string; alertOnComplete: boolean;
  };
  speed: { globalLimit: number; altLimit: number; altEnabled: boolean; altStart: string; altEnd: string; };
  proxy: { mode: string; host: string; port: number; username: string; hasPassword: boolean; };
  browser: {
    captureEnabled: boolean; captureExtensions: string[]; excludedExtensions: string[];
    minCaptureSizeKb: number; askBeforeDownload: boolean;
  };
}

export interface AppInfo {
  productName: string; shortName: string; version: string; dataDir: string; dbPath: string;
  schemaVersion: number; defaultDownloadDir: string; platform: string; updateRepo: string;
}

export interface UiConfig {
  version: 1;
  brand: { name: string; subtitle: string; poweredBy: string; poweredByUrl: string };
  texts: Partial<Record<"tr" | "en", Record<string, string>>>;
  layout: { sidebar: "" | "left" | "right"; toolbar: string[]; toolbarHidden: string[] };
}

export interface Segment { downloadId: string; idx: number; start: number; end: number | null; downloaded: number; status: string; }
export interface FinishedEntry { id: number; downloadId: string; fileName: string; status: string; bytes: number; finishedAt: string; }
export interface HistoryEvent { id: number; downloadId: string; event: string; detail: string | null; createdAt: string; }
export interface LiveProgress { id: string; downloaded: number; total: number | null; speed: number; activeConnections: number; phase: "downloading" | "verifying" | "moving"; segments: Segment[]; }
export interface ProbeResult {
  url: string; finalUrl: string; fileName: string; totalSize: number | null; resumable: boolean;
  mimeType: string | null; etag: string | null; lastModified: string | null; headers: [string, string][];
}
export interface NewDownload {
  url: string; fileName?: string | null; saveDir?: string | null; connections?: number | null;
  queueId?: string | null; referrer?: string | null; expectedSha256?: string | null; startPaused?: boolean; source?: string;
  /** "site:<kalite>" — video sitesi (yt-dlp) */
  mediaKind?: string | null;
}
export interface SiteQuality { id: string; label: string; height: number | null; size: number | null; ext: string; }
export interface SiteInfo { title: string; site: string; pageUrl: string; duration: number | null; thumbnail: string | null; uploader: string | null; qualities: SiteQuality[]; fileStem: string; subtitles?: SiteSubtitle[]; }
export interface SiteSubtitle { lang: string; name: string; auto: boolean; }
export interface ToolStatus { toolsDir: string; ytdlp: string | null; ytdlpVersion: string | null; ffmpeg: string | null; jsRuntime: string | null; busy: string | null; canInstall: boolean; }
export interface DownloadDetail {
  download: Download; segments: Segment[]; history: HistoryEvent[]; errors: ErrorLog[]; live: LiveProgress | null; fullPath: string;
}
export type EngineEvent =
  | { type: "progress"; items: LiveProgress[]; totalSpeed: number }
  | { type: "changed"; id: string; status: DownloadStatus; error: string | null }
  | { type: "added"; id: string }
  | { type: "removed"; id: string };

export interface Schedule { id: number; action: "start_queue" | "stop_queue" | "start_download" | "pause_all"; targetId: string | null; at: string; days: number[]; enabled: boolean; lastRun: string | null; }
export type AfterDone = "none" | "quit" | "sleep" | "shutdown";

export interface UpdateInfo {
  current: string; latest: string | null; available: boolean;
  pageUrl: string | null; installerUrl: string | null; installerSha256?: string | null; notes: string | null; publishedAt: string | null;
}

export interface BrowserApp { id: string; name: string; exe: string; extensionsUrl: string; }
export interface ConnectedBrowser { browser: string; extensionId: string | null; lastSeen: string | null; version: string | null; }
export interface ExtensionSetup { path: string | null; browsers: BrowserApp[]; connected: ConnectedBrowser[]; storeExtensionId: string | null; }
export interface PlaylistEntry { url: string; title: string; duration: number | null; fileStem: string; }
export interface PlaylistInfo { title: string; entries: PlaylistEntry[]; }

export interface SeasonalTheme {
  id: string; name: string; prompt?: string | null; starts: string; ends: string;
  mode: "dark" | "light"; accent: string; accent2: string; base: [number, number, number]; image: string; sha256: string; languages: string[]; decorations?: string[]; icon?: string | null; iconSha256?: string | null;
}
