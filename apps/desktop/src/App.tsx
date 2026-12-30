import { ReportDialog, type ReportPrefill } from "./components/ReportDialog";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { setAdminTab, useUiConfig } from "./lib/uiConfig";
import { MonitorX, Pause, Play, Trash2 } from "lucide-react";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { DetailDialog } from "./components/DetailDialog";
import { NewDownloadDialog } from "./components/NewDownloadDialog";
import { Modal } from "./components/Modal";
import { ExtensionSetupDialog, extensionSetupDismissed } from "./components/ExtensionSetupDialog";
import type { RowAction } from "./components/DownloadTable";
import { ITEMS, Sidebar, type View } from "./components/Sidebar";
import { getNavPrefsNow, orderedIds, setNavPrefs, useNavPrefs } from "./lib/navPrefs";
import { TopBar } from "./components/TopBar";
import { DownloadTable } from "./components/DownloadTable";
import { PageHeader } from "./components/ui";
import { Overview } from "./pages/Overview";
import { Categories } from "./pages/Categories";
import { Queues } from "./pages/Queues";
import { History } from "./pages/History";
import { TitleBar } from "./components/TitleBar";
import { Scheduler } from "./pages/Scheduler";
import { SettingsPage } from "./pages/SettingsPage";
import { api, inTauri, onAfterDone, onDownloadAlert, onEngine, onExternalAdd, type ExternalAdd } from "./lib/api";
import { playChime } from "./lib/chime";
import { getDeleteChoice, setDeleteChoice } from "./lib/deleteChoice";
import { apply as applyWallpaper, initWallpaper, markSeasonalAsked, seasonalAsked, setWallPrefs, startSeasonal, useWallPrefs, wallMode } from "./lib/wallpaper";
import { setLanguage, t } from "./lib/i18n";
import type { UpdateInfo, SeasonalTheme, AfterDone, AppInfo, Category, Download, LiveProgress, Queue, Settings, Stats } from "./lib/types";

const FILTERS: Partial<Record<View, (d: Download) => boolean>> = {
  all: () => true,
  active: (d) => ["downloading", "probing", "retrying", "paused"].includes(d.status),
  completed: (d) => d.status === "completed",
  pending: (d) => d.status === "queued",
  scheduled: (d) => d.status === "scheduled",
  video: (d) => d.category === "video" || d.source === "video",
};

/** Kullanıcının eklediği sekmeler: "cat:<kategori>" ya da "queue:<kuyruk>". */
function viewFilter(view: View): ((d: Download) => boolean) | undefined {
  if (view.startsWith("cat:")) { const id = view.slice(4); return (d) => d.category === id; }
  if (view.startsWith("queue:")) { const id = view.slice(6); return (d) => d.queueId === id; }
  return FILTERS[view];
}

function resolveTheme(pref: string | undefined): "dark" | "light" {
  if (pref === "light" || pref === "dark") return pref;
  return window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

// Dönem temasındaki kar yağışı: sabit, rastgele görünen 28 tane (CSS ile canlandırılır).
const SNOW = Array.from({ length: 28 }, (_, i) => {
  const r = (n: number) => ((Math.sin(i * 12.9898 + n * 78.233) * 43758.5453) % 1 + 1) % 1;
  return { left: `${(r(1) * 100).toFixed(1)}%`, "--s": `${(2 + r(2) * 4).toFixed(1)}px`, "--d": `${(9 + r(3) * 12).toFixed(1)}s`, "--w": `${(-r(4) * 20).toFixed(1)}s`, "--x": `${((r(5) - 0.5) * 80).toFixed(0)}px`, opacity: 0.35 + r(6) * 0.5 } as React.CSSProperties;
});

export default function App() {
  const nav = useNavPrefs();
  const [settingsTab, setSettingsTab] = useState<string | undefined>(undefined);
  const [view, setView] = useState<View>(() => {
    const vis = orderedIds(ITEMS.map((i) => i.id), getNavPrefsNow()).filter((id) => !getNavPrefsNow().hidden.includes(id));
    return (vis.includes("all") ? "all" : vis[0] ?? "settings") as View;
  });
  const [query, setQuery] = useState("");
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [downloads, setDownloads] = useState<Download[]>([]);
  const [stats, setStats] = useState<Stats | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [pendingUpd, setPendingUpd] = useState<{ app: UpdateInfo | null; components: boolean } | null>(null);
  const [seasonOffer, setSeasonOffer] = useState<{ theme: SeasonalTheme; image: string; icon?: string | null }[] | null>(null);
  const [seasonPick, setSeasonPick] = useState(0);
  const [updating, setUpdating] = useState(false);
  const [categories, setCategories] = useState<Category[]>([]);
  const [queues, setQueues] = useState<Queue[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [live, setLive] = useState<Record<string, LiveProgress>>({});
  const liveRef = useRef(live);
  liveRef.current = live;
  const [totalSpeed, setTotalSpeed] = useState(0);
  const [newUrl, setNewUrl] = useState<string | null>(null);
  const [detailId, setDetailId] = useState<string | null>(null);
  const [toDelete, setToDelete] = useState<Download | null>(null);
  const [clearDone, setClearDone] = useState<Download[] | null>(null);
  const [historyErrors, setHistoryErrors] = useState(false);
  useEffect(() => onDownloadAlert(() => playChime()), []);
  const [rememberDelete, setRememberDelete] = useState(false);
  /** Siler; "dosyayla birlikte" yalnızca tamamlanmışta dosyaya dokunur (dosya Geri Dönüşüm Kutusu'na gider). */
  const doDelete = (d: Download, withFile: boolean) => {
    api.remove(d.id, withFile && d.status === "completed").then(reload).catch((e) => flash(e.message));
    if (withFile && d.status === "completed") flash("Dosya Geri Dönüşüm Kutusu'na taşındı.");
  };
  const confirmDelete = (withFile: boolean) => {
    if (!toDelete) return;
    if (rememberDelete) setDeleteChoice(withFile ? "file" : "list");
    doDelete(toDelete, withFile);
    setToDelete(null);
  };
  const [toast, setToast] = useState<string | null>(null);
  const [unseenErrors, setUnseenErrors] = useState(0);
  const [afterDone, setAfterDone] = useState<{ action: AfterDone; left: number } | null>(null);
  const [afterRev, setAfterRev] = useState(0);
  const [external, setExternal] = useState<ExternalAdd | null>(null);
  const [extSetup, setExtSetup] = useState(false);
  // İlk açılışta: hiçbir tarayıcı bağlanmadıysa eklenti kurulumunu öner.
  useEffect(() => {
    if (!inTauri || extensionSetupDismissed()) return;
    api.extensionSetup().then((r) => { if (r.path && r.connected.length === 0) setExtSetup(true); }).catch(() => {});
  }, []);
  useEffect(() => {
    const h = () => setExtSetup(true);
    window.addEventListener("nexus:extension-setup", h);
    return () => window.removeEventListener("nexus:extension-setup", h);
  }, []);
  const flash = (m: string) => { setToast(m); setTimeout(() => setToast(null), 2600); };

  const reload = useCallback(async () => {
    try {
      const [i, d, s, st, c, q] = await Promise.all([
        api.appInfo(), api.listDownloads(), api.stats(), api.getSettings(), api.listCategories(), api.listQueues(),
      ]);
      setInfo(i); setDownloads(d); setStats(s); setSettings(st); setCategories(c); setQueues(q);
      setError(null);
    } catch (e) { setError((e as Error).message); }
  }, []);

  useEffect(() => { if (inTauri) reload(); }, [reload]);

  // Açılışta bir kez güncelleme denetimi (ayarlardan kapatılabilir). Hata sessizce yok sayılır.
  const updateChecked = useRef(false);
  useEffect(() => {
    if (!settings || updateChecked.current || !settings.general.checkUpdates) return;
    updateChecked.current = true;
    api.checkAllUpdates(settings.general.includePrerelease).then((u) => { if (u.app || u.components) setPendingUpd(u); }).catch(() => {});
  }, [settings]);
  // Dönem teması (yılbaşı vb.): açılışta bir kez bakılır; her tema yalnız bir kez sorulur.
  const seasonChecked = useRef(false);
  useEffect(() => {
    if (!settings || seasonChecked.current || !settings.general.seasonalThemes) return;
    seasonChecked.current = true;
    api.seasonalTheme().then((list) => { const fresh = list.filter((o) => !seasonalAsked(o.theme.id)); if (fresh.length) { setSeasonPick(0); setSeasonOffer(fresh); } }).catch(() => {});
  }, [settings]);
  // Ayarlar'dan yeniden açma: daha önce "Hayır" denmiş ya da bitirilmiş olsa da dönemdeki temalar gösterilir.
  useEffect(() => {
    const open = () => api.seasonalTheme().then((list) => {
      if (list.length) { setSeasonPick(0); setSeasonOffer(list); } else flash("Şu an önerilecek bir dönem teması yok.");
    }).catch(() => flash("Dönem temaları alınamadı."));
    window.addEventListener("nexus:seasonal-offer", open);
    return () => window.removeEventListener("nexus:seasonal-offer", open);
  }, []);
  const ui = useUiConfig();
  const [report, setReport] = useState<ReportPrefill | null>(null);
  useEffect(() => {
    const f = (e: Event) => setReport((e as CustomEvent<ReportPrefill>).detail ?? {});
    window.addEventListener("nexus:report", f);
    return () => window.removeEventListener("nexus:report", f);
  }, []);
  const brandTitle = ui.brand.name.trim() ? [ui.brand.name.trim(), ui.brand.subtitle.trim()].filter(Boolean).join(" ") : (info?.productName ?? "Nexus Download Manager");
  useEffect(() => { document.title = brandTitle; }, [brandTitle]);
  const fmtDay = (d: string) => new Date(`${d}T12:00:00`).toLocaleDateString("tr-TR", { day: "numeric", month: "long" });
  const answerSeason = async (use: boolean) => {
    const list = seasonOffer;
    setSeasonOffer(null);
    if (!list?.length) return;
    for (const o of list) markSeasonalAsked(o.theme.id);
    if (!use) return;
    const o = list[Math.min(seasonPick, list.length - 1)];
    try { await startSeasonal(o.theme, o.image); } catch (e) { flash((e as Error).message); }
  };
  // Süren indirme varken sorulmaz; bitince sorulur.
  const busyNow = downloads.some((d) => ["downloading", "probing", "retrying"].includes(d.status));
  const applyUpd = async () => {
    if (!pendingUpd) return;
    setUpdating(true);
    try { await api.applyUpdates(pendingUpd.components, !!pendingUpd.app, !!settings?.general.includePrerelease); }
    catch (e) { flash((e as Error).message); setUpdating(false); setPendingUpd(null); }
  };

  // Motor olayları: canlı ilerleme ve durum değişiklikleri.
  const reloadTimer = useRef<number | null>(null);
  useEffect(() => onEngine((ev) => {
    if (ev.type === "progress") {
      setLive(Object.fromEntries(ev.items.map((i) => [i.id, i])));
      setTotalSpeed(ev.totalSpeed);
      return;
    }
    if (ev.type === "changed" && ev.status === "failed") {
      setUnseenErrors((n) => n + 1);
      if (ev.error) flash(ev.error);
    }
    if (ev.type === "changed") {
      // Satırı hemen güncelle; liste 250 ms sonra tazelenene kadar eski kayıt (0 B) görünmesin.
      const last = liveRef.current[ev.id];
      setDownloads((ds) => ds.map((d) => d.id !== ev.id ? d : {
        ...d, status: ev.status, error: ev.error ?? d.error,
        downloaded: Math.max(d.downloaded, last?.downloaded ?? 0),
        totalSize: d.totalSize ?? last?.total ?? null,
      }));
      if (!["downloading", "probing", "retrying"].includes(ev.status)) {
        setLive((l) => { const n = { ...l }; delete n[ev.id]; return n; });
      }
    }
    if (reloadTimer.current == null) {
      reloadTimer.current = window.setTimeout(() => { reloadTimer.current = null; reload(); }, 250);
    }
  }), [reload]);
  // Hiç aktif indirme kalmayınca hız sıfırlansın.
  useEffect(() => {
    if (!downloads.some((d) => ["downloading", "probing", "retrying"].includes(d.status))) { setLive({}); setTotalSpeed(0); }
  }, [downloads]);

  // "İndirmeler bitince" geri sayımı: kullanıcı iptal edebilir.
  // Tarayıcı uzantısından gelen indirme: onay penceresini aç.
  useEffect(() => onExternalAdd((e) => { setExternal(e); setNewUrl(e.url); }), []);
  // Uygulama tarayıcı tarafından başlatıldıysa olay arayüz hazır olmadan gelmiş olabilir.
  useEffect(() => { if (inTauri) api.pendingExternal().then((l) => { if (l.length) { setExternal(l[0]); setNewUrl(l[0].url); } }).catch(() => {}); }, []);
  useEffect(() => onAfterDone((action) => setAfterDone({ action, left: 60 })), []);
  useEffect(() => {
    if (!afterDone) return;
    if (afterDone.left <= 0) { api.performAfterDone().catch((e) => flash(e.message)); setAfterDone(null); return; }
    const t = setTimeout(() => setAfterDone((a) => a && { ...a, left: a.left - 1 }), 1000);
    return () => clearTimeout(t);
  }, [afterDone]);

  const pasteUrl = useCallback(async (fromShortcut = false) => {
    let text = "";
    try { text = (await api.clipboardRead()).trim(); } catch { /* pano okunamazsa boş aç */ }
    const ok = /^(https?|ftps?):\/\//i.test(text);
    if (fromShortcut && !ok) { flash("Panoda indirme bağlantısı yok."); return; }
    setNewUrl(ok ? text : "");
  }, []);
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement)?.closest("input,textarea,select");
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "y") { e.preventDefault(); setAdminTab(true); setSettingsTab("admin"); setView("settings"); return; }
      if (e.ctrlKey && e.key.toLowerCase() === "n") { e.preventDefault(); setNewUrl(""); }
      if (e.ctrlKey && e.key.toLowerCase() === "v" && !typing && newUrl === null) { e.preventDefault(); pasteUrl(true); }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [pasteUrl, newUrl]);

  const removeCompleted = async (withFiles: boolean) => {
    const ids = (clearDone ?? []).map((d) => d.id);
    setClearDone(null);
    try {
      const r = await api.removeMany(ids, withFiles);
      flash(r.failed.length ? `${r.removed} indirme silindi, ${r.failed.length} tanesi silinemedi: ${r.failed[0]}` : `${r.removed} tamamlanan indirme silindi.`);
    } catch (e) { flash((e as Error).message); }
    reload();
  };
  const onAction = async (a: RowAction, d: Download) => {
    try {
      switch (a) {
        case "start": await api.start(d.id); break;
        case "pause": await api.pause(d.id); break;
        case "cancel": await api.cancel(d.id); break;
        case "restart": await api.restart(d.id); break;
        case "delete": {
          const remembered = getDeleteChoice();
          if (remembered === "ask") { setRememberDelete(false); setToDelete(d); }
          else doDelete(d, remembered === "file");
          return;
        }
        case "details": setDetailId(d.id); return;
        case "copy": await api.clipboardWrite(d.url); flash("Adres panoya kopyalandı."); return;
        case "reveal": await revealItemInDir(`${d.saveDir}${d.saveDir.includes("\\") ? "\\" : "/"}${d.fileName}`); return;
      }
      reload();
    } catch (e) { flash((e as Error).message); }
  };

  const wall = useWallPrefs();
  useEffect(() => { void initWallpaper(); }, []);
  // Görsel tema seçiliyse onun açık/koyu kipi geçerlidir.
  const theme = wallMode() ?? resolveTheme(settings?.general.theme);
  useEffect(() => { document.documentElement.dataset.theme = theme; applyWallpaper(); }, [theme, wall]);
  useEffect(() => { if (settings) setLanguage(settings.general.language); }, [settings]);

  const toggleTheme = async () => {
    if (!settings) return;
    // Görsel tema açıkken düğme klasik temaya döner.
    if (wall.id) setWallPrefs({ id: "" });
    const next = { ...settings, general: { ...settings.general, theme: theme === "dark" ? "light" : "dark" } } as Settings;
    try { setSettings(await api.saveSettings(next)); } catch (e) { setError((e as Error).message); }
  };

  const filtered = useMemo(() => {
    const f = viewFilter(view) ?? (() => true);
    const q = query.trim().toLocaleLowerCase("tr");
    return downloads.filter((d) => f(d) && (!q || d.fileName.toLocaleLowerCase("tr").includes(q) || d.url.toLowerCase().includes(q)));
  }, [downloads, view, query]);

  const counts = useMemo(() => {
    const c: Partial<Record<View, number>> = {};
    for (const k of Object.keys(FILTERS) as View[]) c[k] = downloads.filter(FILTERS[k]!).length;
    for (const t of nav.custom) c[t.id as View] = downloads.filter(viewFilter(t.id as View)!).length;
    return c;
  }, [downloads, nav]);
  // Açık sekme menüden kaldırıldıysa ilk görünen sekmeye geç (Ayarlar, Geçmiş ve arama yine açılabilir).
  const visible = useMemo(() => orderedIds(ITEMS.map((i) => i.id), nav).filter((id) => !nav.hidden.includes(id)), [nav]);
  useEffect(() => {
    if (view === "settings" || view === "history" || visible.includes(view)) return;
    if (view.includes(":") && !nav.custom.some((c) => c.id === view)) setView((visible[0] as View) ?? "settings");
    else if (!view.includes(":") && nav.hidden.includes(view) && !query) setView((visible[0] as View) ?? "settings");
  }, [visible, view, nav, query]);
  // Silinen kategori/kuyruğun sekmesi menüden düşer.
  useEffect(() => {
    if (!categories.length || !queues.length) return;
    const keep = nav.custom.filter((c) => (c.kind === "cat" ? categories.some((x) => x.id === c.ref) : queues.some((x) => x.id === c.ref)));
    if (keep.length !== nav.custom.length) setNavPrefs({ ...nav, custom: keep }, "menu:prune");
  }, [categories, queues, nav]);
  const viewTitle = nav.names[view] || nav.custom.find((c) => c.id === view)?.name || (view.includes(":") ? "" : t(`nav.${view}` as never));

  if (!inTauri) {
    return (
      <div className="flex h-full items-center justify-center p-8" data-theme="dark">
        <div className="card max-w-md p-8 text-center">
          <MonitorX className="mx-auto text-accent" size={32} />
          <div className="mt-3 font-semibold">Masaüstü uygulaması gerekli</div>
          <p className="mt-2 text-[13px] muted">Bu arayüz gerçek verilerle yalnızca Nexus masaüstü uygulaması içinde çalışır. Sahte veri gösterilmez.</p>
        </div>
      </div>
    );
  }

  let content;
  if (view === "overview") content = <Overview stats={stats} downloads={downloads} totalSpeed={totalSpeed} />;
  else if (view === "categories") content = <Categories categories={categories} reload={reload} />;
  else if (view === "queues") content = <Queues queues={queues} reload={reload} />;
  else if (view === "scheduled") content = <Scheduler key={afterRev} queues={queues} downloads={downloads} live={live} onAction={onAction} />;
  else if (view === "history") content = <History showErrors={historyErrors} onShowErrors={setHistoryErrors} />;
  else if (view === "settings") content = settings && <SettingsPage key={settingsTab ?? "s"} initialTab={settingsTab} settings={settings} info={info} onSaved={setSettings} categories={categories} queues={queues} />;
  else content = (
    <div>
      <PageHeader title={viewTitle} subtitle={`${filtered.length} indirme`} actions={
        <div className="flex gap-2">
          <button className="btn btn-ghost" onClick={() => api.resumeAll().then(reload).catch((e) => flash(e.message))}><Play size={15} /> Tümünü sürdür</button>
          <button className="btn btn-ghost" onClick={() => api.pauseAll().then(reload).catch((e) => flash(e.message))}><Pause size={15} /> Tümünü duraklat</button>
          <button className="btn btn-danger" disabled={!filtered.some((d) => d.status === "completed")} onClick={() => setClearDone(filtered.filter((d) => d.status === "completed"))}><Trash2 size={15} /> Tamamlananları sil</button>
        </div>
      } />
      <DownloadTable items={filtered} live={live} onAction={onAction} emptyText={query ? t("list.noMatch") : t("list.empty")} />
    </div>
  );

  return (
    <div className="flex h-full flex-col">
      <div className="snowfall" aria-hidden>{SNOW.map((f, i) => <i key={i} style={f} />)}</div>
      {inTauri && <TitleBar title={brandTitle} />}
    <div className={`app-shell flex min-h-0 flex-1${inTauri ? " with-titlebar" : ""}${ui.layout.sidebar === "right" ? " flex-row-reverse" : ""}`}>
      <Sidebar onEditMenu={() => { setSettingsTab("menu"); setView("settings"); }} view={view} onChange={(v) => { if (v === "history") setHistoryErrors(false); if (v === "settings") setSettingsTab(undefined); setView(v); }} counts={counts} productName={info?.productName ?? "Nexus Download Manager"} />
      <div className="app-panel app-main flex min-w-0 flex-1 flex-col">
        <TopBar query={query} onQuery={(q) => { setQuery(q); if (q && viewFilter(view) == null) setView("all"); }}
          totalSpeed={totalSpeed} theme={theme} wallOn={!!wall.id} onToggleTheme={toggleTheme}
          onNew={() => setNewUrl("")} onPaste={() => pasteUrl()}
          notice={unseenErrors} onBell={() => { setUnseenErrors(0); setHistoryErrors(true); setView("history"); }} />
        <main className="flex-1 overflow-y-auto px-6 py-6">
          {update && (
            <div className="mb-4 flex flex-wrap items-center gap-3 rounded-lg border px-4 py-3 text-[13px]" style={{ borderColor: "var(--color-accent)" }}>
              <span>Yeni sürüm hazır: <b>v{update.latest}</b> (kullandığınız: v{update.current})</span>
              <span className="flex-1" />
              {update.installerUrl && <button className="btn btn-primary" onClick={() => openUrl(update.installerUrl!).catch((e) => flash(String(e)))}>Kurulumu indir</button>}
              {update.pageUrl && <button className="btn btn-ghost" onClick={() => openUrl(update.pageUrl!).catch((e) => flash(String(e)))}>Sürüm notları</button>}
              <button className="btn btn-ghost" onClick={() => setUpdate(null)}>Kapat</button>
            </div>
          )}
          {error && <div className="mb-4 rounded-lg border px-4 py-3 text-[13px] text-bad" style={{ borderColor: "var(--color-bad)" }}>{error}</div>}
          <div key={view} className="fade-in">{content}</div>
        </main>
      </div>
      {newUrl !== null && settings && (
        <NewDownloadDialog key={external?.token ?? "manual"} initialUrl={newUrl} external={external} queues={queues} settings={settings} onClose={() => { setNewUrl(null); setExternal(null); }} onAdded={() => { reload(); flash("İndirme eklendi."); }} />
      )}
      {detailId && <DetailDialog id={detailId} onClose={() => setDetailId(null)} categoryName={(c) => categories.find((x) => x.id === c)?.name ?? c} />}
      {toDelete && (
        <Modal title="İndirmeyi sil" onClose={() => setToDelete(null)} width={460} footer={<>
          <button className="btn btn-ghost" onClick={() => setToDelete(null)}>Vazgeç</button>
          <button className="btn btn-ghost" autoFocus onClick={() => confirmDelete(false)}>Yalnızca listeden sil</button>
          <button className="btn btn-danger" onClick={() => confirmDelete(true)}>Dosyayla birlikte sil</button>
        </>}>
          <p className="text-[13px]">“{toDelete.fileName}” listeden kaldırılacak. Yarım kalan geçici dosyası her iki durumda da silinir.
            {toDelete.status === "completed" ? " “Dosyayla birlikte sil” dosyayı Geri Dönüşüm Kutusu'na taşır." : " İndirme bitmediği için iki seçenek de aynı sonucu verir."}</p>
          <label className="mt-3 flex items-center gap-2 text-[13px]">
            <input type="checkbox" checked={rememberDelete} onChange={(e) => setRememberDelete(e.target.checked)} />
            Bundan sonra bu seçimi hatırla (Ayarlar &gt; Genel'den değiştirilebilir)
          </label>
        </Modal>
      )}
      {pendingUpd && !busyNow && (
        <Modal title="Güncelleme" onClose={() => { if (!updating) setPendingUpd(null); }} width={420} footer={<>
          <button className="btn btn-ghost" disabled={updating} onClick={() => setPendingUpd(null)}>Şimdi değil</button>
          <button className="btn btn-primary" autoFocus disabled={updating} onClick={applyUpd}>{updating ? "Güncelleniyor…" : "Güncelle"}</button>
        </>}>
          <p className="text-[13px]">{updating ? "Güncelleme yükleniyor; bitince Nexus kendiliğinden yeniden açılacak." : "Yeni güncelleme mevcut. Güncellensin mi?"}</p>
        </Modal>
      )}
      {report && <ReportDialog prefill={report} onClose={() => setReport(null)} onSent={() => { setReport(null); flash("Bildiriminiz gönderildi, teşekkürler."); }} />}
      {seasonOffer && !pendingUpd && (() => {
        const cur = seasonOffer[Math.min(seasonPick, seasonOffer.length - 1)];
        return (
          <Modal title={cur.theme.prompt || `${cur.theme.name} hazır`} onClose={() => answerSeason(false)} width={seasonOffer.length > 1 ? 620 : 460} footer={<>
            <button className="btn btn-ghost" onClick={() => answerSeason(false)}>Hayır</button>
            <button className="btn btn-primary" autoFocus onClick={() => answerSeason(true)}>Kullan</button>
          </>}>
            <div className="relative mb-3">
              <img src={cur.image} alt="" className="aspect-video w-full rounded-lg object-cover" />
              {seasonOffer.find((o) => o.icon)?.icon && <img src={seasonOffer.find((o) => o.icon)!.icon!} alt="" title="Dönem boyunca uygulama simgesi" className="absolute bottom-2 right-2 h-16 w-16 drop-shadow-lg" />}
            </div>
            {seasonOffer.length > 1 && (
              <div className="mb-3 grid gap-2" style={{ gridTemplateColumns: `repeat(${seasonOffer.length}, 1fr)` }}>
                {seasonOffer.map((o, i) => (
                  <button key={o.theme.id} type="button" onClick={() => setSeasonPick(i)} title={o.theme.name}
                    className={`overflow-hidden rounded-md border-2 ${i === seasonPick ? "border-[var(--color-accent)]" : "border-transparent opacity-75 hover:opacity-100"}`}>
                    <img src={o.image} alt={o.theme.name} className="aspect-video w-full object-cover" />
                  </button>
                ))}
              </div>
            )}
            <p className="text-[13px]">{seasonOffer.length > 1 ? "Beğendiğinizi seçin. " : ""}{fmtDay(cur.theme.ends)} tarihine kadar kullanılsın mı?</p>
            <p className="mt-1.5 text-[12px] muted">Süre bitince önceki temanız kendiliğinden geri gelir. Ayarlar'dan istediğiniz an bitirebilirsiniz.</p>
          </Modal>
        );
      })()}
      {clearDone && (
        <Modal title="Tamamlananları sil" onClose={() => setClearDone(null)} width={460} footer={<>
          <button className="btn btn-ghost" onClick={() => setClearDone(null)}>Vazgeç</button>
          <button className="btn btn-ghost" autoFocus onClick={() => removeCompleted(false)}>Yalnızca listeden sil</button>
          <button className="btn btn-danger" onClick={() => removeCompleted(true)}>Dosyalarla birlikte sil</button>
        </>}>
          <p className="text-[13px]">{clearDone.length} tamamlanan indirme listeden kaldırılacak. Geçmiş etkilenmez.
            “Dosyalarla birlikte sil” dosyaları Geri Dönüşüm Kutusu'na taşır.</p>
        </Modal>
      )}
      {afterDone && (
        <Modal title="İndirmeler tamamlandı" onClose={() => { setAfterDone(null); api.setAfterDone("none").then(() => setAfterRev((r) => r + 1)); }} width={440} footer={<>
          <button className="btn btn-ghost" onClick={() => { setAfterDone(null); api.setAfterDone("none").then(() => setAfterRev((r) => r + 1)); }}>İptal et</button>
          <button className="btn btn-danger" onClick={() => setAfterDone({ ...afterDone, left: 0 })}>Şimdi uygula</button>
        </>}>
          <p className="text-[13px]">
            {{ quit: "Uygulama kapatılacak", sleep: "Bilgisayar uyku moduna alınacak", shutdown: "Bilgisayar kapatılacak", none: "" }[afterDone.action]}:{" "}
            <span className="text-lg font-bold tabular-nums text-wait">{afterDone.left} sn</span>
          </p>
        </Modal>
      )}
      {extSetup && <ExtensionSetupDialog onClose={() => setExtSetup(false)} />}
      {toast && <div className="card fixed bottom-5 right-5 z-50 max-w-sm px-4 py-3 text-[13px] fade-in">{toast}</div>}
    </div>
    </div>
  );
}
