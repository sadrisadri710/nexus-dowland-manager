import { useEffect, useState } from "react";
import { Loader2 } from "lucide-react";
import { Modal } from "./Modal";
import { StatusBadge, ProgressBar } from "./StatusBadge";
import { api } from "../lib/api";
import { bytes, dateTime, eta, percent, speed } from "../lib/format";
import type { DownloadDetail, ProbeResult } from "../lib/types";

const TABS = ["Genel", "Bağlantı", "Parçalar", "HTTP Başlıkları", "Geçmiş", "Hatalar"] as const;
const EVENTS: Record<string, string> = {
  added: "Eklendi", started: "Başladı", resumed: "Devam etti", paused: "Duraklatıldı", completed: "Tamamlandı",
  failed: "Hata", cancelled: "İptal edildi", restarted: "Yeniden başlatıldı", progress: "İlerleme kaydı",
  remote_changed: "Sunucudaki dosya değişti", queue_window_closed: "Kuyruk saati doldu",
};

function Row({ k, v }: { k: string; v: React.ReactNode }) {
  return <div className="flex gap-4 py-1.5 text-[13px]"><div className="w-40 shrink-0 muted">{k}</div><div className="min-w-0 break-all">{v ?? "—"}</div></div>;
}

export function DetailDialog({ id, onClose, categoryName }: { id: string; onClose: () => void; categoryName: (id: string) => string }) {
  const [tab, setTab] = useState<(typeof TABS)[number]>("Genel");
  const [d, setD] = useState<DownloadDetail | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [headers, setHeaders] = useState<ProbeResult | null>(null);
  const [hLoading, setHLoading] = useState(false);
  const [limitKb, setLimitKb] = useState<string>("");

  useEffect(() => {
    let alive = true;
    const load = () => api.detail(id).then((x) => { if (alive) { setD(x); setErr(null); } }).catch((e) => alive && setErr(e.message));
    load();
    const t = setInterval(load, 1000);
    return () => { alive = false; clearInterval(t); };
  }, [id]);
  useEffect(() => { if (d && limitKb === "") setLimitKb(String(Math.round(d.download.speedLimit / 1024))); }, [d, limitKb]);

  const fetchHeaders = async () => {
    if (!d) return;
    setHLoading(true);
    try { setHeaders(await api.probe(d.download.url)); } catch (e) { setErr((e as Error).message); } finally { setHLoading(false); }
  };

  if (!d) return <Modal title="Ayrıntılar" onClose={onClose}>{err ?? <Loader2 className="animate-spin" />}</Modal>;
  const x = d.download;
  const downloaded = d.live?.downloaded ?? x.downloaded;
  const total = d.live?.total ?? x.totalSize;
  const p = percent(downloaded, total);
  const sp = d.live?.speed ?? 0;
  return (
    <Modal title={x.fileName} onClose={onClose} width={760}>
      <div className="mb-4 flex items-center gap-3">
        <StatusBadge status={x.status} />
        <div className="flex-1"><ProgressBar value={p} status={x.status} /></div>
        <div className="w-14 text-right text-[12px] tabular-nums">{p == null ? "—" : `${p.toFixed(1)}%`}</div>
      </div>
      <div className="mb-4 flex gap-1 border-b hairline">
        {TABS.map((t) => (
          <button key={t} onClick={() => setTab(t)} className={`-mb-px border-b-2 px-3 py-2 text-[12px] font-semibold ${tab === t ? "border-accent" : "border-transparent muted"}`}>{t}</button>
        ))}
      </div>
      {err && <div className="mb-2 text-[12px] text-bad">{err}</div>}
      {tab === "Genel" && <div>
        <Row k="Dosya" v={d.fullPath} />
        <Row k="Boyut" v={bytes(total)} />
        <Row k="İndirilen" v={bytes(downloaded)} />
        <Row k="Hız" v={x.status === "downloading" ? speed(sp) : "—"} />
        <Row k="Kalan süre" v={x.status === "downloading" ? eta(total == null ? null : total - downloaded, sp) : "—"} />
        <Row k="Kategori" v={categoryName(x.category)} />
        <Row k="Eklenme" v={dateTime(x.createdAt)} />
        <Row k="Tamamlanma" v={x.completedAt ? dateTime(x.completedAt) : "—"} />
        <Row k="SHA-256" v={<span className="font-mono text-[11px]">{x.sha256 ?? "—"}</span>} />
        {x.expectedSha256 && <Row k="Beklenen SHA-256" v={<span className="font-mono text-[11px]">{x.expectedSha256}</span>} />}
        {x.error && <Row k="Hata" v={<span className="text-bad">{x.error}</span>} />}
      </div>}
      {tab === "Bağlantı" && <div>
        <Row k="Adres" v={x.url} />
        <Row k="Son adres" v={x.finalUrl} />
        <Row k="Devam ettirme" v={x.resumable ? "Destekleniyor (HTTP Range)" : "Desteklenmiyor"} />
        <Row k="Bağlantı sayısı" v={`${x.connections} (şu an aktif: ${d.live?.activeConnections ?? 0})`} />
        <Row k="ETag" v={x.etag} />
        <Row k="Last-Modified" v={x.lastModified} />
        <Row k="Referrer" v={x.referrer} />
        <Row k="Kaynak" v={x.source} />
        <div className="mt-3 flex items-end gap-2">
          <label className="flex-1 text-[12px]"><span className="muted">Bu dosya için hız limiti (KB/sn, 0 = sınırsız)</span>
            <input type="number" min={0} className="field mt-1" value={limitKb} onChange={(e) => setLimitKb(e.target.value)} />
          </label>
          <button className="btn btn-ghost" onClick={() => api.setLimit(x.id, Math.max(0, +limitKb || 0) * 1024).catch((e) => setErr(e.message))}>Uygula</button>
        </div>
      </div>}
      {tab === "Parçalar" && <div>
        {d.segments.length === 0 ? <div className="py-6 text-center text-[12px] muted">Parça bilgisi yok (indirme henüz başlamadı veya tamamlandı).</div> : <>
          {total ? (
            <div className="relative mb-4 h-5 w-full overflow-hidden rounded-md surface-2">
              {d.segments.map((s) => {
                const len = (s.end ?? total - 1) - s.start + 1;
                return <div key={s.idx} className="absolute top-0 h-full" style={{
                  left: `${(s.start / total) * 100}%`, width: `${(Math.min(s.downloaded, len) / total) * 100}%`,
                  background: s.status === "done" ? "var(--color-ok)" : s.status === "active" ? "var(--color-accent)" : "var(--color-violet)",
                }} />;
              })}
            </div>
          ) : null}
          <table className="w-full text-[12px]">
            <thead><tr className="text-left muted"><th className="py-1">#</th><th>Başlangıç</th><th>Bitiş</th><th>İndirilen</th><th>Durum</th></tr></thead>
            <tbody>{d.segments.map((s) => {
              const len = s.end == null ? null : s.end - s.start + 1;
              return <tr key={s.idx} className="border-t hairline tabular-nums">
                <td className="py-1">{s.idx + 1}</td><td>{bytes(s.start)}</td><td>{s.end == null ? "?" : bytes(s.end)}</td>
                <td>{bytes(s.downloaded)}{len ? ` (${Math.min(100, (s.downloaded / len) * 100).toFixed(0)}%)` : ""}</td>
                <td>{s.status === "done" ? "Bitti" : s.status === "active" ? <span className="text-accent">Aktif</span> : "Bekliyor"}</td>
              </tr>;
            })}</tbody>
          </table>
        </>}
      </div>}
      {tab === "HTTP Başlıkları" && <div>
        <button className="btn btn-ghost mb-3" onClick={fetchHeaders} disabled={hLoading}>{hLoading && <Loader2 size={14} className="animate-spin" />} Sunucudan başlıkları al</button>
        {headers && <table className="w-full font-mono text-[11px]"><tbody>
          {headers.headers.map(([k, v], i) => <tr key={i} className="border-t hairline"><td className="py-1 pr-4 align-top muted">{k}</td><td className="break-all">{v}</td></tr>)}
        </tbody></table>}
        <div className="mt-2 text-[11px] muted">Çerez ve yetkilendirme başlıkları güvenlik için gösterilmez.</div>
      </div>}
      {tab === "Geçmiş" && <ul className="text-[13px]">
        {d.history.map((h) => <li key={h.id} className="flex justify-between gap-3 border-t hairline py-1.5">
          <span>{EVENTS[h.event] ?? h.event}{h.detail ? <span className="muted"> · {h.detail}</span> : null}</span>
          <span className="shrink-0 text-[11px] muted">{dateTime(h.createdAt)}</span>
        </li>)}
      </ul>}
      {tab === "Hatalar" && (d.errors.length === 0 ? <div className="py-6 text-center text-[12px] muted">Hata kaydı yok.</div> :
        <ul className="text-[13px]">{d.errors.map((e) => <li key={e.id} className="border-t hairline py-1.5">
          <div className="flex justify-between"><span className="font-mono text-[11px] text-bad">{e.code}</span><span className="text-[11px] muted">{dateTime(e.createdAt)}</span></div>
          <div>{e.message}</div>
        </li>)}</ul>)}
    </Modal>
  );
}
