import { useState } from "react";
import { Plus, Save, Trash2 } from "lucide-react";
import type { Queue } from "../lib/types";
import { api } from "../lib/api";
import { ErrorNote, PageHeader, Toggle } from "../components/ui";

const DAY_LABELS = ["Pzt", "Sal", "Çar", "Per", "Cum", "Cmt", "Paz"];

export function Queues({ queues, reload }: { queues: Queue[]; reload: () => void }) {
  const [drafts, setDrafts] = useState<Record<string, Queue>>({});
  const [error, setError] = useState<string | null>(null);
  const get = (q: Queue) => drafts[q.id] ?? q;
  const edit = (q: Queue, patch: Partial<Queue>) => setDrafts((d) => ({ ...d, [q.id]: { ...get(q), ...patch } }));

  const run = async (fn: () => Promise<unknown>) => {
    setError(null);
    try { await fn(); reload(); } catch (e) { setError((e as Error).message); }
  };
  const save = (q: Queue) => run(async () => {
    await api.saveQueue(get(q));
    setDrafts((d) => { const n = { ...d }; delete n[q.id]; return n; });
  });
  const add = () => run(() => api.saveQueue({
    id: `q-${Date.now().toString(36)}`, name: "Yeni kuyruk", maxConcurrent: 2, speedLimit: 0,
    startTime: null, stopTime: null, days: [], enabled: true, builtin: false, sortOrder: queues.length,
  }));

  return (
    <div>
      <PageHeader
        title="Kuyruklar"
        subtitle="Her kuyruğun kendi eş zamanlı indirme sayısı, hız limiti ve çalışma saatleri olabilir."
        actions={<button className="btn btn-ghost" onClick={add}><Plus size={16} /> Kuyruk oluştur</button>}
      />
      <ErrorNote message={error} />
      <div className="grid gap-4 lg:grid-cols-2">
        {queues.map((q) => {
          const v = get(q);
          return (
            <div key={q.id} className="card p-5 fade-in">
              <div className="flex items-center gap-2">
                <input className="field !text-[14px] font-semibold" value={v.name} onChange={(e) => edit(q, { name: e.target.value })} />
                <button className="btn btn-ghost !px-2.5" disabled={!drafts[q.id]} onClick={() => save(q)} title="Kaydet"><Save size={15} /></button>
                <button className="btn btn-danger !px-2.5" disabled={q.builtin} onClick={() => run(() => api.deleteQueue(q.id))} title={q.builtin ? "Ana kuyruk silinemez" : "Sil"}><Trash2 size={15} /></button>
              </div>
              <div className="mt-3 grid grid-cols-2 gap-3 text-[12px]">
                <label>
                  <span className="muted">Eş zamanlı indirme</span>
                  <input type="number" min={1} max={20} className="field mt-1" value={v.maxConcurrent} onChange={(e) => edit(q, { maxConcurrent: +e.target.value })} />
                </label>
                <label>
                  <span className="muted">Hız limiti (KB/sn, 0 = sınırsız)</span>
                  <input type="number" min={0} className="field mt-1" value={Math.round(v.speedLimit / 1024)} onChange={(e) => edit(q, { speedLimit: +e.target.value * 1024 })} />
                </label>
                <label>
                  <span className="muted">Başlangıç saati</span>
                  <input type="time" className="field mt-1" value={v.startTime ?? ""} onChange={(e) => edit(q, { startTime: e.target.value || null })} />
                </label>
                <label>
                  <span className="muted">Bitiş saati</span>
                  <input type="time" className="field mt-1" value={v.stopTime ?? ""} onChange={(e) => edit(q, { stopTime: e.target.value || null })} />
                </label>
              </div>
              <div className="mt-3 flex gap-1.5">
                {DAY_LABELS.map((l, i) => {
                  const day = i + 1, on = v.days.includes(day);
                  return (
                    <button key={l} onClick={() => edit(q, { days: on ? v.days.filter((d) => d !== day) : [...v.days, day].sort() })}
                      className="rounded-md px-2 py-1 text-[11px] font-semibold"
                      style={on ? { background: "var(--color-accent)", color: "#061021" } : { background: "var(--surface-2)", color: "var(--muted)" }}>
                      {l}
                    </button>
                  );
                })}
              </div>
              <Toggle checked={v.enabled} onChange={(b) => edit(q, { enabled: b })} label="Kuyruk etkin" />
            </div>
          );
        })}
      </div>
    </div>
  );
}
