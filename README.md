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
