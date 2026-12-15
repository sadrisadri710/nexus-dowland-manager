import { useCallback, useEffect, useMemo, useState } from "react";
import { MonitorX } from "lucide-react";
import { Sidebar, type View } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { DownloadTable } from "./components/DownloadTable";
import { PageHeader } from "./components/ui";
import { Overview } from "./pages/Overview";
import { Categories } from "./pages/Categories";
import { Queues } from "./pages/Queues";
import { History } from "./pages/History";
import { SettingsPage } from "./pages/SettingsPage";
import { api, inTauri } from "./lib/api";
import { setLanguage, t } from "./lib/i18n";
import type { AppInfo, Category, Download, Queue, Settings, Stats } from "./lib/types";

const FILTERS: Partial<Record<View, (d: Download) => boolean>> = {
  all: () => true,
  active: (d) => ["downloading", "probing", "retrying", "paused"].includes(d.status),
  completed: (d) => d.status === "completed",
  pending: (d) => d.status === "queued",
  scheduled: (d) => d.status === "scheduled",
  video: (d) => d.category === "video" || d.source === "video",
};

function resolveTheme(pref: string | undefined): "dark" | "light" {
  if (pref === "light" || pref === "dark") return pref;
  return window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

export default function App() {
  const [view, setView] = useState<View>("overview");
  const [query, setQuery] = useState("");
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [downloads, setDownloads] = useState<Download[]>([]);
  const [stats, setStats] = useState<Stats | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [categories, setCategories] = useState<Category[]>([]);
  const [queues, setQueues] = useState<Queue[]>([]);
  const [error, setError] = useState<string | null>(null);
  // Gerçek hızlar Aşama 2'de motor olaylarından gelecek; o zamana dek boş.
  const speeds: Record<string, number> = {};
  const totalSpeed = 0;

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

  const theme = resolveTheme(settings?.general.theme);
  useEffect(() => { document.documentElement.dataset.theme = theme; }, [theme]);
  useEffect(() => { if (settings) setLanguage(settings.general.language); }, [settings]);

  const toggleTheme = async () => {
    if (!settings) return;
    const next = { ...settings, general: { ...settings.general, theme: theme === "dark" ? "light" : "dark" } } as Settings;
    try { setSettings(await api.saveSettings(next)); } catch (e) { setError((e as Error).message); }
  };

  const filtered = useMemo(() => {
    const f = FILTERS[view] ?? (() => true);
    const q = query.trim().toLocaleLowerCase("tr");
    return downloads.filter((d) => f(d) && (!q || d.fileName.toLocaleLowerCase("tr").includes(q) || d.url.toLowerCase().includes(q)));
  }, [downloads, view, query]);

  const counts = useMemo(() => {
    const c: Partial<Record<View, number>> = {};
    for (const k of Object.keys(FILTERS) as View[]) c[k] = downloads.filter(FILTERS[k]!).length;
    return c;
  }, [downloads]);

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
  else if (view === "history") content = <History downloads={downloads} />;
  else if (view === "settings") content = settings && <SettingsPage settings={settings} info={info} onSaved={setSettings} />;
  else content = (
    <div>
      <PageHeader title={t(`nav.${view}` as never)} subtitle={`${filtered.length} indirme`} />
      <DownloadTable items={filtered} speeds={speeds} emptyText={query ? "Aramayla eşleşen indirme yok." : "Bu listede indirme yok."} />
    </div>
  );

  return (
    <div className="flex h-full">
      <Sidebar view={view} onChange={setView} counts={counts} productName={info?.productName ?? "Nexus Download Manager"} />
      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar query={query} onQuery={(q) => { setQuery(q); if (q && FILTERS[view] == null) setView("all"); }}
          totalSpeed={totalSpeed} theme={theme} onToggleTheme={toggleTheme} engineReady={false} />
        <main className="flex-1 overflow-y-auto px-6 py-6">
          {error && <div className="mb-4 rounded-lg border px-4 py-3 text-[13px] text-bad" style={{ borderColor: "var(--color-bad)" }}>{error}</div>}
          <div key={view} className="fade-in">{content}</div>
        </main>
      </div>
    </div>
  );
}
