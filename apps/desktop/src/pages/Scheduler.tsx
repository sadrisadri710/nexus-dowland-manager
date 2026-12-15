import { useEffect, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import type { AfterDone, Download, LiveProgress, Queue, Schedule } from "../lib/types";
import { api } from "../lib/api";
import { dateTime } from "../lib/format";
import { DownloadTable, type RowAction } from "../components/DownloadTable";
import { ErrorNote, Field, PageHeader, Toggle } from "../components/ui";

const ACTIONS: Record<Schedule["action"], string> = {
  start_queue: "Kuyruğu başlat", stop_queue: "Kuyruğu durdur", start_download: "İndirmeyi başlat", pause_all: "Tümünü duraklat",
};
const DAY = ["Pzt", "Sal", "Çar", "Per", "Cum", "Cmt", "Paz"];
const AFTER: Record<AfterDone, string> = {
  none: "Hiçbir şey yapma", quit: "Uygulamayı kapat", sleep: "Bilgisayarı uyku moduna al", shutdown: "Bilgisayarı kapat",
};

export function Scheduler({ queues, downloads, live, onAction }: {
  queues: Queue[]; downloads: Download[]; live: Record<string, LiveProgress>; onAction: (a: RowAction, d: Download) => void;
}) {
  const [list, setList] = useState<Schedule[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [after, setAfter] = useState<AfterDone>("none");
  const [form, setForm] = useState({ action: "start_queue" as Schedule["action"], targetId: "main", mode: "daily", time: "02:00", date: "", days: [] as number[] });
  const load = () => api.listSchedules().then(setList).catch((e) => setError(e.message));
  useEffect(() => { load(); api.getAfterDone().then(setAfter); }, []);

  const add = async () => {
    setError(null);
    const at = form.mode === "once" ? form.date : form.time;
    if (!at) { setError("Tarih/saat seçin."); return; }
    const needsTarget = form.action !== "pause_all";
    try {
      await api.addSchedule({ action: form.action, targetId: needsTarget ? form.targetId : null, at, days: form.mode === "once" ? [] : form.days, enabled: true });
      load();
    } catch (e) { setError((e as Error).message); }
  };
  const targetName = (s: Schedule) =>
    s.action === "start_download" ? downloads.find((d) => d.id === s.targetId)?.fileName ?? "silinmiş indirme"
      : s.action === "pause_all" ? "—" : queues.find((q) => q.id === s.targetId)?.name ?? s.targetId;
  const candidates = downloads.filter((d) => d.status !== "completed");

  return (
    <div>
      <PageHeader title="Zamanlanmış İndirmeler" subtitle="Kuyrukları veya tek tek indirmeleri belirli saatlerde başlatıp durdurun." />
      <ErrorNote message={error} />
      <div className="grid gap-4 xl:grid-cols-5">
        <div className="card p-5 xl:col-span-3">
          <div className="mb-3 text-sm font-semibold">Zamanlamalar</div>
          {list.length === 0 ? <div className="py-6 text-center text-[12px] muted">Henüz zamanlama yok.</div> : (
            <ul className="divide-y divide-[var(--border)] text-[13px]">
              {list.map((s) => (
                <li key={s.id} className="flex items-center gap-3 py-2">
                  <div className="min-w-0 flex-1">
                    <div className="font-medium">{ACTIONS[s.action]} · <span className="muted">{targetName(s)}</span></div>
                    <div className="text-[11px] muted">
                      {s.at.includes("T") ? `Bir kez: ${dateTime(s.at)}` : `Her ${s.days.length ? s.days.map((d) => DAY[d - 1]).join(", ") : "gün"} ${s.at}`}
                      {s.lastRun && ` · son çalışma ${dateTime(s.lastRun)}`}
                    </div>
                  </div>
                  <div className="w-12"><Toggle checked={s.enabled} onChange={(v) => api.toggleSchedule(s.id, v).then(load)} label="" /></div>
                  <button className="muted hover:text-bad" onClick={() => api.deleteSchedule(s.id).then(load)} title="Sil"><Trash2 size={15} /></button>
                </li>
              ))}
            </ul>
          )}
        </div>
        <div className="card p-5 xl:col-span-2">
          <div className="mb-1 text-sm font-semibold">Yeni zamanlama</div>
          <Field label="İşlem">
            <select className="field" value={form.action} onChange={(e) => setForm({ ...form, action: e.target.value as Schedule["action"], targetId: e.target.value === "start_download" ? candidates[0]?.id ?? "" : "main" })}>
              {Object.entries(ACTIONS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
            </select>
          </Field>
          {form.action !== "pause_all" && <Field label={form.action === "start_download" ? "İndirme" : "Kuyruk"}>
            <select className="field" value={form.targetId} onChange={(e) => setForm({ ...form, targetId: e.target.value })}>
              {form.action === "start_download"
                ? candidates.map((d) => <option key={d.id} value={d.id}>{d.fileName}</option>)
                : queues.map((q) => <option key={q.id} value={q.id}>{q.name}</option>)}
            </select>
          </Field>}
          <div className="mt-2 flex gap-2 text-[12px]">
            {[["daily", "Tekrarlı"], ["once", "Bir kez"]].map(([k, v]) => (
              <button key={k} onClick={() => setForm({ ...form, mode: k })} className="rounded-md px-3 py-1 font-semibold"
                style={form.mode === k ? { background: "var(--color-accent)", color: "#061021" } : { background: "var(--surface-2)", color: "var(--muted)" }}>{v}</button>
            ))}
          </div>
          {form.mode === "once"
            ? <Field label="Tarih ve saat"><input type="datetime-local" className="field" value={form.date} onChange={(e) => setForm({ ...form, date: e.target.value })} /></Field>
            : <>
              <Field label="Saat"><input type="time" className="field" value={form.time} onChange={(e) => setForm({ ...form, time: e.target.value })} /></Field>
              <div className="flex gap-1.5 pb-2">
                {DAY.map((l, i) => {
                  const on = form.days.includes(i + 1);
                  return <button key={l} onClick={() => setForm({ ...form, days: on ? form.days.filter((d) => d !== i + 1) : [...form.days, i + 1].sort() })}
                    className="rounded-md px-2 py-1 text-[11px] font-semibold" style={on ? { background: "var(--color-accent)", color: "#061021" } : { background: "var(--surface-2)", color: "var(--muted)" }}>{l}</button>;
                })}
              </div>
              <div className="text-[11px] muted">Gün seçilmezse her gün çalışır.</div>
            </>}
          <button className="btn btn-primary mt-3" onClick={add} disabled={form.action === "start_download" && !form.targetId}><Plus size={15} /> Ekle</button>
        </div>
      </div>
      <div className="card mt-4 p-5">
        <Field label="Tüm indirmeler bitince" hint="Bu seçim yalnızca bu oturum için geçerlidir. İşlemden önce 60 saniyelik, iptal edilebilir bir geri sayım gösterilir.">
          <select className="field" value={after} onChange={(e) => { const v = e.target.value as AfterDone; setAfter(v); api.setAfterDone(v).catch((er) => setError(er.message)); }}>
            {Object.entries(AFTER).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
        </Field>
      </div>
      <div className="mt-4">
        <div className="mb-2 text-sm font-semibold">Zamanlanmış durumdaki indirmeler</div>
        <DownloadTable items={downloads.filter((d) => d.status === "scheduled")} live={live} onAction={onAction} emptyText="Zamanlanmış durumda indirme yok." />
      </div>
    </div>
  );
}
