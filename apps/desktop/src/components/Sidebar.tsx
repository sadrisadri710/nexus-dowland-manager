import { MessageSquareWarning } from "lucide-react";
import { openReport } from "./ReportDialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useUiConfig } from "../lib/uiConfig";
import {
  LayoutDashboard, Download, PlayCircle, CheckCircle2, Clock, CalendarClock, Film,
  FolderTree, ListOrdered, History, Settings as Cog, Tag, Layers,
} from "lucide-react";
import { orderedIds, setNavPrefs, useNavPrefs } from "../lib/navPrefs";
import { useEffect, useState } from "react";
import type { ComponentType } from "react";
import { t, type Key } from "../lib/i18n";

export type View =
  | "overview" | "all" | "active" | "completed" | "pending" | "scheduled" | "video"
  | "categories" | "queues" | "history" | "settings"
  | `cat:${string}` | `queue:${string}`;

export const ITEMS: { id: View; key: Key; icon: ComponentType<{ size?: number }> }[] = [
  { id: "overview", key: "nav.overview", icon: LayoutDashboard },
  { id: "all", key: "nav.all", icon: Download },
  { id: "active", key: "nav.active", icon: PlayCircle },
  { id: "completed", key: "nav.completed", icon: CheckCircle2 },
  { id: "pending", key: "nav.pending", icon: Clock },
  { id: "scheduled", key: "nav.scheduled", icon: CalendarClock },
  { id: "video", key: "nav.video", icon: Film },
  { id: "categories", key: "nav.categories", icon: FolderTree },
  { id: "queues", key: "nav.queues", icon: ListOrdered },
  { id: "history", key: "nav.history", icon: History },
];

export function Sidebar({ view, onChange, counts, productName, onEditMenu }: {
  view: View; onChange: (v: View) => void; counts: Partial<Record<View, number>>; productName: string; onEditMenu?: () => void;
}) {
  const ui = useUiConfig();
  const nav = useNavPrefs();
  const [menu, setMenu] = useState<{ x: number; y: number; id: string } | null>(null);
  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener("pointerdown", close);
    window.addEventListener("blur", close);
    return () => { window.removeEventListener("pointerdown", close); window.removeEventListener("blur", close); };
  }, [menu]);
  const visibleCount = orderedIds(ITEMS.map((i) => i.id), nav).filter((id) => !nav.hidden.includes(id)).length;
  const hide = (id: string) => {
    if (visibleCount <= 1) return;
    if (id.includes(":")) setNavPrefs({ ...nav, custom: nav.custom.filter((c) => c.id !== id), order: nav.order.filter((x) => x !== id) });
    else setNavPrefs({ ...nav, hidden: [...nav.hidden, id] });
  };
  const item = (id: View, label: string, Icon: ComponentType<{ size?: number }>) => {
    const active = view === id;
    return (
      <button
        key={id}
        onClick={() => onChange(id)}
        onContextMenu={(e) => { e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY, id }); }}
        className={`group relative flex w-full items-center gap-3 rounded-lg px-3 py-2 text-[13px] font-medium transition-colors ${
          active ? "surface-2" : "muted hover:bg-[var(--surface-2)]"
        }`}
        style={active ? { color: "var(--text)" } : undefined}
      >
        {active && <span className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r bg-accent" />}
        <span className={active ? "text-accent" : ""}><Icon size={17} /></span>
        <span className="flex-1 truncate text-left">{label}</span>
        {counts[id] ? <span className="rounded-md surface-2 px-1.5 text-[11px] muted">{counts[id]}</span> : null}
      </button>
    );
  };
  return (
    <aside className="app-panel flex w-60 shrink-0 flex-col" style={{ background: "var(--surface)" }}>
      <div className="flex items-center gap-2.5 px-5 py-5">
        <span className="deco-hat-host"><img src="/logo.svg" className="h-8 w-8" alt="" /></span>
        <div className="leading-tight">
          <div className="text-[13px] font-bold tracking-wide">{ui.brand.name.trim() || productName.split(" ")[0].toLocaleUpperCase("tr")}</div>
          <div className="text-[11px] muted">{ui.brand.subtitle.trim() || productName.split(" ").slice(1).join(" ")}</div>
          {ui.brand.poweredBy.trim() && (ui.brand.poweredByUrl
            ? <button type="button" className="block text-left text-[10px] muted hover:underline" title={ui.brand.poweredByUrl} onClick={() => openUrl(ui.brand.poweredByUrl).catch((e) => console.warn("bağlantı açılamadı", e))}>{ui.brand.poweredBy}</button>
            : <div className="text-[10px] muted">{ui.brand.poweredBy}</div>)}
        </div>
      </div>
      <nav className="flex-1 space-y-0.5 overflow-y-auto px-3">
        {orderedIds(ITEMS.map((i) => i.id), nav).filter((id) => !nav.hidden.includes(id)).map((id) => {
          const b = ITEMS.find((i) => i.id === id);
          if (b) return item(b.id, nav.names[id] || t(b.key), b.icon);
          const c = nav.custom.find((x) => x.id === id);
          return c ? item(c.id as View, nav.names[id] || c.name, c.kind === "cat" ? Tag : Layers) : null;
        })}
      </nav>
      <div className="border-t hairline p-3">
        {item("settings", t("nav.settings"), Cog)}
        <button type="button" onClick={() => openReport()} className="mt-0.5 flex w-full items-center gap-3 rounded-lg px-3 py-2 text-[13px] font-medium muted hover:bg-[var(--surface-2)]">
          <MessageSquareWarning size={17} /> <span className="flex-1 text-left">{t("nav.report")}</span>
        </button>
      </div>
      {menu && (
        <div className="card modal-card fixed z-50 min-w-[190px] p-1 text-[13px]" style={{ left: menu.x, top: menu.y }} onPointerDown={(e) => e.stopPropagation()}>
          {menu.id !== "settings" && (
            <button type="button" className="flex w-full items-center gap-2 rounded-md px-3 py-1.5 text-left hover:bg-[var(--surface-2)] disabled:opacity-40" disabled={visibleCount <= 1}
              onClick={() => { hide(menu.id); setMenu(null); }}>Menüden kaldır</button>
          )}
          <button type="button" className="flex w-full items-center gap-2 rounded-md px-3 py-1.5 text-left hover:bg-[var(--surface-2)]"
            onClick={() => { setMenu(null); onEditMenu?.(); }}>Menüyü düzenle…</button>
        </div>
      )}
    </aside>
  );
}
