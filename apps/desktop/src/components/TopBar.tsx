import { Plus, Search, Bell, Gauge, ClipboardPaste, Sun, Moon } from "lucide-react";
import { speed } from "../lib/format";

export function TopBar({ query, onQuery, totalSpeed, theme, onToggleTheme, engineReady }: {
  query: string; onQuery: (q: string) => void; totalSpeed: number;
  theme: "dark" | "light"; onToggleTheme: () => void; engineReady: boolean;
}) {
  const notReady = "İndirme motoru Aşama 2'de bağlanacak";
  return (
    <header className="flex items-center gap-3 border-b hairline px-6 py-3.5" style={{ background: "var(--surface)" }}>
      <button className="btn btn-primary" disabled={!engineReady} title={engineReady ? "Yeni indirme ekle" : notReady}>
        <Plus size={16} /> Yeni İndirme
      </button>
      <button className="btn btn-ghost" disabled={!engineReady} title={engineReady ? "Panodaki URL'yi ekle" : notReady}>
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
        <button className="btn btn-ghost !px-2.5" onClick={onToggleTheme} title="Temayı değiştir">
          {theme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
        </button>
        <button className="btn btn-ghost !px-2.5" title="Bildirimler (bildirim yok)">
          <Bell size={16} />
        </button>
      </div>
    </header>
  );
}
