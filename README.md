# Nexus Download Manager

Özgün tasarımlı, IDM alternatifi Windows indirme yöneticisi: Tauri 2 masaüstü
uygulaması + Chrome MV3 uzantısı + Native Messaging köprüsü.

## Geliştirme
Gerekenler: Rust (stable), Node 20+, Windows'ta WebView2 (Windows 10/11'de hazır).

```bash
cd apps/desktop
npm install
npm run tauri dev        # geliştirme
npm run tauri build      # Windows kurulum dosyaları (NSIS .exe + MSI)
cargo test --workspace   # çekirdek testleri (repo kökünde)
```

Mimari için `docs/ARCHITECTURE.md`, aşama durumları için `docs/PROGRESS.md`.

## Kullanıcılar için
- Kurulum, uzantıyı bağlama, güncelleme, yedekleme ve kaldırma: [`docs/KURULUM.md`](docs/KURULUM.md)
- Özellikler ve ayarlar: [`docs/KULLANIM.md`](docs/KULLANIM.md)
- İndirme: [Sürümler](https://github.com/sadrisadri710/nexus-dowland-manager/releases)

## Sürüm yayınlama
GitHub'da `v<sürüm>` biçiminde bir etiket oluşturulduğunda (ör. `v0.1.0-test.2`, Releases → Draft a new release) CI Windows kurulum dosyalarını ve uzantı zip'ini derleyip o sürüme yükler. Uygulamadaki güncelleme denetimi bu sürümleri okur (`config/brand.json` → `updateRepo`).
