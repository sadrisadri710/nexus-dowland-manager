import { useEffect, useRef, useState } from "react";
import { FolderOpen, Loader2, Play, Clock } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { Modal } from "./Modal";
import { Field } from "./ui";
import { api, type ExternalAdd } from "../lib/api";
import { bytes, fileType } from "../lib/format";
import type { ProbeResult, Queue, Settings } from "../lib/types";

export function NewDownloadDialog({ initialUrl, queues, settings, onClose, onAdded, external }: {
  initialUrl: string; queues: Queue[]; settings: Settings; onClose: () => void; onAdded: () => void;
  external?: ExternalAdd | null;
}) {
  const [url, setUrl] = useState(initialUrl);
  const [info, setInfo] = useState<ProbeResult | null>(null);
  const [probing, setProbing] = useState(false);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [fileName, setFileName] = useState(external?.fileName ?? "");
  const isHls = external?.mediaKind === "hls" || external?.mediaKind === "dash";
  const isDash = external?.mediaKind === "dash";
  const [saveDir, setSaveDir] = useState("");
  const [connections, setConnections] = useState(settings.connection.defaultConnections);
  const [queueId, setQueueId] = useState("main");
  const [sha, setSha] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);

  // URL değiştikçe (gecikmeli) sunucudan dosya bilgilerini al.
  useEffect(() => {
    const u = url.trim();
    setInfo(null); setProbeError(null);
    if (!/^(https?|ftps?):\/\/\S+/i.test(u) || isHls) return;
    const my = ++seq.current;
    setProbing(true);
    const t = setTimeout(async () => {
      try {
        const r = await api.probe(u, external?.token, external?.referrer);
        if (my === seq.current) { setInfo(r); setFileName((f) => f || r.fileName); }
      } catch (e) {
        if (my === seq.current) setProbeError((e as Error).message);
      } finally {
        if (my === seq.current) setProbing(false);
      }
    }, 400);
    return () => clearTimeout(t);
  }, [url]);

  const pick = async () => {
    const d = await open({ directory: true, multiple: false });
    if (typeof d === "string") setSaveDir(d);
  };

  const submit = async (startPaused: boolean) => {
    setBusy(true); setError(null);
    try {
      await api.add({
        url: url.trim(), fileName: fileName.trim() || null, saveDir: saveDir.trim() || null,
        connections, queueId, expectedSha256: sha.trim() || null, startPaused,
        referrer: external?.referrer ?? null,
      }, external?.token);
      onAdded(); onClose();
    } catch (e) { setError((e as Error).message); } finally { setBusy(false); }
  };

  const validUrl = /^(https?|ftps?):\/\/\S+/i.test(url.trim());
  return (
    <Modal title={external ? (isHls ? `Tarayıcıdan video (${isDash ? "DASH" : "HLS"})` : "Tarayıcıdan indirme") : "Yeni indirme"} onClose={() => { if (external) api.discardPending(external.token); onClose(); }} width={620} footer={<>
      <button className="btn btn-ghost" onClick={() => { if (external) api.discardPending(external.token); onClose(); }}>İptal</button>
      <button className="btn btn-ghost" disabled={!validUrl || busy} onClick={() => submit(true)} title="Listeye ekle, sonra başlat"><Clock size={15} /> Daha sonra</button>
      <button className="btn btn-primary" disabled={!validUrl || busy} onClick={() => submit(false)}>
        {busy ? <Loader2 size={15} className="animate-spin" /> : <Play size={15} />} Başlat
      </button>
    </>}>
      <Field label="İndirme adresi (URL)">
        <input autoFocus className="field font-mono text-[12px]" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://…" />
      </Field>
      <div className="my-2 grid grid-cols-3 gap-3 rounded-xl surface-2 p-3 text-[12px]">
        <div><div className="muted">Boyut</div><div className="font-semibold">{probing ? "…" : info ? bytes(info.totalSize) : "—"}</div></div>
        <div><div className="muted">Tür</div><div className="font-semibold">{info ? `${fileType(info.fileName)}${info.mimeType ? ` · ${info.mimeType}` : ""}` : "—"}</div></div>
        <div><div className="muted">Devam ettirme</div><div className="font-semibold">{info ? (info.resumable ? <span className="text-ok">Destekleniyor</span> : <span className="text-wait">Desteklenmiyor (tek bağlantı)</span>) : "—"}</div></div>
      </div>
      {isHls && <div className="mb-2 text-[12px] muted">Akış parçaları indirilip tek dosyada birleştirilecek{isDash ? " (en yüksek kalitedeki görüntü ve ses)" : ""}. Toplam boyut indirme sırasında tahmin edilir.</div>}
      {probing && <div className="flex items-center gap-2 text-[12px] muted"><Loader2 size={13} className="animate-spin" /> Dosya bilgileri alınıyor…</div>}
      {probeError && <div className="text-[12px] text-wait">Bilgi alınamadı: {probeError}. Yine de eklenebilir.</div>}
      <Field label="Dosya adı"><input className="field" value={fileName} onChange={(e) => setFileName(e.target.value)} placeholder="Sunucudan alınacak" /></Field>
      <Field label="Kaydedilecek klasör" hint={settings.download.useCategoryFolders ? "Boş bırakılırsa dosya türüne göre kategori klasörü seçilir." : undefined}>
        <div className="flex gap-2">
          <input className="field" value={saveDir} onChange={(e) => setSaveDir(e.target.value)} placeholder="Otomatik" />
          <button className="btn btn-ghost" onClick={pick}><FolderOpen size={15} /></button>
        </div>
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Bağlantı sayısı" hint={info && !info.resumable ? "Sunucu Range desteklemediği için 1 bağlantı kullanılacak." : undefined}>
          <select className="field" value={connections} onChange={(e) => setConnections(+e.target.value)}>
            {[1, 2, 4, 8, 16, 32].map((n) => <option key={n} value={n}>{n}</option>)}
          </select>
        </Field>
        <Field label="Kuyruk">
          <select className="field" value={queueId} onChange={(e) => setQueueId(e.target.value)}>
            {queues.map((q) => <option key={q.id} value={q.id}>{q.name}</option>)}
          </select>
        </Field>
      </div>
      <Field label="Beklenen SHA-256 (isteğe bağlı)"><input className="field font-mono text-[11px]" value={sha} onChange={(e) => setSha(e.target.value)} placeholder="Doğrulama için" /></Field>
      {error && <div className="mt-2 text-[13px] text-bad">{error}</div>}
    </Modal>
  );
}
