import { useEffect, useRef, useState } from "react";
import { getDeleteChoice, setDeleteChoice, type DeleteChoice } from "../lib/deleteChoice";
import { MenuEditor } from "../components/MenuEditor";
import { ThemePicker } from "../components/ThemePicker";
import { SEASONAL_ID, endSeasonal, setWallPrefs, useWallPrefs } from "../lib/wallpaper";
import { playChime } from "../lib/chime";
import { pushUndo, undoLast, useUndoCount } from "../lib/undo";
import { Check, FolderOpen, Plus, RotateCcw, Trash2 } from "lucide-react";
import { Modal } from "../components/Modal";
import { open, save as saveDialog } from "@tauri-apps/plugin-dialog";
import type { AppInfo, Category, Queue, Settings, SiteRule, ToolStatus, UpdateInfo } from "../lib/types";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api } from "../lib/api";
import { ErrorNote, Field, PageHeader, Toggle } from "../components/ui";
import { AdminPanel } from "../components/AdminPanel";
import { setAdminTab, useAdminTab } from "../lib/uiConfig";

const TABS = [
  ["general", "Genel"], ["menu", "Sol menü"], ["connection", "Bağlantı"], ["download", "İndirme"], ["speed", "Hız"],
  ["filetypes", "Dosya türleri"], ["browser", "Tarayıcı"], ["video", "Video siteleri"], ["proxy", "Proxy"], ["about", "Hakkında"], ["admin", "Yönetici"],
] as const;
type Tab = (typeof TABS)[number][0];

export function SettingsPage({ settings, info, onSaved, categories = [], queues = [], initialTab }: { initialTab?: string; settings: Settings; info: AppInfo | null; onSaved: (s: Settings) => void; categories?: Category[]; queues?: Queue[] }) {
  const wall = useWallPrefs();
  const adminOn = useAdminTab();
  const [tab, setTab] = useState<Tab>((TABS.some(([k]) => k === initialTab) ? initialTab : "general") as Tab);
  const [s, setS] = useState<Settings>(settings);
  const [error, setError] = useState<string | null>(null);
  const [ok, setOk] = useState(false);
  const [upd, setUpd] = useState<UpdateInfo | null>(null);
  const [checking, setChecking] = useState(false);
  const [rules, setRules] = useState<SiteRule[]>([]);
  const [proxyPass, setProxyPass] = useState("");
  const [proxyMsg, setProxyMsg] = useState<string | null>(null);
  const [newRule, setNewRule] = useState({ pattern: "", action: "exclude" });
  const [tools, setTools] = useState<ToolStatus | null>(null);
  const [toolBusy, setToolBusy] = useState(false);
  const [toolMsg, setToolMsg] = useState<string | null>(null);
  const loadTools = () => api.toolStatus().then(setTools).catch((e) => setError(e.message));
  useEffect(() => { if (tab === "video") loadTools(); }, [tab]);
  const [delChoice, setDelChoice] = useState<DeleteChoice>(getDeleteChoice());
  useEffect(() => {
    if (!toolBusy) return;
    const t = setInterval(loadTools, 1000);
    return () => clearInterval(t);
  }, [toolBusy]);
  const toolAction = (f: () => Promise<void>, done: string) => {
    setToolBusy(true); setToolMsg(null); setError(null);
    f().then(() => setToolMsg(done)).catch((e) => setToolMsg(`Başarısız: ${e.message}`)).finally(() => { setToolBusy(false); loadTools(); });
  };
  // Dışarıdan gelen ayar değişikliği (ör. içe aktarma) formu günceller; kendi kaydımızın yanıtı yazılan alanı ezmez.
  const sentRef = useRef<string>(JSON.stringify(settings));
  useEffect(() => { const j = JSON.stringify(settings); if (j !== sentRef.current) { sentRef.current = j; setS(settings); } }, [settings]);
  const loadRules = () => api.listSiteRules().then(setRules).catch((e) => setError(e.message));
  useEffect(() => { loadRules(); }, []);

  // Değişiklikler anında (yazı alanlarında 600 ms sonra) kaydedilir; Kaydet düğmesi yok.
  const saving = useRef<Promise<unknown>>(Promise.resolve());
  useEffect(() => {
    const j = JSON.stringify(s);
    if (j === sentRef.current) return;
    const t = setTimeout(() => {
      const prev = sentRef.current;
      sentRef.current = j;
      saving.current = saving.current.then(() => api.saveSettings(s)).then((saved) => {
        setError(null); onSaved(saved as Settings); setOk(true); setTimeout(() => setOk(false), 1500);
      }).catch((e) => { sentRef.current = prev; setS(JSON.parse(prev)); setError(`Kaydedilemedi: ${(e as Error).message}`); });
    }, 600);
    return () => clearTimeout(t);
  }, [s]);
  // Sayfadan çıkılırken bekleyen değişiklik hemen kaydedilir (600 ms beklemesi yüzünden kaybolmasın).
  const latest = useRef(s);
  latest.current = s;
  useEffect(() => () => {
    const j = JSON.stringify(latest.current);
    if (j !== sentRef.current) { sentRef.current = j; api.saveSettings(latest.current).then((saved) => onSaved(saved)).catch(() => {}); }
  }, []);
  const undoCount = useUndoCount();
  const [confirmPatch, setConfirmPatch] = useState<{ text: string; apply: () => void } | null>(null);
  const applySet = <K extends keyof Settings>(k: K, patch: Partial<Settings[K]>) => setS((p) => {
    pushUndo(`${String(k)}:${Object.keys(patch).sort().join(",")}`, () => setS((cur) => ({ ...cur, [k]: { ...cur[k], ...Object.fromEntries(Object.keys(patch).map((f) => [f, (p[k] as Record<string, unknown>)[f]])) } })));
    return { ...p, [k]: { ...p[k], ...patch } };
  });
  const set = <K extends keyof Settings>(k: K, patch: Partial<Settings[K]>) => {
    const why = importantChange(s, k, patch as Record<string, unknown>);
    if (why) setConfirmPatch({ text: why, apply: () => applySet(k, patch) });
    else applySet(k, patch);
  };
  const pickDir = async (key: "defaultDir" | "tempDir") => {
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir === "string") set("download", { [key]: dir });
  };
  const addRule = async () => {
    setError(null);
    try { await api.addSiteRule(newRule.pattern, newRule.action); setNewRule({ ...newRule, pattern: "" }); loadRules(); }
    catch (e) { setError((e as Error).message); }
  };
  const later = (txt: string) => <span className="ml-2 rounded bg-[var(--surface-2)] px-1.5 py-0.5 text-[10px] font-semibold text-wait">{txt}</span>;

  return (
    <div>
      <PageHeader
        title="Ayarlar"
        subtitle="Tüm ayarlar yerel veritabanında kalıcı olarak saklanır."
        actions={
          <div className="flex gap-2">
            <span className={`self-center text-[12px] muted transition-opacity ${ok ? "opacity-100" : "opacity-0"}`}><Check size={13} className="mr-1 inline" />Kaydedildi</span>
            <button className="btn btn-ghost" disabled={undoCount === 0} onClick={undoLast} title="Son değişikliği geri al"><RotateCcw size={15} /> Geri al</button>
          </div>
        }
      />
      <ErrorNote message={error} />
      <div className="flex gap-5">
        <div className="w-44 shrink-0 space-y-0.5">
          {TABS.filter(([id]) => id !== "admin" || adminOn).map(([id, label]) => (
            <button key={id} onClick={() => setTab(id)}
              className={`w-full rounded-lg px-3 py-2 text-left text-[13px] font-medium ${tab === id ? "surface-2" : "muted hover:bg-[var(--surface-2)]"}`}>
              {label}
            </button>
          ))}
        </div>
        <div className="card min-w-0 flex-1 divide-y divide-[var(--border)] px-6 py-3 fade-in" key={tab}>
          {tab === "general" && <>
            <Field label="Görsel tema (arka plan)">
              <ThemePicker />
            </Field>
            <div className="flex items-start gap-3">
              <div className="flex-1"><Toggle checked={s.general.seasonalThemes} onChange={(v) => set("general", { seasonalThemes: v })} label="Dönem temalarını öner" hint="Yılbaşı, bayram gibi dönemlerde geçici bir tema önerilir; kabul ederseniz dönem bitince eski temanız geri gelir." /></div>
              {wall.seasonal
                ? <div className="mt-1 flex flex-wrap gap-2">
                    {wall.id !== SEASONAL_ID && <button type="button" className="btn btn-primary" onClick={() => setWallPrefs({ id: SEASONAL_ID })}>{wall.seasonal.name} temasını aç</button>}
                    <button type="button" className="btn btn-ghost" onClick={() => void endSeasonal()}>{wall.seasonal.name}: şimdi bitir</button>
                    {s.general.seasonalThemes && <button type="button" className="btn btn-ghost" onClick={() => window.dispatchEvent(new Event("nexus:seasonal-offer"))}>Dönem temalarını göster</button>}
                  </div>
                : s.general.seasonalThemes && <button type="button" className="btn btn-ghost mt-1" onClick={() => window.dispatchEvent(new Event("nexus:seasonal-offer"))}>Dönem temalarını göster</button>}
            </div>
            <Field label="Klasik tema (görsel seçilmediğinde)">
              <select className="field" value={s.general.theme} onChange={(e) => set("general", { theme: e.target.value as Settings["general"]["theme"] })}>
                <option value="dark">Koyu</option><option value="light">Açık</option><option value="system">Sistem</option>
              </select>
            </Field>
            <Field label="Dil">
              <select className="field" value={s.general.language} onChange={(e) => set("general", { language: e.target.value })}>
                <option value="tr">Türkçe</option><option value="en">English</option>
              </select>
            </Field>
            <Field label="İndirmeyi silerken">
              <select className="field" value={delChoice} onChange={(e) => { const v = e.target.value as DeleteChoice; setDeleteChoice(v); setDelChoice(v); }}>
                <option value="ask">Her seferinde sor</option>
                <option value="list">Sormadan yalnızca listeden sil</option>
                <option value="file">Sormadan dosyayla birlikte sil (Geri Dönüşüm Kutusu'na)</option>
              </select>
            </Field>
            <Toggle checked={s.general.launchOnStartup} onChange={(v) => set("general", { launchOnStartup: v })} label="Windows açılışında başlat" hint="Tepside küçültülmüş olarak başlar" />
            <Toggle checked={s.general.runInTray} onChange={(v) => set("general", { runInTray: v })} label="Sistem tepsisinde çalış" />
            <Toggle checked={s.general.closeToTray} onChange={(v) => set("general", { closeToTray: v })} label="Kapatınca tepsiye küçült" />
            <Toggle checked={s.general.preventSleep} onChange={(v) => set("general", { preventSleep: v })} label="İndirme sürerken uyku modunu engelle" />
            <Toggle checked={s.general.notifications} onChange={(v) => set("general", { notifications: v })} label="Bildirimler" />
            <Toggle checked={s.general.notifyOnComplete} onChange={(v) => set("general", { notifyOnComplete: v })} label="İndirme bitince bildir" />
            <Toggle checked={s.general.notifyOnError} onChange={(v) => set("general", { notifyOnError: v })} label="Hata olunca bildir" />
            <Toggle checked={s.general.checkUpdates} onChange={(v) => set("general", { checkUpdates: v })} label="Açılışta güncellemeleri denetle" hint="Uygulama ve bileşenler için yeni sürüm varsa onayınızı sorar." />
            <Toggle checked={s.general.includePrerelease} onChange={(v) => set("general", { includePrerelease: v })} label="Test sürümlerini de öner" hint="Yeni özellikleri erken alırsınız; daha az denenmiş olabilir" />
          </>}
          {tab === "connection" && <>
            <Field label="Varsayılan bağlantı sayısı" hint="Her sunucu çok bağlantıda hızlanmaz; bazı sunucular bağlantı sayısını sınırlar.">
              <select className="field" value={s.connection.defaultConnections} onChange={(e) => set("connection", { defaultConnections: +e.target.value })}>
                {[1, 2, 4, 8, 16, 32].map((n) => <option key={n} value={n}>{n}</option>)}
              </select>
            </Field>
            <Field label="Maksimum eş zamanlı indirme"><input type="number" min={1} max={20} className="field" value={s.connection.maxConcurrentDownloads} onChange={(e) => set("connection", { maxConcurrentDownloads: +e.target.value })} /></Field>
            <Field label="Zaman aşımı (sn)"><input type="number" min={5} max={600} className="field" value={s.connection.timeoutSecs} onChange={(e) => set("connection", { timeoutSecs: +e.target.value })} /></Field>
            <Field label="Yeniden deneme sayısı" hint="0: yeniden denenmez."><input type="number" min={0} max={100} className="field" value={s.connection.maxRetries} onChange={(e) => set("connection", { maxRetries: +e.target.value })} /></Field>
            <Field label="Denemeler arası bekleme (sn)"><input type="number" min={1} className="field" value={s.connection.retryDelaySecs} onChange={(e) => set("connection", { retryDelaySecs: +e.target.value })} /></Field>
            <Field label="User-Agent" hint="Boş bırakılırsa uygulamanın varsayılanı kullanılır."><input className="field" value={s.connection.userAgent} onChange={(e) => set("connection", { userAgent: e.target.value })} /></Field>
          </>}
          {tab === "download" && <>
            <Field label="Varsayılan indirme klasörü" hint={info ? `Boşsa: ${info.defaultDownloadDir}` : undefined}>
              <div className="flex gap-2"><DirInput value={s.download.defaultDir} onCommit={(v) => set("download", { defaultDir: v })} /><button className="btn btn-ghost" onClick={() => pickDir("defaultDir")}><FolderOpen size={15} /></button></div>
            </Field>
            <Field label="Geçici dosya klasörü" hint={info ? `Boşsa: ${info.dataDir}/temp` : undefined}>
              <div className="flex gap-2"><DirInput value={s.download.tempDir} onCommit={(v) => set("download", { tempDir: v })} /><button className="btn btn-ghost" onClick={() => pickDir("tempDir")}><FolderOpen size={15} /></button></div>
            </Field>
            <Toggle checked={s.download.segmented} onChange={(v) => set("download", { segmented: v })} label="Çok parçalı indirme" />
            <Toggle checked={s.download.autoRetry} onChange={(v) => set("download", { autoRetry: v })} label="Otomatik yeniden deneme" />
            <Toggle checked={s.download.useCategoryFolders} onChange={(v) => set("download", { useCategoryFolders: v })} label="Kategori klasörlerini kullan" hint="Örn. .mp4 → Videolar" />
            <Toggle checked={s.download.verifySha256} onChange={(v) => set("download", { verifySha256: v })} label="Bitince SHA-256 hesapla" />
            <Field label="Dosya zaten varsa">
              <select className="field" value={s.download.overwritePolicy} onChange={(e) => set("download", { overwritePolicy: e.target.value as Settings["download"]["overwritePolicy"] })}>
                <option value="rename">Yeni ad ver (dosya (1).zip)</option><option value="overwrite">Üzerine yaz</option><option value="ask">Sor</option><option value="skip">Atla</option>
              </select>
            </Field>
            <Field label="İndirme tamamlanınca" hint={s.download.onComplete === "alert" ? "Kısa bir bildirim gösterilir ve iki notalık yumuşak bir ses çalar." : undefined}>
              <div className="flex items-center gap-3">
                <select className="field flex-1" value={s.download.onComplete} onChange={(e) => set("download", { onComplete: e.target.value, alertOnComplete: e.target.value === "alert" })}>
                  <option value="alert">Beni uyar</option><option value="open_folder">Klasörü aç</option><option value="open_file">Dosyayı aç</option><option value="none">Hiçbir şey yapma</option>
                </select>
                {s.download.onComplete === "alert" && <button type="button" className="btn btn-ghost" onClick={() => playChime()}>Sesi dene</button>}
              </div>
            </Field>
          </>}
          {tab === "speed" && <>
            <Field label="Genel hız limiti (KB/sn)" hint="0: sınırsız."><input type="number" min={0} className="field" value={Math.round(s.speed.globalLimit / 1024)} onChange={(e) => set("speed", { globalLimit: +e.target.value * 1024 })} /></Field>
            <Toggle checked={s.speed.altEnabled} onChange={(v) => set("speed", { altEnabled: v })} label="Alternatif hız profili" hint="Belirtilen saatler arasında aşağıdaki limit uygulanır." />
            <Field label="Alternatif limit (KB/sn)" hint="0: sınırsız."><input type="number" min={0} className="field" value={Math.round(s.speed.altLimit / 1024)} onChange={(e) => set("speed", { altLimit: +e.target.value * 1024 })} /></Field>
            <div className="grid grid-cols-2 gap-3">
              <Field label="Başlangıç"><input type="time" className="field" value={s.speed.altStart} onChange={(e) => set("speed", { altStart: e.target.value })} /></Field>
              <Field label="Bitiş"><input type="time" className="field" value={s.speed.altEnd} onChange={(e) => set("speed", { altEnd: e.target.value })} /></Field>
            </div>
          </>}
          {tab === "filetypes" && <>
            <Field label="Tarayıcıdan yakalanacak uzantılar" hint="Virgülle ayırın.">
              <textarea rows={3} className="field font-mono text-[12px]" value={s.browser.captureExtensions.join(", ")} onChange={(e) => set("browser", { captureExtensions: e.target.value.split(",").map((x) => x.trim().toLowerCase()).filter(Boolean) })} />
            </Field>
            <Field label="Hariç tutulacak uzantılar">
              <textarea rows={2} className="field font-mono text-[12px]" value={s.browser.excludedExtensions.join(", ")} onChange={(e) => set("browser", { excludedExtensions: e.target.value.split(",").map((x) => x.trim().toLowerCase()).filter(Boolean) })} />
            </Field>
            <div className="py-3 text-[12px] muted">Kategori–klasör eşleştirmeleri “Kategoriler” sayfasından düzenlenir.</div>
          </>}
          {tab === "browser" && <>
            <div className="flex items-center justify-between gap-3 py-2">
              <span className="text-[13px]">Tarayıcı eklentisi (Chrome, Edge, Brave)</span>
              <button className="btn btn-ghost" onClick={() => window.dispatchEvent(new Event("nexus:extension-setup"))}>Eklentiyi kur / bağlantıyı denetle</button>
            </div>
            <Toggle checked={s.browser.captureEnabled} onChange={(v) => set("browser", { captureEnabled: v })} label="Tarayıcı indirmelerini yakala" />
            <Toggle checked={s.browser.askBeforeDownload} onChange={(v) => set("browser", { askBeforeDownload: v })} label="İndirmeden önce onay iste" />
            <ListInput label="Yakalanacak uzantılar" hint="Virgülle ayırın, ör. zip, pdf, mp4." value={s.browser.captureExtensions} onCommit={(v) => set("browser", { captureExtensions: v })} />
            <ListInput label="Hiç yakalanmayacak uzantılar" hint="Boş bırakılabilir." value={s.browser.excludedExtensions} onCommit={(v) => set("browser", { excludedExtensions: v })} />
            <Field label="En küçük yakalama boyutu (KB)" hint="0: boyut sınırı yok, her dosya yakalanır."><input type="number" min={0} className="field" value={s.browser.minCaptureSizeKb} onChange={(e) => set("browser", { minCaptureSizeKb: +e.target.value })} /></Field>
            <div className="py-3">
              <div className="mb-2 text-[12px] font-semibold muted">Site kuralları (anında kaydedilir)</div>
              <div className="flex gap-2">
                <input className="field" placeholder="example.com veya *.example.com" value={newRule.pattern} onChange={(e) => setNewRule({ ...newRule, pattern: e.target.value })} />
                <select className="field !w-44" value={newRule.action} onChange={(e) => setNewRule({ ...newRule, action: e.target.value })}>
                  <option value="exclude">Hariç tut</option><option value="force">Her zaman yakala</option>
                </select>
                <button className="btn btn-ghost" disabled={!newRule.pattern.trim()} onClick={addRule}><Plus size={15} /></button>
              </div>
              <ul className="mt-2 text-[13px]">
                {rules.map((r) => (
                  <li key={r.id} className="flex items-center justify-between py-1.5">
                    <span className="font-mono">{r.pattern}</span>
                    <span className="flex items-center gap-3">
                      <span className={r.action === "exclude" ? "text-bad" : "text-ok"}>{r.action === "exclude" ? "Hariç" : "Zorunlu"}</span>
                      <button className="muted hover:text-bad" onClick={() => api.deleteSiteRule(r.id).then(loadRules)}><Trash2 size={14} /></button>
                    </span>
                  </li>
                ))}
              </ul>
            </div>
            <div className="py-3 text-[12px] muted">Chrome ve Edge bağlantısı{later("Aşama 4–5")}</div>
          </>}
          {tab === "video" && <>
            <Toggle label="Video siteleri desteği" checked={s.videoSites.enabled} onChange={(v) => set("videoSites", { enabled: v })} />
            <Toggle label="Gerekli bileşenleri otomatik kur" checked={s.videoSites.autoInstall} onChange={(v) => set("videoSites", { autoInstall: v })} />
            <Toggle label="Tarayıcı oturumunu kullan"
              hint="Bir siteye tarayıcınızda giriş yaptıysanız, yalnız hesabınızla açılan videolar da indirilebilir. Oturum bilgisi yalnız indirme sırasında kullanılır, sonra silinir. Tarayıcıdan gönderilen indirmelerde çalışır."
              checked={s.videoSites.useBrowserCookies} onChange={(v) => set("videoSites", { useBrowserCookies: v })} />
            <Field label="Varsayılan kalite">
              <select className="field" value={s.videoSites.defaultQuality} onChange={(e) => set("videoSites", { defaultQuality: e.target.value })}>
                <option value="best">En yüksek</option><option value="2160">En çok 2160p (4K)</option><option value="1440">En çok 1440p</option>
                <option value="1080">En çok 1080p</option><option value="720">En çok 720p</option><option value="480">En çok 480p</option><option value="audio">Yalnızca ses</option>
              </select>
            </Field>
            {tools && (!(tools.ytdlp && tools.ffmpeg && tools.jsRuntime) || tools.busy || toolBusy) && (
              <div className="mt-3 flex flex-wrap items-center gap-3 rounded-xl surface-2 p-3 text-[12px]">
                <span className="text-wait">{tools.busy || toolBusy ? "Bileşenler kuruluyor…" : "Video indirme için gerekli bileşenler eksik."}</span>
                {!(tools.busy || toolBusy) && <button className="btn btn-ghost" onClick={() => toolAction(api.installTools, "Bileşenler hazır.")}>Şimdi kur</button>}
              </div>
            )}
            <div className="flex flex-wrap items-center gap-2 py-3">
              <button className="btn btn-ghost" disabled={toolBusy} onClick={() => toolAction(api.updateYtdlp, "Bileşenler güncel.")}>Güncellemeleri denetle</button>
              {toolMsg && <span className="text-[12px] muted">{toolMsg}</span>}
            </div>
          </>}
          {tab === "proxy" && <>
            <Field label="Proxy türü">
              <select className="field" value={s.proxy.mode} onChange={(e) => set("proxy", { mode: e.target.value })}>
                <option value="none">Proxy yok</option><option value="system">Sistem ayarı</option><option value="http">HTTP</option><option value="https">HTTPS</option><option value="socks5">SOCKS5</option>
              </select>
            </Field>
            {!["none", "system"].includes(s.proxy.mode) && <>
              <div className="grid grid-cols-3 gap-3">
                <div className="col-span-2"><Field label="Sunucu"><input className="field" value={s.proxy.host} onChange={(e) => set("proxy", { host: e.target.value })} /></Field></div>
                <Field label="Port"><input type="number" className="field" value={s.proxy.port || ""} onChange={(e) => set("proxy", { port: +e.target.value })} /></Field>
              </div>
              <Field label="Kullanıcı adı"><input className="field" value={s.proxy.username} onChange={(e) => set("proxy", { username: e.target.value })} /></Field>
              <Field label="Parola" hint={s.proxy.hasPassword ? "Kayıtlı bir parola var. Değiştirmek için yenisini yazın." : "Parola Windows Kimlik Bilgisi Yöneticisi'nde saklanır, veritabanına yazılmaz."}>
                <div className="flex gap-2">
                  <input type="password" className="field" value={proxyPass} onChange={(e) => setProxyPass(e.target.value)} placeholder={s.proxy.hasPassword ? "••••••" : ""} />
                  <button className="btn btn-ghost" disabled={!proxyPass} onClick={() => api.setProxyPassword(proxyPass).then(() => { setProxyPass(""); set("proxy", { hasPassword: true }); setProxyMsg("Parola kaydedildi."); }).catch((e) => setError(e.message))}>Parolayı kaydet</button>
                </div>
              </Field>
            </>}
          </>}
          {tab === "proxy" && (
            <div className="flex items-center gap-3 py-3">
              <button className="btn btn-ghost" onClick={() => { setProxyMsg("Test ediliyor…"); api.testProxy(s).then((ms) => setProxyMsg(`Bağlantı başarılı (${ms} ms).`)).catch((e) => setProxyMsg(`Başarısız: ${e.message}`)); }}>Bağlantıyı test et</button>
              {proxyMsg && <span className="text-[12px] muted">{proxyMsg}</span>}
            </div>
          )}
          {tab === "admin" && adminOn && <AdminPanel info={info} onHide={() => { setAdminTab(false); setTab("general"); }} />}
          {tab === "menu" && <MenuEditor categories={categories} queues={queues} />}
          {tab === "about" && info && (
            <div className="space-y-1.5 py-3 text-[13px]">
              <div className="text-base font-bold">{info.productName} <span className="muted font-normal">v{info.version}</span></div>
              <div className="muted">Veri klasörü: <span className="font-mono" style={{ color: "var(--text)" }}>{info.dataDir}</span></div>
              <div className="muted">Veritabanı: <span className="font-mono" style={{ color: "var(--text)" }}>{info.dbPath}</span> (şema v{info.schemaVersion})</div>
              <div className="muted">Platform: {info.platform}</div>
              <InstallId />
              <details className="pt-2 text-[12px] muted">
                <summary className="cursor-pointer">Açık kaynak lisansları</summary>
                <p className="mt-1.5">Nexus aşağıdaki açık kaynak bileşenleri kullanır; her biri kendi lisansıyla dağıtılır:
                  Tauri (MIT / Apache-2.0), React (MIT), SQLite (kamu malı), yt-dlp (Unlicense), FFmpeg (LGPL / GPL), Deno (MIT).
                  Video ve birleştirme araçları ayrı programlar olarak, yalnız gerektiğinde ve kaynaklarından doğrulanarak indirilir.</p>
              </details>
              <div className="pt-2 text-[12px] muted">Sitelerin kullanım şartlarına ve içerik haklarına uymak kullanıcının sorumluluğundadır.</div>
              <div className="flex flex-wrap items-center gap-2 pt-3">
                <button className="btn btn-ghost" disabled={checking} onClick={() => {
                  setChecking(true); setError(null);
                  api.checkUpdate(s.general.includePrerelease).then(setUpd).catch((e) => setError(e.message)).finally(() => setChecking(false));
                }}>{checking ? "Denetleniyor…" : "Güncellemeleri denetle"}</button>
                {upd && !upd.available && <span className="muted">En güncel sürümü kullanıyorsunuz{upd.latest ? ` (yayındaki en yeni: v${upd.latest})` : ""}.</span>}
                {upd?.available && <>
                  <span>Yeni sürüm: <b>v{upd.latest}</b></span>
                  {upd.installerUrl && <button className="btn btn-primary" onClick={() => openUrl(upd.installerUrl!)}>Kurulumu indir</button>}
                  {upd.pageUrl && <button className="btn btn-ghost" onClick={() => openUrl(upd.pageUrl!)}>Sürüm notları</button>}
                </>}
              </div>
              <div className="flex gap-2 pt-4">
                <button className="btn btn-ghost" onClick={async () => {
                  const p = await saveDialog({ defaultPath: "nexus-yedek.json", filters: [{ name: "Nexus yedeği", extensions: ["json"] }] });
                  if (p) api.exportConfig(p).then(() => setOk(true)).catch((e) => setError(e.message));
                }}>Ayarları yedekle</button>
                <button className="btn btn-ghost" onClick={async () => {
                  const p = await open({ multiple: false, filters: [{ name: "Nexus yedeği", extensions: ["json"] }] });
                  if (typeof p === "string") api.importConfig(p).then((saved) => { onSaved(saved); setOk(true); }).catch((e) => setError(e.message));
                }}>Yedekten geri yükle</button>
              </div>
            </div>
          )}
        </div>
      </div>
      {confirmPatch && (
        <Modal title="Bu değişikliği onaylıyor musunuz?" onClose={() => setConfirmPatch(null)} width={460} footer={<>
          <button className="btn btn-ghost" autoFocus onClick={() => setConfirmPatch(null)}>Vazgeç</button>
          <button className="btn btn-primary" onClick={() => { confirmPatch.apply(); setConfirmPatch(null); }}>Onayla</button>
        </>}>
          <p className="text-[13px]">{confirmPatch.text}</p>
        </Modal>
      )}
    </div>
  );
}

/** Önemli (geri dönüşü zahmetli ya da güvenliği etkileyen) değişiklikler onay ister. */
function importantChange(s: Settings, k: keyof Settings, p: Record<string, unknown>): string | null {
  if (k === "videoSites" && p.enabled === false && s.videoSites.enabled) return "Video siteleri (YouTube vb.) desteği kapatılacak. Tarayıcıdaki video düğmesi çalışmaz.";
  if (k === "videoSites" && p.useBrowserCookies === true && !s.videoSites.useBrowserCookies) return "Video siteleri için tarayıcınızın çerezleri (oturumunuz) kullanılacak. Yalnız güvendiğiniz bilgisayarda açın.";
  if (k === "browser" && p.captureEnabled === false && s.browser.captureEnabled) return "Tarayıcıdan indirme yakalama kapatılacak. İndirmeler tarayıcının kendisine kalır.";
  return null;
}

/** Klasör alanı: yazarken kaydetmez; Enter'a basınca ya da alandan çıkınca bir kez kaydeder. */
function DirInput({ value, onCommit }: { value: string; onCommit: (v: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => { const v = draft.trim(); if (v !== value) onCommit(v); };
  return <input className="field" value={draft} placeholder="Otomatik" onChange={(e) => setDraft(e.target.value)} onBlur={commit} onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />;
}

/** Virgülle ayrılmış uzantı listesi; yazarken değil, alandan çıkınca ya da Enter'da kaydedilir. */
function ListInput({ label, hint, value, onCommit }: { label: string; hint?: string; value: string[]; onCommit: (v: string[]) => void }) {
  const joined = value.join(", ");
  const [draft, setDraft] = useState(joined);
  useEffect(() => setDraft(joined), [joined]);
  const commit = () => {
    const list = [...new Set(draft.split(/[\s,;]+/).map((x) => x.trim().toLowerCase().replace(/^\./, "")).filter((x) => /^[a-z0-9]{1,10}$/.test(x)))];
    if (list.join(", ") !== joined) onCommit(list); else setDraft(joined);
  };
  return (
    <Field label={label} hint={hint}>
      <input className="field" value={draft} onChange={(e) => setDraft(e.target.value)} onBlur={commit} onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />
    </Field>
  );
}

/** Hakkında: sorun bildirimlerinde görünen kurulum kimliği; kopyalanabilir, sıfırlanabilir. */
function InstallId() {
  const [id, setId] = useState<string | null>(null);
  const [ask, setAsk] = useState(false);
  useEffect(() => { api.reportInfo().then((r) => setId(r.id)).catch(() => {}); }, []);
  if (!id) return null;
  return (
    <div className="muted">
      Kullanıcı kimliği: <span className="font-mono" style={{ color: "var(--text)" }}>{id}</span>
      <button type="button" className="ml-2 text-[12px] hover:underline" onClick={() => void api.clipboardWrite(id)}>Kopyala</button>
      <button type="button" className="ml-2 text-[12px] hover:underline" onClick={() => setAsk(true)}>Sıfırla</button>
      <span className="ml-2 text-[11px]">Rastgeledir; yalnız sorun bildirimlerinizi ayırt etmeye yarar.</span>
      {ask && (
        <Modal title="Kimliği sıfırla" onClose={() => setAsk(false)} width={420} footer={<>
          <button className="btn btn-ghost" autoFocus onClick={() => setAsk(false)}>Vazgeç</button>
          <button className="btn btn-primary" onClick={() => { setAsk(false); api.resetInstallId().then(setId).catch(() => {}); }}>Sıfırla</button>
        </>}>
          <p className="text-[13px]">Yeni bir kimlik üretilir. Bundan sonraki bildirimleriniz eskileriyle eşleştirilemez.</p>
        </Modal>
      )}
    </div>
  );
}
