import { useRef, useState } from "react";
import { Check, ImagePlus, Trash2 } from "lucide-react";
import { Modal } from "./Modal";
import { CUSTOM_ID, SEASONAL_ID, WALL_THEMES, alphaOf, customImageUrl, seasonalExpired, seasonalImageUrl, removeCustomImage, setCustomImage, setWallPrefs, useWallPrefs } from "../lib/wallpaper";

/** Görsel tema seçimi: tema küçük resimleri, panel saydamlığı, bulanıklık, karartma ve kendi görselin. */
export function ThemePicker() {
  const p = useWallPrefs();
  const file = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [askRemove, setAskRemove] = useState(false);
  const custom = customImageUrl();

  const pick = async (f: File | undefined) => {
    if (!f) return;
    setBusy(true); setError(null);
    try { await setCustomImage(f); } catch (e) { setError((e as Error).message); } finally { setBusy(false); if (file.current) file.current.value = ""; }
  };

  const active = p.id;
  const clearPct = Math.round((1 - alphaOf(active || "_")) * 100);

  return (
    <div className="flex flex-col gap-3">
      <div className="grid grid-cols-3 gap-2.5">
        <button type="button" onClick={() => setWallPrefs({ id: "" })} aria-pressed={!active}
          className={`relative flex h-[74px] items-center justify-center rounded-xl border text-[12px] font-semibold ${!active ? "border-[var(--color-accent)] ring-2 ring-[var(--color-accent)]" : "hairline"}`}
          style={{ background: "linear-gradient(135deg, #0b1630 50%, #f4f6fb 50%)" }}>
          <span className="rounded-md px-2 py-0.5" style={{ background: "rgba(0,0,0,.55)", color: "#fff" }}>Klasik (görselsiz)</span>
        </button>
        {p.seasonal && !seasonalExpired(p.seasonal) && seasonalImageUrl() && (
          <button type="button" onClick={() => setWallPrefs({ id: SEASONAL_ID })} aria-pressed={active === SEASONAL_ID} title={`${p.seasonal.name} (dönem teması)`}
            className={`relative h-[74px] overflow-hidden rounded-xl border ${active === SEASONAL_ID ? "border-[var(--color-accent)] ring-2 ring-[var(--color-accent)]" : "hairline"}`}>
            <img src={seasonalImageUrl() ?? ""} alt="" className="absolute inset-0 h-full w-full object-cover" />
            <span className="absolute bottom-1 left-1 right-1 truncate rounded-md px-1.5 py-0.5 text-left text-[11px] font-semibold" style={{ background: "rgba(0,0,0,.55)", color: "#fff" }}>{p.seasonal.name}</span>
            {active === SEASONAL_ID && <span className="absolute right-1 top-1 rounded-full p-0.5" style={{ background: p.seasonal.accent, color: "#061021" }}><Check size={12} /></span>}
          </button>
        )}
        {WALL_THEMES.map((t) => (
          <button key={t.id} type="button" onClick={() => setWallPrefs({ id: t.id })} aria-pressed={active === t.id} title={t.name}
            className={`relative h-[74px] overflow-hidden rounded-xl border ${active === t.id ? "border-[var(--color-accent)] ring-2 ring-[var(--color-accent)]" : "hairline"}`}>
            <img src={t.src} alt="" className="absolute inset-0 h-full w-full object-cover" />
            <span className="absolute bottom-1 left-1 right-1 truncate rounded-md px-1.5 py-0.5 text-left text-[11px] font-semibold" style={{ background: "rgba(0,0,0,.55)", color: "#fff" }}>{t.name}</span>
            {active === t.id && <span className="absolute right-1 top-1 rounded-full p-0.5" style={{ background: t.accent, color: "#061021" }}><Check size={12} /></span>}
          </button>
        ))}
        <button type="button" onClick={() => (custom ? setWallPrefs({ id: CUSTOM_ID }) : file.current?.click())} aria-pressed={active === CUSTOM_ID}
          className={`relative flex h-[74px] items-center justify-center overflow-hidden rounded-xl border border-dashed ${active === CUSTOM_ID ? "border-[var(--color-accent)] ring-2 ring-[var(--color-accent)]" : "hairline"}`}>
          {custom && <img src={custom} alt="" className="absolute inset-0 h-full w-full object-cover" />}
          <span className="relative flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[11px] font-semibold" style={{ background: "rgba(0,0,0,.55)", color: "#fff" }}><ImagePlus size={12} /> Kendi görselin</span>
        </button>
      </div>

      <input ref={file} type="file" accept="image/jpeg,image/png,image/webp" className="hidden" onChange={(e) => pick(e.target.files?.[0])} />
      <div className="flex flex-wrap items-center gap-2">
        <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => file.current?.click()}><ImagePlus size={14} /> {custom ? "Başka görsel seç…" : "Görsel seç…"}</button>
        {custom && <button type="button" className="btn btn-danger" onClick={() => setAskRemove(true)}><Trash2 size={14} /> Görseli kaldır</button>}
        {busy && <span className="text-[12px] muted">Görsel hazırlanıyor…</span>}
        {p.custom && active === CUSTOM_ID && (
          <span className="flex items-center gap-1.5 text-[12px] muted">Görselden alınan renkler:
            {[p.custom.accent, p.custom.accent2].map((c) => <span key={c} className="inline-block h-4 w-4 rounded-full border hairline" style={{ background: c }} title={c} />)}
          </span>
        )}
      </div>
      {error && <div className="text-[12px] text-bad">{error}</div>}
      {askRemove && (
        <Modal title="Görseli kaldır" onClose={() => setAskRemove(false)} width={420} footer={<>
          <button className="btn btn-ghost" autoFocus onClick={() => setAskRemove(false)}>Vazgeç</button>
          <button className="btn btn-danger" onClick={() => { setAskRemove(false); void removeCustomImage(); }}>Kaldır</button>
        </>}>
          <p className="text-[13px]">Yüklediğiniz arka plan görseli Nexus'tan silinecek (bilgisayarınızdaki asıl dosya yerinde kalır). Geri almak için görseli yeniden seçmeniz gerekir.</p>
        </Modal>
      )}

      {active && <>
        <label className="flex flex-col gap-1 text-[13px]">
          <span className="flex justify-between"><span>Panel saydamlığı</span><span className="muted tabular-nums">%{clearPct}</span></span>
          <input type="range" min={0} max={85} value={clearPct} style={{ accentColor: "var(--color-accent)" }}
            onChange={(e) => setWallPrefs({ alpha: { ...p.alpha, [active]: 1 - Number(e.target.value) / 100 } })} />
          <span className="flex items-center justify-between text-[11px] muted">
            <span>Sağa çektikçe paneller daha saydam olur. Her tema kendi ayarını hatırlar.</span>
            {p.alpha[active] != null && <button type="button" className="underline" onClick={() => { const { [active]: _, ...rest } = p.alpha; setWallPrefs({ alpha: rest }); }}>Varsayılana dön</button>}
          </span>
        </label>
        <label className="flex flex-col gap-1 text-[13px]">
          <span className="flex justify-between"><span>Arka plan bulanıklığı</span><span className="muted tabular-nums">{p.blur} px</span></span>
          <input type="range" min={0} max={40} value={p.blur} style={{ accentColor: "var(--color-accent)" }} onChange={(e) => setWallPrefs({ blur: Number(e.target.value) })} />
          <span className="text-[11px] muted">Eski ekran kartlarında yavaşlık olursa 0'a çekin.</span>
        </label>
        <label className="flex flex-col gap-1 text-[13px]">
          <span className="flex justify-between"><span>Karartma</span><span className="muted tabular-nums">%{Math.round(p.dim * 100)}</span></span>
          <input type="range" min={0} max={80} value={Math.round(p.dim * 100)} style={{ accentColor: "var(--color-accent)" }} onChange={(e) => setWallPrefs({ dim: Number(e.target.value) / 100 })} />
        </label>
      </>}
    </div>
  );
}
