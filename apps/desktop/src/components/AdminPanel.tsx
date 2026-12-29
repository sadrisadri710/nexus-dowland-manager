import { useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowUp, Eye, EyeOff, Upload, Trash2, RotateCcw } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Field, Toggle } from "./ui";
import { Modal } from "./Modal";
import { api } from "../lib/api";
import { KEYS, defaultText, type Key } from "../lib/i18n";
import { pushUndo } from "../lib/undo";
import {
  TOOLBAR, TOOL_LABEL, draftConfig, emptyConfig, isPreview, normalize, publishedConfig, setDraft, setPreview, toFile, useUiVersion, discardDraft, type ToolId,
} from "../lib/uiConfig";
import type { AppInfo, UiConfig } from "../lib/types";

const KEY_GROUP: Record<string, string> = { nav: "Sol menü", status: "Durum adları", top: "Üst çubuk", list: "İndirme listesi" };

/** Ayarlar > Yönetici: arayüzün adını, imzasını, yazılarını ve yerleşimini düzenler.
 *  Değişiklikler önce yalnız bu bilgisayarda önizlenir; kullanıcılara depoya konunca gider. */
export function AdminPanel({ info, onHide }: { info: AppInfo | null; onHide: () => void }) {
  // Kutucuklar yerel durumdan beslenir (hızlı yazarken harf kaybolmasın); geri al / varsayılana
  // dön gibi dışarıdan gelen değişiklikler aşağıdaki eşitlemeyle kutucuklara yansır.
  const ver = useUiVersion();
  const [d, setD] = useState<UiConfig>(draftConfig);
  const timer = useRef<number | undefined>(undefined);
  const pending = useRef<UiConfig | null>(null);
  const flush = () => {
    window.clearTimeout(timer.current);
    const p = pending.current; pending.current = null;
    if (p) { setDraft(p); if (!isPreview()) setPreview(true); }
  };
  useEffect(() => flush, []); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { const ext = draftConfig(); if (toFile(ext) !== toFile(d) || JSON.stringify(ext) !== JSON.stringify(d)) setD(ext); }, [ver]); // eslint-disable-line react-hooks/exhaustive-deps
  const pub = publishedConfig();
  const preview = isPreview();
  const [lang, setLang] = useState<"tr" | "en">("tr");
  const [ask, setAsk] = useState<null | "reset" | "discard" | "publish">(null);
  const [fileText, setFileText] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const onFlash = (m: string) => { setNote(m); setTimeout(() => setNote(null), 6000); };
  const product = info?.productName ?? "Nexus Download Manager";
  const repo = info?.updateRepo ?? "";

  const change = (key: string, f: (c: UiConfig) => void) => {
    const before = d;
    pushUndo(`ui:${key}`, () => { pending.current = null; window.clearTimeout(timer.current); setDraft(before); });
    const next: UiConfig = JSON.parse(JSON.stringify(before));
    f(next);
    setD(next);
    // Önizleme kısa bir gecikmeyle güncellenir; her harfte tüm pencereyi yeniden çizmeyelim.
    pending.current = next;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, 180);
  };
  const brand = (k: keyof UiConfig["brand"], v: string) => change(`brand.${k}`, (c) => { c.brand[k] = v; });
  const text = (k: Key, v: string) => change(`text.${lang}.${k}`, (c) => {
    const m = { ...(c.texts[lang] ?? {}) };
    if (v.trim()) m[k] = v; else delete m[k];
    c.texts[lang] = m;
  });
  const move = (id: ToolId, dir: -1 | 1) => change(`order.${id}.${Date.now()}`, (c) => {
    const a = c.layout.toolbar; const i = a.indexOf(id); const j = i + dir;
    if (j < 0 || j >= a.length) return;
    [a[i], a[j]] = [a[j], a[i]];
  });
  const toggleTool = (id: ToolId) => change(`hide.${id}.${Date.now()}`, (c) => {
    const h = c.layout.toolbarHidden;
    c.layout.toolbarHidden = h.includes(id) ? h.filter((x) => x !== id) : [...h, id];
  });

  const linkBad = !!d.brand.poweredByUrl && !/^https:\/\/[^\s"<>]+$/.test(d.brand.poweredByUrl);
  const unchanged = toFile(d) === toFile(pub ?? emptyConfig());

  const startPublish = async () => {
    if (linkBad) { onFlash("Bağlantı https:// ile başlamalı."); return; }
    const ok = await api.uiConfigValid(normalize(d)).catch(() => false);
    if (!ok) { onFlash("Taslakta geçersiz bir alan var, yayımlanamaz."); return; }
    setFileText(toFile(d)); setAsk("publish");
  };
  const openGithub = async () => {
    try { await api.clipboardWrite(fileText); } catch { /* yine de sayfayı aç */ }
    const url = pub
      ? `https://github.com/${repo}/edit/main/themes/arayuz.json`
      : `https://github.com/${repo}/new/main/themes?filename=arayuz.json&value=${encodeURIComponent(fileText)}`;
    openUrl(url).catch((e) => onFlash(String(e)));
    setAsk(null);
    onFlash(pub ? "Dosya panoya kopyalandı. GitHub'da eski içeriği silip yapıştırın, sonra Commit deyin." : "GitHub'da dosya hazır, Commit deyince yayımlanır.");
  };

  const groups = [...new Set(KEYS.map((k) => k.split(".")[0]))];

  return (
    <>
      <div className="py-3 text-[12px] muted">
        Burada yaptığınız değişiklikleri önce yalnız bu bilgisayarda görürsünüz. <b>Yayınla</b> deyip GitHub'da onayladığınızda
        tüm kullanıcılara gider; Nexus bir sonraki açılışında yeni görünümü alır. Yayına koyma yetkisi GitHub hesabınızdadır.
        Programın dosya adı, kısayol adı ve Windows program listesindeki adı ancak yeni sürüm derlenince değişir.
      </div>

      <div className="flex flex-wrap items-center gap-2 py-3">
        <span className={`rounded-md px-2 py-1 text-[12px] ${pub ? "surface-2" : "muted"}`}>{pub ? "Yayında bir arayüz ayarı var" : "Yayında ayar yok (varsayılan görünüm)"}</span>
        <span className="flex-1" />
        <button type="button" className="btn btn-ghost" onClick={() => setPreview(!preview)} title="Taslağı bu bilgisayarda göster ya da gizle">
          {preview ? <><EyeOff size={15} /> Önizlemeyi kapat</> : <><Eye size={15} /> Önizle</>}
        </button>
        <button type="button" className="btn btn-ghost" onClick={() => setAsk("reset")}><RotateCcw size={15} /> Varsayılana dön</button>
        <button type="button" className="btn btn-ghost" onClick={() => setAsk("discard")}><Trash2 size={15} /> Taslağı sil</button>
        <button type="button" className="btn btn-primary" disabled={unchanged || !repo} onClick={() => void startPublish()} title={unchanged ? "Yayındakiyle aynı" : ""}><Upload size={15} /> Yayınla</button>
      </div>

      {note && <div className="py-2 text-[12px]" style={{ color: "var(--color-accent)" }}>{note}</div>}
      <div className="py-2">
        <div className="mb-1 text-[13px] font-semibold">Ad ve imza</div>
        <div className="grid grid-cols-2 gap-x-4">
          <Field label="Uygulama adı" hint="Sol üstte büyük yazılır. Boş bırakılırsa varsayılan.">
            <input className="field" maxLength={40} placeholder={product.split(" ")[0]} value={d.brand.name} onChange={(e) => brand("name", e.target.value)} />
          </Field>
          <Field label="Alt satır">
            <input className="field" maxLength={40} placeholder={product.split(" ").slice(1).join(" ")} value={d.brand.subtitle} onChange={(e) => brand("subtitle", e.target.value)} />
          </Field>
          <Field label='"Powered by" satırı' hint="Adın altında küçük yazılır. Boşsa görünmez.">
            <input className="field" maxLength={60} placeholder="Powered by …" value={d.brand.poweredBy} onChange={(e) => brand("poweredBy", e.target.value)} />
          </Field>
          <Field label="Bağlantı (isteğe bağlı)" hint={linkBad ? "Bağlantı https:// ile başlamalı." : d.brand.poweredByUrl && !d.brand.poweredBy.trim() ? "Bağlantının görünmesi için \"Powered by\" satırını da doldurun." : "Sol üstteki \"Powered by\" yazısına tıklanınca tarayıcıda açılır."}>
            <input className="field" maxLength={200} placeholder="https://" value={d.brand.poweredByUrl} onChange={(e) => brand("poweredByUrl", e.target.value.trim())} />
          </Field>
        </div>
      </div>

      <div className="py-2">
        <div className="mb-1 text-[13px] font-semibold">Yerleşim</div>
        <Toggle label="Sol menüyü sağa al" checked={d.layout.sidebar === "right"} onChange={(v) => change("sidebar", (c) => { c.layout.sidebar = v ? "right" : ""; })} />
        <div className="mb-1 mt-2 text-[12px] font-semibold muted">Üst çubuk (sıra ve görünürlük)</div>
        <ul className="space-y-1">
          {d.layout.toolbar.map((id, i) => {
            const tid = id as ToolId; const hidden = d.layout.toolbarHidden.includes(id);
            return (
              <li key={id} className="flex items-center gap-2 rounded-lg surface-2 px-3 py-1.5 text-[13px]">
                <span className={`flex-1 ${hidden ? "muted line-through" : ""}`}>{TOOL_LABEL[tid]}</span>
                <button type="button" className="btn btn-ghost !px-2" disabled={i === 0} onClick={() => move(tid, -1)} title="Yukarı"><ArrowUp size={14} /></button>
                <button type="button" className="btn btn-ghost !px-2" disabled={i === TOOLBAR.length - 1} onClick={() => move(tid, 1)} title="Aşağı"><ArrowDown size={14} /></button>
                <button type="button" className="btn btn-ghost !px-2" disabled={id === "new"} onClick={() => toggleTool(tid)} title={id === "new" ? "Bu düğme gizlenemez" : hidden ? "Göster" : "Gizle"}>
                  {hidden ? <EyeOff size={14} /> : <Eye size={14} />}
                </button>
              </li>
            );
          })}
        </ul>
        <div className="mt-1 text-[11px] muted">İndirme listesi, Ayarlar ve "Yeni İndirme" gizlenemez; böylece uygulama kullanılamaz hâle gelmez.</div>
      </div>

      <div className="py-2">
        <div className="mb-1 flex items-center gap-3">
          <span className="text-[13px] font-semibold">Yazılar</span>
          <select className="field !w-auto" value={lang} onChange={(e) => setLang(e.target.value as "tr" | "en")}>
            <option value="tr">Türkçe</option><option value="en">English</option>
          </select>
          <span className="text-[11px] muted">Boş kutu varsayılan yazıyı kullanır.</span>
        </div>
        {groups.map((g) => (
          <div key={g} className="mt-2">
            <div className="mb-1 text-[12px] font-semibold muted">{KEY_GROUP[g] ?? g}</div>
            <div className="grid grid-cols-2 gap-x-4 gap-y-1.5">
              {KEYS.filter((k) => k.startsWith(`${g}.`)).map((k) => (
                <input key={k} className="field" maxLength={80} placeholder={defaultText(k, lang)} value={d.texts[lang]?.[k] ?? ""} onChange={(e) => text(k, e.target.value)} />
              ))}
            </div>
          </div>
        ))}
        <div className="mt-2 text-[11px] muted">Sol menüde kendinize göre verdiğiniz adlar (Ayarlar &gt; Sol menü) bu bilgisayarda yine önce gelir.</div>
      </div>

      <div className="py-3">
        <button type="button" className="btn btn-ghost" onClick={onHide}>Yönetici sekmesini gizle</button>
        <span className="ml-2 text-[11px] muted">Yeniden açmak için Ctrl+Shift+Y. Bu gizleme bir güvenlik önlemi değildir; yayına koyma yetkisi GitHub hesabındadır.</span>
      </div>

      {ask === "reset" && (
        <Modal title="Varsayılana dön" onClose={() => setAsk(null)} width={420} footer={<>
          <button className="btn btn-ghost" autoFocus onClick={() => setAsk(null)}>Vazgeç</button>
          <button className="btn btn-primary" onClick={() => { setAsk(null); change("reset", (c) => Object.assign(c, emptyConfig())); }}>Döndür</button>
        </>}>
          <p className="text-[13px]">Taslaktaki ad, imza, yazılar ve yerleşim ilk hâline döner. Bunu yayımlarsanız kullanıcılarda da varsayılan görünüm geri gelir. "Geri al" ile geri alabilirsiniz.</p>
        </Modal>
      )}
      {ask === "discard" && (
        <Modal title="Taslağı sil" onClose={() => setAsk(null)} width={420} footer={<>
          <button className="btn btn-ghost" autoFocus onClick={() => setAsk(null)}>Vazgeç</button>
          <button className="btn btn-primary" onClick={() => { setAsk(null); discardDraft(); }}>Sil</button>
        </>}>
          <p className="text-[13px]">Yayımlamadığınız değişiklikler silinir, görünüm yayındaki hâline döner.</p>
        </Modal>
      )}
      {ask === "publish" && (
        <Modal title="Tüm kullanıcılara yayınla" onClose={() => setAsk(null)} width={560} footer={<>
          <button className="btn btn-ghost" autoFocus onClick={() => setAsk(null)}>Vazgeç</button>
          <button className="btn btn-primary" onClick={() => void openGithub()}>GitHub'da aç</button>
        </>}>
          <p className="text-[13px]">
            GitHub'da deponuzun <b>themes/arayuz.json</b> dosyası açılacak{pub ? " ve yeni içerik panoya kopyalanacak" : " ve içerik hazır gelecek"}.
            Hesabınızla <b>Commit changes</b> dediğinizde yayına girer; kullanıcılar Nexus'u yeniden açınca yeni görünümü alır.
            Vazgeçmek için o dosyayı GitHub'da silmeniz yeter.
          </p>
          <pre className="selectable mt-3 max-h-56 overflow-auto rounded-lg surface-2 p-3 text-[11px]">{fileText}</pre>
        </Modal>
      )}
    </>
  );
}
