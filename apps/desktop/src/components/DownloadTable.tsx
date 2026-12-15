import { Inbox } from "lucide-react";
import type { Download } from "../lib/types";
import { bytes, eta, fileType, percent, speed } from "../lib/format";
import { ProgressBar, StatusBadge } from "./StatusBadge";

const COLS = ["Dosya adı", "Tür", "Boyut", "İndirilen", "İlerleme", "Hız", "Kalan", "Durum", "Klasör"];

export function DownloadTable({ items, speeds, emptyText }: {
  items: Download[]; speeds: Record<string, number>; emptyText: string;
}) {
  if (items.length === 0) {
    return (
      <div className="card flex flex-col items-center justify-center gap-3 py-20 text-center fade-in">
        <div className="rounded-2xl surface-2 p-4 text-accent"><Inbox size={28} /></div>
        <div className="text-sm font-semibold">{emptyText}</div>
        <div className="max-w-sm text-xs muted">İndirmeler burada gerçek zamanlı durumlarıyla listelenecek.</div>
      </div>
    );
  }
  return (
    <div className="card overflow-hidden fade-in">
      <div className="overflow-auto">
        <table className="w-full min-w-[980px] text-[13px]">
          <thead>
            <tr className="border-b hairline text-left text-[11px] uppercase tracking-wider muted">
              {COLS.map((c) => <th key={c} className="px-4 py-3 font-semibold">{c}</th>)}
            </tr>
          </thead>
          <tbody>
            {items.map((d) => {
              const p = percent(d.downloaded, d.totalSize);
              const s = speeds[d.id] ?? 0;
              return (
                <tr key={d.id} className="border-b hairline last:border-0 hover:bg-[var(--surface-2)]">
                  <td className="max-w-[260px] truncate px-4 py-3 font-medium" title={d.url}>{d.fileName}</td>
                  <td className="px-4 py-3 muted">{fileType(d.fileName)}</td>
                  <td className="px-4 py-3 tabular-nums">{bytes(d.totalSize)}</td>
                  <td className="px-4 py-3 tabular-nums">{bytes(d.downloaded)}</td>
                  <td className="w-40 px-4 py-3">
                    <div className="flex items-center gap-2">
                      <ProgressBar value={p} status={d.status} />
                      <span className="w-10 text-right text-[11px] tabular-nums muted">{p == null ? "—" : `${p.toFixed(0)}%`}</span>
                    </div>
                  </td>
                  <td className="px-4 py-3 tabular-nums">{d.status === "downloading" ? speed(s) : "—"}</td>
                  <td className="px-4 py-3 tabular-nums muted">{d.status === "downloading" ? eta(d.totalSize == null ? null : d.totalSize - d.downloaded, s) : "—"}</td>
                  <td className="px-4 py-3"><StatusBadge status={d.status} /></td>
                  <td className="max-w-[200px] truncate px-4 py-3 muted" title={d.saveDir}>{d.saveDir}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
