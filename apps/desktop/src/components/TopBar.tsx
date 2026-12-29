import { Plus, Search, Bell, Gauge, ClipboardPaste, Sun, Moon } from "lucide-react";
import type { ReactElement } from "react";
import { speed } from "../lib/format";
import { t } from "../lib/i18n";
import { useUiConfig } from "../lib/uiConfig";

export function TopBar({ query, onQuery, totalSpeed, theme, wallOn, onToggleTheme, onNew, onPaste, notice, onBell }: {
  query: string; onQuery: (q: string) => void; totalSpeed: number;
  theme: "dark" | "light"; wallOn?: boolean; onToggleTheme: () => void; onNew: () => void; onPaste: () => void;
  notice: number; onBell: () => void;
}) {
  const ui = useUiConfig();
  const parts: Record<string, ReactElement> = {
    new: (
      <button key="new" className="btn btn-primary" onClick={onNew} title="Yeni indirme ekle (Ctrl+N)">
        <Plus size={16} /> {t("top.new")}
      </button>
    ),
    paste: (
      <button key="paste" className="btn btn-ghost" onClick={onPaste} title="Panodaki URL'yi ekle (Ctrl+V)">
        <ClipboardPaste size={16} /> {t("top.paste")}
      </button>
    ),
    search: (
      <div key="search" className="relative max-w-md flex-1">
        <Search size={16} className="muted absolute left-3 top-1/2 -translate-y-1/2" />
        <input className="field !pl-9" placeholder={t("top.search")} value={query} onChange={(e) => onQuery(e.target.value)} />
      </div>
    ),
    speed: (
      <div key="speed" className="flex items-center gap-2 rounded-lg surface-2 px-3 py-1.5 text-[13px]" title="Toplam indirme hızı">
        <Gauge size={16} className="text-accent" />
        <span className="font-semibold tabular-nums">{speed(totalSpeed)}</span>
      </div>
    ),
    theme: (
      <button key="theme" className="btn btn-ghost !px-2.5" onClick={onToggleTheme} title={wallOn ? "Görsel temayı kapat, klasik temaya dön (Ayarlar > Genel'den yeniden seçilir)" : "Temayı değiştir"}>
        {theme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
      </button>
    ),
    bell: (
      <button key="bell" className="btn btn-ghost relative !px-2.5" title="Hata kayıtları" onClick={onBell}>
        <Bell size={16} />
        {notice > 0 && <span className="absolute -right-1 -top-1 rounded-full bg-bad px-1.5 text-[10px] font-bold text-white">{notice}</span>}
      </button>
    ),
  };
  // Arama kutusu kalan boşluğu doldurur; gizliyse onun yerine boşluk konur ki düğmeler yine iki yana dağılsın.
  const items = ui.layout.toolbar
    .map((id) => (id === "search" && ui.layout.toolbarHidden.includes("search") ? <span key="gap" className="flex-1" /> : ui.layout.toolbarHidden.includes(id) ? null : parts[id]))
    .filter((x): x is ReactElement => !!x);
  return (
    <header className="flex items-center gap-3 border-b hairline px-6 py-3.5" style={{ background: "var(--surface)" }}>
      {items}
    </header>
  );
}
