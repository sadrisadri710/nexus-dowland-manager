# Nexus Download Manager — Mimari

## Bileşenler

```
nexus-dm/
├─ config/brand.json          Ürün adı, kimlik, renkler (ad değişikliği tek yerden)
├─ crates/
│  ├─ nexus-core/             Arayüzden bağımsız Rust çekirdeği
│  │  ├─ db.rs                SQLite (WAL), şema geçişleri, çökme kurtarma
│  │  ├─ models.rs            Download, Segment, Category, Queue, ...
│  │  ├─ settings.rs          Bölümlü, varsayılanlı ve doğrulanan ayarlar
│  │  ├─ categories.rs        Uzantıya göre otomatik sınıflandırma
│  │  └─ (Aşama 2) engine/    İndirme motoru: probe, parçalar, hız sınırı, kuyruk
│  └─ nexus-host/             Chrome Native Messaging köprüsü (ayrı küçük .exe)
├─ apps/desktop/
│  ├─ src-tauri/              Tauri 2 kabuğu: komutlar, durum, (sonra) tepsi, bildirim
│  └─ src/                    React + TypeScript + Tailwind arayüz
└─ extension/                 (Aşama 4) Chrome MV3 uzantısı
```

## Veri akışı

```
Chrome uzantısı ──(Native Messaging: stdin/stdout, 4 bayt uzunluk + JSON)──▶ nexus-host.exe
nexus-host.exe ──(Windows named pipe, yalnızca geçerli kullanıcı)──▶ Masaüstü uygulaması
Masaüstü uygulaması ──(Tauri invoke / event)──▶ React arayüzü
Masaüstü uygulaması ──▶ nexus-core (motor + SQLite)
```

### Neden ayrı bir native host?
Chrome, Native Messaging sürecini her bağlantıda kendisi başlatır ve uzantı
bağlantıyı kapatınca sonlandırır. Ana uygulama bu süreç olsaydı yaşam döngüsü
Chrome'a bağlı olurdu. Bu yüzden küçük bir köprü süreci kullanılır; ana uygulama
çalışmıyorsa köprü onu başlatır, ardından yerel boru üzerinden komut iletir.
Mesaj sınırları: Chrome → host 4 MB (bizim sınırımız), host → Chrome 1 MB (Chrome sınırı).

## Kalıcılık
- SQLite WAL kipi, `synchronous=NORMAL`, yabancı anahtarlar açık.
- Parça ilerlemeleri periyodik kontrol noktalarıyla (`checkpoint_segments`) yazılır.
- Açılışta `downloading/probing/retrying` durumundaki kayıtlar `paused` yapılır;
  parça ilerlemeleri korunduğu için kaldığı yerden devam edilir.

## Tablolar
downloads, download_segments, categories, queues, queue_items, settings,
browser_integrations, download_history, error_logs, schedules, site_rules.

## Bilinen platform sınırları
- Chrome MV3'te bir indirme `chrome.downloads.onCreated` ile yakalanıp iptal edilir
  ve masaüstüne aktarılır. POST ile başlayan ya da tek kullanımlık bağlantılı bazı
  indirmeler aktarılınca sunucu farklı yanıt verebilir; çerez ve referrer aktarımı
  uzantı tarafından yapılacak, aktarılamayan durumda Chrome'un kendi indirmesine dönülecek.
- DRM'li içerik (Widevine vb.) desteklenmez ve atlatılmaz.
