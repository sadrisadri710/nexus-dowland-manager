import { openReport } from "../components/ReportDialog";
import { useEffect, useState } from "react";
import { AlertTriangle, ArrowLeft, Trash2 } from "lucide-react";
import type { ErrorLog, FinishedEntry } from "../lib/types";
import { api } from "../lib/api";
import { bytes, dateTime } from "../lib/format";
import { ErrorNote, PageHeader } from "../components/ui";
import { Modal } from "../components/Modal";

const STATUS: Record<string, { label: string; cls: string }> = {
  completed: { label: "Tamamlandı", cls: "text-ok" },
  failed: { label: "Başarısız", cls: "text-bad" },
  cancelled: { label: "İptal edildi", cls: "muted" },
};

/** Geçmiş: biten indirmeler. "Hata kayıtları" düğmesi aynı panelde hata listesine geçer. */
export function History({ showErrors, onShowErrors }: { showErrors: boolean; onShowErrors: (v: boolean) => void }) {
  const [items, setItems] = useState<FinishedEntry[]>([]);
  const [errors, setErrors] = useState<ErrorLog[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<"history" | "errors" | null>(null);
  const load = () => {
    api.finishedLog().then(setItems).catch((e) => setErr(e.message));
    api.recentErrors().then(setErrors).catch((e) => setErr(e.message));
  };
  useEffect(load, []);

  const clear = async () => {
    const what = confirm;
    setConfirm(null);
    try { if (what === "history") await api.clearFinishedLog(); else await api.clearErrors(); load(); }
    catch (e) { setErr((e as Error).message); }
  };

  return (
    <div>
      <PageHeader
        title={showErrors ? "Hata kayıtları" : "Geçmiş"}
        subtitle={showErrors ? `${errors.length} kayıt` : `${items.length} biten indirme`}
        actions={
          <div className="flex gap-2">
            {showErrors
              ? <button className="btn btn-ghost" onClick={() => onShowErrors(false)}><ArrowLeft size={15} /> Geçmişe dön</button>
              : <button className="btn btn-ghost" onClick={() => onShowErrors(true)}><AlertTriangle size={15} /> Hata kayıtları{errors.length > 0 && <span className="ml-1 rounded-full px-1.5 text-[11px] text-bad" style={{ background: "color-mix(in srgb, var(--color-bad) 14%, transparent)" }}>{errors.length}</span>}</button>}
            <button className="btn btn-danger" disabled={showErrors ? errors.length === 0 : items.length === 0} onClick={() => setConfirm(showErrors ? "errors" : "history")}>
              <Trash2 size={15} /> {showErrors ? "Hata kayıtlarını temizle" : "Geçmişi temizle"}
            </button>
          </div>
        }
      />
      <ErrorNote message={err} />
      <div className="card p-5">
        {showErrors ? (
          errors.length === 0 ? <div className="py-10 text-center text-[12px] muted">Hata kaydı yok.</div> : (
            <ul className="divide-y divide-[var(--border)] text-[13px]">
              {errors.map((e) => (
                <li key={e.id} className="py-2">
                  <div className="flex items-center justify-between gap-2"><span className="font-mono text-[11px] text-bad">{e.code}</span><span className="flex-1" />
                    <button type="button" className="text-[11px] muted hover:underline" onClick={() => openReport({ errors: [`${e.code}: ${plain(e.message)}`] })}>Bildir</button>
                    <span className="text-[11px] muted">{dateTime(e.createdAt)}</span></div>
                  <div>{plain(e.message)}</div>
                </li>
              ))}
            </ul>
          )
        ) : (
          items.length === 0 ? <div className="py-10 text-center text-[12px] muted">Geçmiş boş.</div> : (
            <ul className="divide-y divide-[var(--border)] text-[13px]">
              {items.map((d) => {
                const st = STATUS[d.status] ?? { label: d.status, cls: "muted" };
                return (
                  <li key={d.id} className="flex items-center justify-between gap-3 py-2">
                    <span className="truncate">{d.fileName}</span>
                    <span className="flex shrink-0 items-center gap-3 text-[12px]">
                      <span className={st.cls}>{st.label}</span>
                      <span className="muted tabular-nums">{bytes(d.bytes)} · {dateTime(d.finishedAt)}</span>
                    </span>
                  </li>
                );
              })}
            </ul>
          )
        )}
      </div>
      {confirm && (
        <Modal title={confirm === "history" ? "Geçmişi temizle" : "Hata kayıtlarını temizle"} onClose={() => setConfirm(null)} width={440} footer={<>
          <button className="btn btn-ghost" autoFocus onClick={() => setConfirm(null)}>Vazgeç</button>
          <button className="btn btn-danger" onClick={clear}>Temizle</button>
        </>}>
          <p className="text-[13px]">{confirm === "history"
            ? "Geçmiş listesi boşaltılacak. İndirme listeniz, indirilen dosyalar ve Genel Bakış grafiği etkilenmez."
            : "Bütün hata kayıtları silinecek. İndirmeler etkilenmez."}</p>
        </Modal>
      )}
    </div>
  );
}

/** Eski kayıtlarda geçen araç adlarını sade adlarla gösterir. */
function plain(m: string) {
  return m.replace(/yt-dlp'(?:yi|nin|ye)/gi, (x) => ({ "'yi": "video aracını", "'nin": "video aracının", "'ye": "video aracına" } as Record<string, string>)[x.slice(6).toLowerCase()] ?? "video aracı")
    .replace(/yt-dlp(\.exe)?/gi, "video aracı").replace(/ffmpeg/gi, "birleştirme aracı").replace(/\bdeno\b/gi, "yardımcı çalıştırıcı");
}
