import { Plus, Search, Bell, Gauge, ClipboardPaste, Sun, Moon } from "lucide-react";
import { speed } from "../lib/format";

export function TopBar({ query, onQuery, totalSpeed, theme, wallOn, onToggleTheme, onNew, onPaste, notice, onBell }: {
  query: string; onQuery: (q: string) => void; totalSpeed: number;
  theme: "dark" | "light"; wallOn?: boolean; onToggleTheme: () => void; onNew: () => void; onPaste: () => void;
  notice: number; onBell: () => void;
}) {
  return (
    <header className="flex items-center gap-3 border-b hairline px-6 py-3.5" style={{ background: "var(--surface)" }}>
      <button className="btn btn-primary" onClick={onNew} title="Yeni indirme ekle (Ctrl+N)">
        <Plus size={16} /> Yeni İndirme
      </button>
      <button className="btn btn-ghost" onClick={onPaste} title="Panodaki URL'yi ekle (Ctrl+V)">
        <ClipboardPaste size={16} /> URL Yapıştır
      </button>
      <div className="relative ml-2 max-w-md flex-1">
        <Search size={16} className="muted absolute left-3 top-1/2 -translate-y-1/2" />
        <input className="field !pl-9" placeholder="İndirmelerde ara…" value={query} onChange={(e) => onQuery(e.target.value)} />
      </div>
      <div className="ml-auto flex items-center gap-2">
        <div className="flex items-center gap-2 rounded-lg surface-2 px-3 py-1.5 text-[13px]" title="Toplam indirme hızı">
          <Gauge size={16} className="text-accent" />
          <span className="font-semibold tabular-nums">{speed(totalSpeed)}</span>
        </div>
        <button className="btn btn-ghost !px-2.5" onClick={onToggleTheme} title={wallOn ? "Görsel temayı kapat, klasik temaya dön (Ayarlar > Genel'den yeniden seçilir)" : "Temayı değiştir"}>
          {theme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
        </button>
        <button className="btn btn-ghost relative !px-2.5" title="Hata kayıtları" onClick={onBell}>
          <Bell size={16} />
          {notice > 0 && <span className="absolute -right-1 -top-1 rounded-full bg-bad px-1.5 text-[10px] font-bold text-white">{notice}</span>}
        </button>
      </div>
    </header>
  );
}
