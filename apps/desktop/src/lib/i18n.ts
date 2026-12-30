// Türkçe birincil dildir. Yeni dil eklemek için aynı anahtarlarla bir sözlük eklenir.
const tr = {
  "nav.overview": "Genel Bakış",
  "nav.all": "Tüm İndirmeler",
  "nav.active": "Devam Edenler",
  "nav.completed": "Tamamlananlar",
  "nav.pending": "Bekleyenler",
  "nav.scheduled": "Zamanlanmış",
  "nav.video": "Video İndirmeleri",
  "nav.categories": "Kategoriler",
  "nav.queues": "Kuyruklar",
  "nav.history": "Geçmiş",
  "nav.settings": "Ayarlar",
  "nav.report": "Sorun Bildir",
  "status.queued": "Kuyrukta",
  "status.probing": "Bilgi alınıyor",
  "status.downloading": "İndiriliyor",
  "status.paused": "Duraklatıldı",
  "status.completed": "Tamamlandı",
  "status.failed": "Hata",
  "status.cancelled": "İptal edildi",
  "status.scheduled": "Zamanlandı",
  "status.retrying": "Yeniden deneniyor",
  "top.new": "Yeni İndirme",
  "top.paste": "URL Yapıştır",
  "top.search": "İndirmelerde ara…",
  "list.empty": "Bu listede indirme yok.",
  "list.noMatch": "Aramayla eşleşen indirme yok.",
} as const;

const en: Record<keyof typeof tr, string> = {
  "nav.overview": "Overview",
  "nav.all": "All Downloads",
  "nav.active": "In Progress",
  "nav.completed": "Completed",
  "nav.pending": "Pending",
  "nav.scheduled": "Scheduled",
  "nav.video": "Video Downloads",
  "nav.categories": "Categories",
  "nav.queues": "Queues",
  "nav.history": "History",
  "nav.settings": "Settings",
  "nav.report": "Report a Problem",
  "status.queued": "Queued",
  "status.probing": "Probing",
  "status.downloading": "Downloading",
  "status.paused": "Paused",
  "status.completed": "Completed",
  "status.failed": "Failed",
  "status.cancelled": "Cancelled",
  "status.scheduled": "Scheduled",
  "status.retrying": "Retrying",
  "top.new": "New Download",
  "top.paste": "Paste URL",
  "top.search": "Search downloads…",
  "list.empty": "No downloads in this list.",
  "list.noMatch": "No downloads match the search.",
};

export type Key = keyof typeof tr;
const dicts: Record<string, Record<Key, string>> = { tr, en };
let lang = "tr";
export const setLanguage = (l: string) => { lang = dicts[l] ? l : "tr"; };
export const KEYS = Object.keys(tr) as Key[];
export const defaultText = (k: Key, l: string) => (dicts[l] ?? tr)[k] ?? tr[k];
// Yönetici panelinde yayımlanan yazılar (dil → anahtar → yazı). Boş yazı varsayılana döner.
let overrides: Partial<Record<string, Record<string, string>>> = {};
export const setTextOverrides = (o: typeof overrides) => { overrides = o ?? {}; };
export const getLanguage = () => lang;
export const t = (k: Key) => overrides[lang]?.[k]?.trim() || dicts[lang][k] || tr[k];
