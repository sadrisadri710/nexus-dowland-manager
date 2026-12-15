import { useState } from "react";
import { Plus, Save, Trash2 } from "lucide-react";
import type { Category } from "../lib/types";
import { api } from "../lib/api";
import { ErrorNote, PageHeader } from "../components/ui";

export function Categories({ categories, reload }: { categories: Category[]; reload: () => void }) {
  const [drafts, setDrafts] = useState<Record<string, Category>>({});
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  const get = (c: Category) => drafts[c.id] ?? c;
  const edit = (c: Category, patch: Partial<Category>) => setDrafts((d) => ({ ...d, [c.id]: { ...get(c), ...patch } }));

  const save = async (c: Category) => {
    setError(null);
    try {
      await api.saveCategory(get(c));
      setDrafts((d) => { const n = { ...d }; delete n[c.id]; return n; });
      setSaved(c.id);
      setTimeout(() => setSaved(null), 1500);
      reload();
    } catch (e) { setError((e as Error).message); }
  };
  const remove = async (c: Category) => {
    setError(null);
    try { await api.deleteCategory(c.id); reload(); } catch (e) { setError((e as Error).message); }
  };
  const add = async () => {
    setError(null);
    const id = `custom-${Date.now().toString(36)}`;
    try {
      await api.saveCategory({ id, name: "Yeni kategori", folder: "Yeni Kategori", extensions: [], icon: "folder", sortOrder: categories.length, builtin: false });
      reload();
    } catch (e) { setError((e as Error).message); }
  };

  return (
    <div>
      <PageHeader
        title="Kategoriler"
        subtitle="Dosyalar uzantılarına göre otomatik sınıflandırılır ve ilgili klasöre kaydedilir."
        actions={<button className="btn btn-ghost" onClick={add}><Plus size={16} /> Kategori ekle</button>}
      />
      <ErrorNote message={error} />
      <div className="card divide-y divide-[var(--border)]">
        {categories.map((c) => {
          const v = get(c);
          const dirty = !!drafts[c.id];
          return (
            <div key={c.id} className="grid grid-cols-12 items-center gap-3 px-5 py-3">
              <input className="field col-span-2" value={v.name} onChange={(e) => edit(c, { name: e.target.value })} />
              <input className="field col-span-3" value={v.folder} onChange={(e) => edit(c, { folder: e.target.value })} title="Varsayılan indirme klasörü altındaki alt klasör" />
              <input
                className="field col-span-5 font-mono text-[12px]"
                value={v.extensions.join(", ")}
                placeholder={c.id === "other" ? "Eşleşmeyen tüm dosyalar" : "mp4, mkv, …"}
                onChange={(e) => edit(c, { extensions: e.target.value.split(",").map((s) => s.trim()).filter(Boolean) })}
              />
              <div className="col-span-2 flex justify-end gap-2">
                <button className="btn btn-ghost !px-2.5" disabled={!dirty} onClick={() => save(c)} title="Kaydet">
                  <Save size={15} />{saved === c.id && <span className="text-ok">✓</span>}
                </button>
                <button className="btn btn-danger !px-2.5" disabled={c.builtin} onClick={() => remove(c)} title={c.builtin ? "Yerleşik kategori silinemez" : "Sil"}>
                  <Trash2 size={15} />
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
