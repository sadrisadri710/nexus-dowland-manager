# Aşama durumu

## Aşama 1 — Mimari ✅
- Cargo workspace: nexus-core, nexus-host, nexus-desktop (Tauri 2).
- SQLite şeması (11 tablo), migration, çökme sonrası kurtarma, ayar kalıcılığı.
- Arayüz: koyu/açık tema, sol menü, üst çubuk, indirme tablosu, Genel Bakış (7 günlük grafik),
  Kategoriler (düzenlenebilir), Kuyruklar (saat/gün/limit), Geçmiş, Ayarlar (8 sekme).
- Native host: Chrome çerçeveleme protokolü + ping.
- Testler: 7/7 geçti.

Bekleyen (sonraki aşamalar): indirme motoru, yeni indirme penceresi, detay penceresi,
tepsi/başlangıç kaydı, uzantı, named pipe köprüsü, kurulum paketi.
