import {
  LayoutDashboard, Download, PlayCircle, CheckCircle2, Clock, CalendarClock, Film,
  FolderTree, ListOrdered, History, Settings as Cog,
} from "lucide-react";
import type { ComponentType } from "react";
import { t, type Key } from "../lib/i18n";

export type View =
  | "overview" | "all" | "active" | "completed" | "pending" | "scheduled" | "video"
  | "categories" | "queues" | "history" | "settings";

const ITEMS: { id: View; key: Key; icon: ComponentType<{ size?: number }> }[] = [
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

export function Sidebar({ view, onChange, counts, productName }: {
  view: View; onChange: (v: View) => void; counts: Partial<Record<View, number>>; productName: string;
}) {
  const item = (id: View, key: Key, Icon: ComponentType<{ size?: number }>) => {
    const active = view === id;
    return (
      <button
        key={id}
        onClick={() => onChange(id)}
        className={`group relative flex w-full items-center gap-3 rounded-lg px-3 py-2 text-[13px] font-medium transition-colors ${
          active ? "surface-2" : "muted hover:bg-[var(--surface-2)]"
        }`}
        style={active ? { color: "var(--text)" } : undefined}
      >
        {active && <span className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r bg-accent" />}
        <span className={active ? "text-accent" : ""}><Icon size={17} /></span>
        <span className="flex-1 truncate text-left">{t(key)}</span>
        {counts[id] ? <span className="rounded-md surface-2 px-1.5 text-[11px] muted">{counts[id]}</span> : null}
      </button>
    );
  };
  return (
    <aside className="flex w-60 shrink-0 flex-col border-r hairline" style={{ background: "var(--surface)" }}>
      <div className="flex items-center gap-2.5 px-5 py-5">
        <img src="/logo.svg" className="h-8 w-8" alt="" />
        <div className="leading-tight">
          <div className="text-[13px] font-bold tracking-wide">{productName.split(" ")[0].toUpperCase()}</div>
          <div className="text-[11px] muted">{productName.split(" ").slice(1).join(" ")}</div>
        </div>
      </div>
      <nav className="flex-1 space-y-0.5 overflow-y-auto px-3">{ITEMS.map((i) => item(i.id, i.key, i.icon))}</nav>
      <div className="border-t hairline p-3">{item("settings", "nav.settings", Cog)}</div>
    </aside>
  );
}
