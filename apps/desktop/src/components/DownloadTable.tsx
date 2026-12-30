import { Inbox, Play, Pause, Square, RotateCcw, Trash2, FolderOpen, Link2, Info } from "lucide-react";
import type { ComponentType } from "react";
import type { Download, LiveProgress } from "../lib/types";
import { bytes, eta, fileType, percent, speed } from "../lib/format";
import { ProgressBar, StatusBadge } from "./StatusBadge";

const COLS = ["Dosya adı", "Tür", "Boyut", "İndirilen", "İlerleme", "Hız", "Kalan", "Durum", "Klasör", ""];

export type RowAction = "start" | "pause" | "cancel" | "restart" | "delete" | "reveal" | "copy" | "details";

function Act({ icon: Icon, title, onClick, danger, extra }: { icon: ComponentType<{ size?: number }>; title: string; onClick: () => void; danger?: boolean; extra?: boolean }) {
  return (
    <button title={title} onClick={(e) => { e.stopPropagation(); onClick(); }}
      className={`${extra ? "extra " : ""}rounded-md p-1.5 muted hover:bg-[var(--surface)] ${danger ? "hover:text-bad" : "hover:text-[var(--text)]"}`}>
      <Icon size={15} />
    </button>
  );
}

export function DownloadTable({ items, live, emptyText, onAction }: {
  items: Download[]; live: Record<string, LiveProgress>; emptyText: string; onAction: (a: RowAction, d: Download) => void;
}) {
  if (items.length === 0) {
    return (
      <div className="card flex flex-col items-center justify-center gap-3 py-20 text-center fade-in">
        <div className="deco-hat-host"><div className="rounded-2xl surface-2 p-4 text-accent"><Inbox size={28} /></div></div>
        <div className="text-sm font-semibold">{emptyText}</div>
        <div className="max-w-sm text-xs muted">“Yeni İndirme” ile bir adres ekleyin veya panodaki bağlantıyı yapıştırın.</div>
      </div>
    );
  }
  return (
    <div className="card overflow-hidden fade-in">
      <div className="overflow-auto">
        <table className="dl-table w-full min-w-[1040px] text-[13px]">
          <thead>
            <tr className="border-b hairline text-left text-[11px] uppercase tracking-wider muted">
              {COLS.map((c, i) => <th key={i} className={`px-4 py-3 font-semibold${i === COLS.length - 1 ? " sticky-actions" : ""}${i === COLS.length - 2 ? " col-folder" : ""}`}>{c}</th>)}
            </tr>
          </thead>
          <tbody>
            {items.map((d) => {
              // Sürdürmenin ilk anında motor parçaları henüz yüklemediyse canlı değer 0 gelir; kayıtlı değeri göster.
              const l = live[d.id] && (live[d.id].downloaded > 0 || d.downloaded === 0) ? live[d.id] : undefined;
              const done = l?.downloaded ?? d.downloaded;
              const total = l?.total ?? d.totalSize;
              const p = d.status === "completed" ? 100 : percent(done, total);
              const s = l?.speed ?? 0;
              const running = ["downloading", "probing", "retrying"].includes(d.status);
              const canStart = ["paused", "failed", "cancelled"].includes(d.status);
              return (
                <tr key={d.id} onDoubleClick={() => onAction("details", d)} className="group cursor-default border-b hairline last:border-0 hover:bg-[var(--surface-2)]">
                  <td className="max-w-[240px] truncate px-4 py-2.5 font-medium" title={d.error ?? d.url}>{d.fileName}</td>
                  <td className="px-4 py-2.5 muted">{fileType(d.fileName)}</td>
                  <td className="whitespace-nowrap px-4 py-2.5 tabular-nums">{bytes(total)}</td>
                  <td className="whitespace-nowrap px-4 py-2.5 tabular-nums">{bytes(done)}</td>
                  <td className="w-40 px-4 py-2.5">
                    <div className="flex items-center gap-2">
                      <ProgressBar value={p} status={d.status} />
                      <span className="w-10 text-right text-[11px] tabular-nums muted">{p == null ? "—" : `${p.toFixed(0)}%`}</span>
                    </div>
                  </td>
                  <td className="px-4 py-2.5 tabular-nums">{running ? speed(s) : "—"}</td>
                  <td className="px-4 py-2.5 tabular-nums muted">{running ? eta(total == null ? null : total - done, s) : "—"}</td>
                  <td className="px-4 py-2.5">{l?.phase === "verifying" ? <span className="rounded-full px-2.5 py-0.5 text-[11px] font-semibold text-violet" style={{ background: "color-mix(in srgb, var(--color-violet) 14%, transparent)" }}>Doğrulanıyor</span> : <StatusBadge status={d.status} />}</td>
                  <td className="col-folder max-w-[150px] truncate px-4 py-2.5 muted" title={d.saveDir}>{d.saveDir}</td>
                  <td className="sticky-actions px-2 py-2.5">
                    <div className="relative flex justify-end gap-0.5 opacity-70 group-hover:opacity-100">
                      {/* Üzerine gelince açılanlar solda ayrı katmanda: sağdakiler kaymaz, sütun genişliği değişmez. */}
                      <div className="row-extras absolute right-full top-1/2 -translate-y-1/2 gap-0.5 rounded-md pl-1">
                        {(running || d.status === "paused" || d.status === "queued") && <Act icon={Square} title="İptal et" onClick={() => onAction("cancel", d)} />}
                        <Act icon={RotateCcw} title="Yeniden başlat (baştan)" onClick={() => onAction("restart", d)} />
                        <Act icon={Link2} title="URL kopyala" onClick={() => onAction("copy", d)} />
                        <Act icon={Info} title="Özellikler" onClick={() => onAction("details", d)} />
                      </div>
                      {canStart && <Act icon={Play} title={d.status === "paused" ? "Devam ettir" : "Başlat"} onClick={() => onAction("start", d)} />}
                      {(running || d.status === "queued") && <Act icon={Pause} title="Duraklat" onClick={() => onAction("pause", d)} />}
                      {d.status === "completed" && <Act icon={FolderOpen} title="Klasörde göster" onClick={() => onAction("reveal", d)} />}
                      <Act icon={Trash2} title="Sil" danger onClick={() => onAction("delete", d)} />
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
