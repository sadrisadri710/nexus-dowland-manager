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
  "status.queued": "Kuyrukta",
  "status.probing": "Bilgi alınıyor",
  "status.downloading": "İndiriliyor",
  "status.paused": "Duraklatıldı",
  "status.completed": "Tamamlandı",
  "status.failed": "Hata",
  "status.cancelled": "İptal edildi",
  "status.scheduled": "Zamanlandı",
  "status.retrying": "Yeniden deneniyor",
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
  "status.queued": "Queued",
  "status.probing": "Probing",
  "status.downloading": "Downloading",
  "status.paused": "Paused",
  "status.completed": "Completed",
  "status.failed": "Failed",
  "status.cancelled": "Cancelled",
  "status.scheduled": "Scheduled",
  "status.retrying": "Retrying",
};

export type Key = keyof typeof tr;
const dicts: Record<string, Record<Key, string>> = { tr, en };
let lang = "tr";
export const setLanguage = (l: string) => { lang = dicts[l] ? l : "tr"; };
export const t = (k: Key) => dicts[lang][k] ?? tr[k];
