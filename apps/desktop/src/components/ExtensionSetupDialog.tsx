import { useEffect, useState } from "react";
import { CheckCircle2, ClipboardCopy, ExternalLink, FolderOpen, Loader2 } from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Modal } from "./Modal";
import { api } from "../lib/api";
import type { ExtensionSetup } from "../lib/types";

const DISMISS_KEY = "nexus.extensionSetup.dismissed";
export const extensionSetupDismissed = () => localStorage.getItem(DISMISS_KEY) === "1";

/** Kurulumla gelen tarayıcı eklentisini birkaç tıkla yükletir; bağlanınca kendiliğinden haber verir. */
export function ExtensionSetupDialog({ onClose }: { onClose: () => void }) {
  const [info, setInfo] = useState<ExtensionSetup | null>(null);
  const [browser, setBrowser] = useState<string>("chrome");
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [opened] = useState(() => Date.now());

  useEffect(() => {
    let alive = true;
    const load = () => api.extensionSetup().then((r) => {
      if (!alive) return;
      setInfo(r);
      setBrowser((b) => (r.browsers.some((x) => x.id === b) ? b : r.browsers[0]?.id ?? b));
    }).catch((e) => setError(e.message));
    load();
    // Eklenti yüklenince bağlanır; durumu birkaç saniyede bir yenile.
    const t = setInterval(load, 2000);
    return () => { alive = false; clearInterval(t); };
  }, []);

  const b = info?.browsers.find((x) => x.id === browser);
  const page = b?.extensionsUrl ?? "chrome://extensions/";
  // Pencere açıldıktan sonra bir tarayıcıdan "merhaba" geldiyse eklenti yüklenmiş demektir.
  const connectedNow = !!info?.connected.some((c) => c.lastSeen && Date.parse(c.lastSeen) > opened - 2000);
  const anyConnected = !!info?.connected.length;

  const copyPath = async () => {
    if (!info?.path) return;
    await navigator.clipboard.writeText(info.path).catch(() => {});
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };
  const [urlCopied, setUrlCopied] = useState(false);
  // Tarayıcılar eklentiler sayfasını komut satırından açmaz: adresi panoya kopyalayıp tarayıcıyı açarız.
  const openPage = async () => {
    setError(null);
    await navigator.clipboard.writeText(page).catch(() => {});
    setUrlCopied(true);
    api.openExtensionsPage(browser).catch((e) => setError(e.message));
  };

  return (
    <Modal title="Tarayıcı eklentisini kur" onClose={onClose} width={600} footer={<>
      <button className="btn btn-ghost" onClick={() => { localStorage.setItem(DISMISS_KEY, "1"); onClose(); }}>Bir daha gösterme</button>
      <button className="btn btn-primary" onClick={onClose}>{connectedNow ? "Bitti" : "Sonra"}</button>
    </>}>
      {!info && !error && <div className="flex items-center gap-2 text-[13px] muted"><Loader2 size={14} className="animate-spin" /> Hazırlanıyor…</div>}
      {error && <div className="mb-2 text-[13px] text-bad">{error}</div>}
      {info && <div className="space-y-3 text-[13px]">
        {connectedNow
          ? <div className="flex items-center gap-2 rounded-xl surface-2 p-3 text-ok"><CheckCircle2 size={18} /> Eklenti bağlandı. Tarayıcıdaki indirmeler artık Nexus'a gelecek.</div>
          : anyConnected && <div className="rounded-xl surface-2 p-3 muted">Bağlı tarayıcılar: {info.connected.map((c) => c.browser).join(", ")}. Başka bir tarayıcıya da kurabilirsiniz.</div>}
        <p className="muted">
          Eklenti, tarayıcıdaki indirmeleri ve videoları Nexus'a aktarır. Chrome, mağaza dışındaki eklentileri yalnızca kullanıcının kendisinin yüklemesine izin verir;
          bu yüzden aşağıdaki adımlar bir kez gerekir. Nexus güncellendikçe eklenti de kendiliğinden güncellenir.
        </p>
        {info.storeExtensionId && <p className="muted">Mağaza sürümü kuruluysa tarayıcı açılışta "Eklenti eklendi" diye sorar; <b>Etkinleştir</b> demeniz yeterlidir.</p>}
        {!info.path && <div className="text-wait">Bu derlemede eklenti paketlenmemiş (geliştirme sürümü).</div>}
        {info.path && <>
          {info.browsers.length > 1 && <div className="flex gap-2">
            {info.browsers.map((x) => <button key={x.id} className={`btn ${x.id === browser ? "btn-primary" : "btn-ghost"}`} onClick={() => setBrowser(x.id)}>{x.name}</button>)}
          </div>}
          {info.browsers.length === 0 && <div className="text-wait">Chrome, Edge veya Brave bulunamadı. Tarayıcınızın adres çubuğuna <span className="font-mono">chrome://extensions</span> yazarak devam edebilirsiniz.</div>}
          <ol className="list-decimal space-y-2 pl-5">
            <li>
              <button className="btn btn-primary" disabled={!b} onClick={openPage}><ExternalLink size={14} /> {b ? `${b.name}'u aç, adresi kopyala` : "Tarayıcıyı aç"}</button>
              <div className="mt-1 muted">
                Açılan pencerede adres çubuğuna <b>Ctrl+V</b> yapıp <b>Enter</b>'a basın{urlCopied ? " (adres panoda)" : ""}. Adres: <span className="font-mono">{page}</span>
              </div>
            </li>
            <li>Sağ üstteki <b>Geliştirici modu</b> anahtarını açın.</li>
            <li>
              <b>Yolu kopyala</b>'ya, ardından <b>Paketlenmemiş öğe yükle</b>'ye basın; açılan pencerenin adres çubuğuna yolu yapıştırın (<b>Ctrl+V</b>) ve <b>Klasör seç</b>'e basın.
              <div className="mt-1 flex items-center gap-2">
                <span className="truncate font-mono text-[11px] muted" title={info.path}>{info.path}</span>
                <button className="btn btn-ghost" onClick={copyPath}><ClipboardCopy size={14} /> {copied ? "Kopyalandı" : "Yolu kopyala"}</button>
                <button className="btn btn-ghost" onClick={() => revealItemInDir(info.path! + "/manifest.json").catch(() => {})}><FolderOpen size={14} /></button>
              </div>
            </li>
          </ol>
          {!connectedNow && <div className="flex items-center gap-2 muted"><Loader2 size={13} className="animate-spin" /> Eklentinin bağlanması bekleniyor…</div>}
        </>}
      </div>}
    </Modal>
  );
}
