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
    theme: "dark" | "light" | "system"; notifications: boolean; notifyOnComplete: boolean; notifyOnError: boolean;
  };
  connection: {
    defaultConnections: number; maxConcurrentDownloads: number; timeoutSecs: number;
    maxRetries: number; retryDelaySecs: number; userAgent: string;
  };
  download: {
    defaultDir: string; tempDir: string; segmented: boolean; autoRetry: boolean; useCategoryFolders: boolean;
    overwritePolicy: "rename" | "overwrite" | "ask" | "skip"; verifySha256: boolean; onComplete: string;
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
  schemaVersion: number; defaultDownloadDir: string; platform: string;
}
