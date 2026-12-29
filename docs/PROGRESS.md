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

## Aşama 4 — Chrome uzantısı ✅
- Manifest V3, sabit uzantı kimliği (`appoaemllhhmcbkkfaccakdkomlngfee`), service worker, popup, ayarlar, onay penceresi.
- İndirme yakalama: `downloads.onCreated` → duraklat → uygulamaya gönder → Chrome indirmesini iptal et. Gönderim başarısızsa Chrome indirmesi devam eder.
- 7 sağ tık menüsü, seçili metinden URL doğrulama, dosya türü / site kuralları (hariç tut, zorunlu).
- Video algılama: `<video>`/`<source>` + webRequest ile MP4/WebM/OGG/HLS/DASH; Shadow DOM içinde özgün indirme düğmesi. DRM (EME) ve şifreli HLS reddedilir.
- Testler: 8/8 birim testi, gerçek Chrome'da 7/7 uçtan uca kontrol.

## Aşama 5 — Native Messaging ✅
- `nexus-host` (Chrome çerçeveleme, 4 MB giriş / 1 MB çıkış sınırı, izinli mesaj listesi) ↔ uygulama: kullanıcıya özel yerel soket (Windows'ta named pipe).
- Uygulama kapalıysa host onu `--minimized` ile başlatır (yalnızca indirme ekleme / uygulamayı açma isteklerinde).
- Çerez ve User-Agent yalnızca bellekte tutulur, diske ve arayüze yazılmaz.
- Gerçek uçtan uca test: Chrome → host → uygulama → indirme tamamlandı, Chrome'da çift dosya oluşmadı, sunucuya çerez iletildi.
- HLS (şifresiz, VOD) indirme ve birleştirme.

## Aşama 6 — Test ✅
- Windows 11 (kullanıcının bilgisayarı), `v0.1.0-test.1`: sessiz kurulum, HKCU tarayıcı kayıtları (Chrome/Edge/Brave/Chromium), host `hello`/`open_app`, 10 MB gerçek indirme (SHA-256 eşleşti), tek kopya kilidi, zorla kapatma sonrası veritabanı.
- Chrome 158 + uzantı: bağlantı yakalama (nodejs.org 32 MB zip, SHA-256 resmi değerle aynı), Chrome indirmesi iptal edildi, sağ tık menüsü, video düğmesi ve MP4 indirme.
- 100 MB: %31'de duraklat/sürdür; %70'te `taskkill /F`, yeniden açılışta kaldığı yerden devam, son dosya SHA-256 eşleşti. Sunucu 429 ile bağlantı sınırladığında otomatik yeniden deneme.
- Bulunan ve düzeltilen hatalar: uygulamanın host borularını miras alması; "Son 7 gün" grafiğinin UTC kullanması; sürdürülen indirmede durumun "Bilgi alınıyor"da kalması.

## Aşama 7 — Paketleme ✅ (imzalama hariç)
- NSIS (.exe) ve MSI (tr-TR, en-US) kurulum; `nexus-host.exe` pakete dahil; kurulumda `--register-native-host` ile tarayıcı kaydı, kaldırmada temizlik.
- `v*` etiketinde CI, kurulum dosyalarını ve uzantı zip'ini GitHub Release'e yükler.
- Güncelleme altyapısı: uygulama açılışta GitHub Releases'ı denetler, yeni sürüm varsa kurulum bağlantısını gösterir (Ayarlar → Hakkında'dan elle de). Kurulum imzasız olduğu için sessiz otomatik kurulum bilerek yapılmıyor.
- Ayar yedekleme/geri yükleme (proxy parolası hariç).
- Belgeler: `docs/KURULUM.md`, `docs/KULLANIM.md`.
- Uzantı: Alt + tıklama ile yakalamayı tek seferlik atlama.

### Bilinen eksikler
- Kod imzalama sertifikası yok (SmartScreen uyarısı). Chrome Web Mağazası yayını yapılmadı (geliştirici modunda yükleme).
- blob/MSE akışları algılanamaz (Chrome kısıtı); POST ile başlayan indirmeler aktarılamayabilir. WebM DASH, ffmpeg yoksa sesi ayrı dosyaya yazar (ffmpeg varsa tek .webm); çok bölümlü DASH ve bayt aralıklı SegmentList desteklenmez. FTP proxy kullanmaz.
- Çerezler yalnızca bellekte tutulduğu için oturum gerektiren bir indirme, uygulama yeniden açıldıktan sonra devam edemeyebilir.
- İngilizce arayüz çevirisi kısmi. Firefox desteği yok (gelecek sürüm).
- Windows'ta henüz elle denenmeyenler: MSI kurulumu, kaldırma, tepsi menüsü, uyku/kapatma eylemleri, Edge.

## Sonraki sürüm (test.6 sonrası)
- YouTube ve video siteleri (yt-dlp): kalite listesi, görüntü+ses birleştirme (ffmpeg), duraklat/sürdür, Türkçe hata açıklamaları. Araçlar (yt-dlp, ffmpeg, Deno) bulunur ya da resmî kaynaktan SHA-256 doğrulamalı indirilir; yt-dlp haftalık güncellenir. Uzantıda "Bu videoyu indir" düğmesi ve sağ tık menüsü. Testler: yerel sayfa + gerçek yt-dlp ile indirme, duraklat/sürdür, DASH birleştirme ve yalnızca ses (yt-dlp yoksa atlanır); araç indirme testi (internet, `--ignored`). Gerçek YouTube denemesi PC'de yapılacak.
- DRM'li içerik bilerek desteklenmez.

## Önceki sürüm (test.4 adayı)
- FTP/FTPS indirme: REST ile çok parçalı ve kaldığı yerden devam, 421'de bağlantı azaltma, parola gizleme (3 test, yerel FTP sunucusu).
- DASH indirme: SegmentTemplate ($Number$/$Time$/SegmentTimeline), SegmentList, tek dosya; görüntü + ses tek MP4'te birleştirilir (kutu düzeyinde, yeniden kodlama yok). ffmpeg ile üretilen gerçek akışla ffprobe/ffmpeg doğrulaması (test, ffmpeg yoksa atlanır). DRM ve canlı sunumlar reddedilir.
- Sunucu bağlantı sınırlaması (429/503): bağlantı sayısı düşürülür, Retry-After beklenir.
- Edge'de http zip bulgusu: sunucu (thinkbroadband) bu IP'ye 403 döndürüyordu; indirme hiç başlamadığı için uzantının yakalayacağı bir şey yoktu. Uzantı hatası değil.
