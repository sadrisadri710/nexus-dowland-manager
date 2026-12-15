# Aşama durumu

## Aşama 1 — Mimari ✅
- Cargo workspace: nexus-core, nexus-host, nexus-desktop (Tauri 2).
- SQLite şeması (11 tablo), şema geçişleri, çökme sonrası kurtarma, ayar kalıcılığı.
- Arayüz: koyu/açık tema, sol menü, üst çubuk, indirme tablosu, Genel Bakış (7 günlük grafik),
  Kategoriler, Kuyruklar, Geçmiş, Ayarlar (8 sekme).

## Aşama 2 — İndirme motoru ✅
- Bilgi alma: `Range: bytes=0-0` ile boyut + Range desteği, Content-Disposition (UTF-8 dahil), MIME, ETag.
- Çok parçalı indirme (1–32 bağlantı, varsayılan 8), IDM tarzı dinamik parça bölme.
- Range yoksa otomatik tek bağlantı; boyut bilinmiyorsa akış sonuna kadar.
- Tek `.part` geçici dosyası (önceden yer ayrılır), saniyede bir parça kontrol noktası.
- Duraklat / devam / iptal / baştan başlat / sil; uygulama kapanıp açılınca kaldığı yerden devam.
- If-Range ile sunucudaki dosya değişikliği algılanır → otomatik baştan indirme.
- Yeniden deneme: geçici hatalarda (kopma, zaman aşımı, 408/429/5xx) üstel bekleme.
- Disk alanı kontrolü, Windows için güvenli dosya adı, "dosya zaten var" politikası.
- Hız sınırı: genel, alternatif profil (saat aralığı), kuyruk bazlı, dosya bazlı.
- Kuyruk: eş zamanlı sınırı, öncelik, çalışma saatleri/günleri, saat bitince otomatik durdurup bekletme.
- SHA-256 hesaplama ve beklenen değerle doğrulama.
- Arayüz: Yeni indirme penceresi (canlı bilgi alma), satır işlemleri, canlı hız/kalan süre,
  6 sekmeli detay penceresi (parça haritası dahil), Ctrl+N / Ctrl+V, hata bildirimi.

### Testler
- 26 birim + 12 gerçek HTTP entegrasyon testi geçiyor (`cargo test -p nexus-core`).
- İnternetten gerçek dosyalar: npm typescript-5.6.2.tgz (SHA-512 resmi değerle aynı),
  rust-1.80.0 MSI 212 MB ve rust-1.79.0 MSI 206 MB (SHA-256 resmi değerle aynı).
- Uygulama indirme sırasında `kill -9` ile öldürüldü, yeniden açıldı, 18 parçalı (dinamik bölünmüş)
  indirme kaldığı yerden tamamlandı ve SHA-256 resmi değerle eşleşti.

## Aşama 3 — Masaüstü uygulaması ✅
- Sistem tepsisi (göster, tümünü duraklat/sürdür, çıkış; ipucunda canlı hız), kapatınca tepsiye küçültme.
- Windows açılışında başlatma (tepside küçültülmüş), tek örnek (ikinci açılış mevcut pencereyi öne getirir).
- Bildirimler: tamamlandı / hata (ayarlardan açılıp kapatılır).
- İndirme sürerken uyku modunu engelleme (Windows SetThreadExecutionState).
- Zamanlayıcı: kuyruk başlat/durdur, tek indirme başlat, tümünü duraklat; tekrarlı (saat + günler) veya tek seferlik.
- "Tüm indirmeler bitince": uygulamayı kapat / uyku / bilgisayarı kapat — 60 sn iptal edilebilir geri sayımla.
- "Doğrulanıyor" durumu (SHA-256 sırasında).
- Ayarları yedekleme / geri yükleme (ayarlar, kategoriler, kuyruklar, site kuralları, zamanlamalar).
- Proxy parolası Windows Kimlik Bilgisi Yöneticisi'nde; proxy/bağlantı testi düğmesi.
- Testler: 16 birim + 12 HTTP entegrasyon + 1 host = 29/29.

### Eksikler
- FTP henüz yok (URL doğrulaması açıkça "sonraki sürüm" diyor).
- Sistem tepsisi, bildirim, başlangıç kaydı ve güç işlemleri yalnızca Windows'ta doğrulanabilir
  (bu ortamda tepsi alanı yok); Windows testinde kontrol edilecek.
- Dil seçimi: arayüz metinlerinin çoğu doğrudan Türkçe; İngilizce sözlük yalnızca menü/durumlar için.
