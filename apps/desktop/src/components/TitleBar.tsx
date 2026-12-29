import { useEffect, useState } from "react";
import { Copy, Minus, Square, X } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { inTauri } from "../lib/api";

/** Pencere başlığı: arka planla bütünleşik (saydam); düğmelerin üzerine gelince buzlu ve belirgin. */
export function TitleBar({ title }: { title: string }) {
  const [max, setMax] = useState(false);
  useEffect(() => {
    if (!inTauri) return;
    const w = getCurrentWindow();
    w.isMaximized().then(setMax).catch(() => {});
    const un = w.onResized(() => { w.isMaximized().then(setMax).catch(() => {}); });
    return () => { un.then((f) => f()); };
  }, []);
  const w = () => getCurrentWindow();
  return (
    <div className="titlebar flex h-9 shrink-0 select-none items-stretch" data-tauri-drag-region>
      <div className="flex flex-1 items-center gap-2 pl-4 text-[12px] font-medium muted" data-tauri-drag-region>{title}</div>
      <button type="button" className="tb-btn" title="Küçült" aria-label="Küçült" onClick={() => w().minimize()}><Minus size={15} /></button>
      <button type="button" className="tb-btn" title={max ? "Önceki boyut" : "Ekranı kapla"} aria-label={max ? "Önceki boyut" : "Ekranı kapla"} onClick={() => w().toggleMaximize()}>
        {max ? <Copy size={13} className="-scale-x-100" /> : <Square size={13} />}
      </button>
      <button type="button" className="tb-btn tb-close" title="Kapat" aria-label="Kapat" onClick={() => w().close()}><X size={16} /></button>
    </div>
  );
}
