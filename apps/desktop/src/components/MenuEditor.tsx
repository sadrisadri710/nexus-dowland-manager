import { useRef, useState } from "react";
import { ArrowDown, ArrowUp, GripVertical, Layers, Minus, Plus, RotateCcw, Tag } from "lucide-react";
import type { ComponentType } from "react";
import { ITEMS } from "./Sidebar";
import { Modal } from "./Modal";
import { t } from "../lib/i18n";
import { orderedIds, setNavPrefs, useNavPrefs, type NavPrefs } from "../lib/navPrefs";
import type { Category, Queue } from "../lib/types";

/** Ayarlar > Sol menü: sekmeleri sırala, yeniden adlandır, kaldır; kategori/kuyruk sekmesi ekle. */
export function MenuEditor({ categories, queues }: { categories: Category[]; queues: Queue[] }) {
  const p = useNavPrefs();
  const [askReset, setAskReset] = useState(false);
  const [drag, setDrag] = useState<string | null>(null);
  const listRef = useRef<HTMLUListElement>(null);

  const builtin = ITEMS.map((i) => i.id as string);
  const all = orderedIds(builtin, p);
  const shown = all.filter((id) => !p.hidden.includes(id));

  const info = (id: string): { label: string; icon: ComponentType<{ size?: number }>; custom: boolean } => {
    const b = ITEMS.find((i) => i.id === id);
    if (b) return { label: t(b.key), icon: b.icon, custom: false };
    const c = p.custom.find((x) => x.id === id);
    return { label: c?.name ?? id, icon: c?.kind === "queue" ? Layers : Tag, custom: true };
  };
  const save = (next: Partial<NavPrefs>, key = "menu") => setNavPrefs({ ...p, ...next }, key);

  const move = (id: string, to: number) => {
    const order = shown.filter((x) => x !== id);
    order.splice(Math.max(0, Math.min(order.length, to)), 0, id);
    save({ order: [...order, ...all.filter((x) => p.hidden.includes(x))] }, `menu:move:${id}`);
  };
  const remove = (id: string) => {
    if (shown.length <= 1) return;
    if (info(id).custom) save({ custom: p.custom.filter((c) => c.id !== id), order: p.order.filter((x) => x !== id) });
    else save({ hidden: [...p.hidden, id] });
  };
  const addBuiltin = (id: string) => save({ hidden: p.hidden.filter((x) => x !== id), order: [...shown, id] });
  const addCustom = (kind: "cat" | "queue", ref: string, name: string) => {
    const id = `${kind}:${ref}`;
    save({ custom: [...p.custom, { id, kind, ref, name }], order: [...shown, id] });
  };

  // Sürükleyerek sıralama (tarayıcı sürüklemesi kapalı olduğu için fare olaylarıyla)
  const onPointerMove = (e: React.PointerEvent) => {
    if (!drag || !listRef.current) return;
    const rows = [...listRef.current.querySelectorAll<HTMLElement>("[data-row]")];
    const idx = rows.findIndex((r) => { const b = r.getBoundingClientRect(); return e.clientY >= b.top && e.clientY < b.bottom; });
    if (idx >= 0 && shown[idx] !== drag) move(drag, idx);
  };

  const hiddenBuiltins = builtin.filter((id) => p.hidden.includes(id));
  const freeCats = categories.filter((c) => !p.custom.some((x) => x.id === `cat:${c.id}`));
  const freeQueues = queues.filter((q) => !p.custom.some((x) => x.id === `queue:${q.id}`));

  return (
    <div className="flex flex-col gap-4">
      <div>
        <div className="mb-1 text-[13px] font-semibold">Menüde görünenler</div>
        <div className="mb-2 text-[11px] muted">Tutamaktan sürükleyerek ya da oklarla sıralayın. Adı değiştirmek için yazın; boş bırakınca asıl ad kullanılır.
          Sekmeyi kaldırmak indirmeleri silmez, yalnız menüden gizler.</div>
        <ul ref={listRef} className="flex flex-col gap-1" onPointerMove={onPointerMove} onPointerUp={() => setDrag(null)} onPointerLeave={() => setDrag(null)}>
          {shown.map((id, i) => {
            const it = info(id);
            const Icon = it.icon;
            return (
              <li key={id} data-row className={`flex items-center gap-2 rounded-lg border px-2 py-1.5 ${drag === id ? "border-[var(--color-accent)] surface-2" : "hairline"}`}>
                <span className="cursor-grab touch-none muted" title="Sürükleyerek taşı" onPointerDown={(e) => { e.preventDefault(); setDrag(id); }}><GripVertical size={16} /></span>
                <span className="muted"><Icon size={16} /></span>
                <input className="field !py-1 flex-1 text-[13px]" value={p.names[id] ?? ""} placeholder={it.label}
                  onChange={(e) => { const names = { ...p.names }; if (e.target.value.trim()) names[id] = e.target.value; else delete names[id]; save({ names }, `menu:name:${id}`); }} />
                {it.custom && <span className="text-[11px] muted">{id.startsWith("cat:") ? "kategori" : "kuyruk"}</span>}
                <button type="button" className="btn btn-ghost !px-2" disabled={i === 0} title="Yukarı" onClick={() => move(id, i - 1)}><ArrowUp size={14} /></button>
                <button type="button" className="btn btn-ghost !px-2" disabled={i === shown.length - 1} title="Aşağı" onClick={() => move(id, i + 1)}><ArrowDown size={14} /></button>
                <button type="button" className="btn btn-danger !px-2" disabled={shown.length <= 1} title="Menüden kaldır" onClick={() => remove(id)}><Minus size={14} /></button>
              </li>
            );
          })}
        </ul>
      </div>

      <div>
        <div className="mb-1 text-[13px] font-semibold">Eklenebilecek sekmeler</div>
        {hiddenBuiltins.length + freeCats.length + freeQueues.length === 0 ? <div className="text-[12px] muted">Eklenecek sekme kalmadı.</div> : (
          <div className="flex flex-wrap gap-2">
            {hiddenBuiltins.map((id) => { const it = info(id); const Icon = it.icon; return (
              <button key={id} type="button" className="btn btn-ghost" onClick={() => addBuiltin(id)}><Plus size={13} /><Icon size={14} /> {p.names[id] || it.label}</button>
            ); })}
            {freeCats.map((c) => (
              <button key={c.id} type="button" className="btn btn-ghost" title="Bu kategorideki indirmeler" onClick={() => addCustom("cat", c.id, c.name)}><Plus size={13} /><Tag size={14} /> {c.name}</button>
            ))}
            {freeQueues.map((q) => (
              <button key={q.id} type="button" className="btn btn-ghost" title="Bu kuyruktaki indirmeler" onClick={() => addCustom("queue", q.id, q.name)}><Plus size={13} /><Layers size={14} /> {q.name}</button>
            ))}
          </div>
        )}
      </div>

      <div>
        <button type="button" className="btn btn-ghost" onClick={() => setAskReset(true)}><RotateCcw size={14} /> Varsayılana döndür</button>
      </div>
      {askReset && (
        <Modal title="Menüyü varsayılana döndür" onClose={() => setAskReset(false)} width={420} footer={<>
          <button className="btn btn-ghost" autoFocus onClick={() => setAskReset(false)}>Vazgeç</button>
          <button className="btn btn-primary" onClick={() => { setAskReset(false); setNavPrefs({ order: [], hidden: [], names: {}, custom: [] }); }}>Döndür</button>
        </>}>
          <p className="text-[13px]">Sekmelerin sırası, adları ve eklediğiniz kategori/kuyruk sekmeleri ilk hâline döner. İndirmeler etkilenmez. İsterseniz "Geri al" ile geri alabilirsiniz.</p>
        </Modal>
      )}
    </div>
  );
}
