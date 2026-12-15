import { useEffect, useState } from "react";
import type { Download, ErrorLog } from "../lib/types";
import { api } from "../lib/api";
import { bytes, dateTime } from "../lib/format";
import { ErrorNote, PageHeader } from "../components/ui";

export function History({ downloads }: { downloads: Download[] }) {
  const [errors, setErrors] = useState<ErrorLog[]>([]);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { api.recentErrors().then(setErrors).catch((e) => setErr(e.message)); }, []);
  const done = downloads.filter((d) => d.status === "completed" || d.status === "failed" || d.status === "cancelled");
  return (
    <div>
      <PageHeader title="Geçmiş" subtitle="Biten indirmeler ve hata kayıtları" />
      <ErrorNote message={err} />
      <div className="grid gap-4 xl:grid-cols-2">
        <div className="card p-5">
          <div className="mb-3 text-sm font-semibold">Biten indirmeler</div>
          {done.length === 0 ? <div className="py-8 text-center text-[12px] muted">Kayıt yok.</div> : (
            <ul className="divide-y divide-[var(--border)] text-[13px]">
              {done.map((d) => (
                <li key={d.id} className="flex justify-between gap-3 py-2">
                  <span className="truncate">{d.fileName}</span>
                  <span className="shrink-0 muted">{bytes(d.downloaded)} · {dateTime(d.completedAt ?? d.updatedAt)}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
        <div className="card p-5">
          <div className="mb-3 text-sm font-semibold">Hata kayıtları</div>
          {errors.length === 0 ? <div className="py-8 text-center text-[12px] muted">Hata kaydı yok.</div> : (
            <ul className="divide-y divide-[var(--border)] text-[13px]">
              {errors.map((e) => (
                <li key={e.id} className="py-2">
                  <div className="flex justify-between"><span className="font-mono text-[11px] text-bad">{e.code}</span><span className="text-[11px] muted">{dateTime(e.createdAt)}</span></div>
                  <div>{e.message}</div>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}
