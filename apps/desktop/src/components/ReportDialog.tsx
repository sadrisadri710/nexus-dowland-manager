import { useEffect, useState } from "react";
import { Copy, Send } from "lucide-react";
import { Modal } from "./Modal";
import { api } from "../lib/api";

export type ReportPrefill = { errors?: string[] };
/** Herhangi bir yerden "Sorun Bildir" penceresini açar (ör. hata kayıtlarındaki "Bildir"). */
export const openReport = (p: ReportPrefill = {}) => window.dispatchEvent(new CustomEvent<ReportPrefill>("nexus:report", { detail: p }));

const KINDS = [["hata", "Hata"], ["oneri", "Öneri"], ["diger", "Diğer"]] as const;

/** Sorun Bildir: kullanıcı yazar, gidecek metnin tamamını görür ve gönderir. */
export function ReportDialog({ prefill, onClose, onSent }: { prefill: ReportPrefill; onClose: () => void; onSent: () => void }) {
  const [kind, setKind] = useState<string>(prefill.errors?.length ? "hata" : "hata");
  const [message, setMessage] = useState("");
  const [withErrors, setWithErrors] = useState(!!prefill.errors?.length);
  const [info, setInfo] = useState<{ id: string; canSend: boolean } | null>(null);
  const [preview, setPreview] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const errors = withErrors ? prefill.errors ?? [] : [];

  useEffect(() => { api.reportInfo().then(setInfo).catch(() => setInfo(null)); }, []);
  useEffect(() => {
    const t = setTimeout(() => { api.reportPreview(kind, message, errors).then(setPreview).catch(() => {}); }, 150);
    return () => clearTimeout(t);
  }, [kind, message, withErrors]); // eslint-disable-line react-hooks/exhaustive-deps

  const tooShort = message.trim().length < 5;
  const send = async () => {
    setBusy(true); setError(null);
    try { await api.reportSend(kind, message, errors); onSent(); } catch (e) { setError(String((e as Error)?.message ?? e)); } finally { setBusy(false); }
  };
  const copy = async () => { try { await api.clipboardWrite(preview); setCopied(true); setTimeout(() => setCopied(false), 2000); } catch { /* yok say */ } };

  return (
    <Modal title="Sorun Bildir" onClose={onClose} width={560} footer={<>
      <button className="btn btn-ghost" onClick={() => void copy()} disabled={!preview}><Copy size={15} /> {copied ? "Kopyalandı" : "Kopyala"}</button>
      <span className="flex-1" />
      <button className="btn btn-ghost" onClick={onClose}>Vazgeç</button>
      {info?.canSend !== false && (
        <button className="btn btn-primary" disabled={busy || tooShort} onClick={() => void send()}><Send size={15} /> {busy ? "Gönderiliyor…" : "Gönder"}</button>
      )}
    </>}>
      <div className="space-y-3 text-[13px]">
        <div className="flex gap-2">
          {KINDS.map(([k, label]) => (
            <button key={k} type="button" className={`btn ${kind === k ? "btn-primary" : "btn-ghost"}`} onClick={() => setKind(k)}>{label}</button>
          ))}
        </div>
        <textarea className="field min-h-[120px] w-full" maxLength={2000} autoFocus placeholder="Ne oldu? Ne yapıyordunuz, ne bekliyordunuz? Kısaca anlatın."
          value={message} onChange={(e) => setMessage(e.target.value)} />
        {!!prefill.errors?.length && (
          <label className="flex items-center gap-2 text-[12px]">
            <input type="checkbox" checked={withErrors} onChange={(e) => setWithErrors(e.target.checked)} />
            Seçili hata kaydını ekle
          </label>
        )}
        <div>
          <div className="mb-1 text-[12px] font-semibold muted">Gönderilecek metin</div>
          <pre className="max-h-44 overflow-auto whitespace-pre-wrap rounded-lg surface-2 p-3 text-[11px]">{preview}</pre>
          <div className="mt-1 text-[11px] muted">
            Kimlik ({info?.id ?? "…"}) her kurulum için rastgele üretilir; adınızı ya da bilgisayar bilgilerinizi içermez.
            Adreslerin gizli kısımları ve Windows kullanıcı adınız metinden çıkarılır. Bildirim yalnız geliştiricinin gördüğü bir gruba gider.
          </div>
        </div>
        {info && !info.canSend && <div className="text-[12px] muted">Bildirim servisi henüz açılmadı. Metni kopyalayıp bize iletebilirsiniz.</div>}
        {error && <div className="text-[12px] text-bad">{error}</div>}
      </div>
    </Modal>
  );
}
