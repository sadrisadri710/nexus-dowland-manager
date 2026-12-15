import type { DownloadStatus } from "../lib/types";
import { t } from "../lib/i18n";

const COLORS: Record<DownloadStatus, string> = {
  downloading: "var(--color-accent)",
  probing: "var(--color-accent)",
  retrying: "var(--color-wait)",
  queued: "var(--color-wait)",
  scheduled: "var(--color-violet)",
  paused: "var(--muted)",
  completed: "var(--color-ok)",
  failed: "var(--color-bad)",
  cancelled: "var(--muted)",
};

export function StatusBadge({ status }: { status: DownloadStatus }) {
  const c = COLORS[status];
  const live = status === "downloading" || status === "probing";
  return (
    <span
      className="inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
      style={{ color: c, background: `color-mix(in srgb, ${c} 14%, transparent)` }}
    >
      <span className={`h-1.5 w-1.5 rounded-full ${live ? "animate-pulse" : ""}`} style={{ background: c }} />
      {t(`status.${status}`)}
    </span>
  );
}

export function ProgressBar({ value, status }: { value: number | null; status: DownloadStatus }) {
  const c = COLORS[status];
  return (
    <div className="h-1.5 w-full overflow-hidden rounded-full surface-2">
      {value == null ? (
        status === "downloading" ? <div className="h-full w-1/3 animate-pulse rounded-full" style={{ background: c }} /> : null
      ) : (
        <div className="h-full rounded-full transition-[width] duration-500" style={{ width: `${value}%`, background: c }} />
      )}
    </div>
  );
}
