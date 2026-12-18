# Kurulum Kılavuzu

Bu kılavuz Nexus Download Manager'ı Windows 10/11'e kurmayı ve Chrome/Edge uzantısını bağlamayı anlatır.

## 1. Masaüstü uygulaması

1. [Sürümler sayfasından](https://github.com/sadrisadri710/nexus-dowland-manager/releases) en yeni sürümü açın.
2. `Nexus.Download.Manager_<sürüm>_x64-setup.exe` dosyasını indirip çalıştırın. Kurmak için yönetici izni gerekmez; uygulama yalnızca sizin kullanıcınız için kurulur.
   - Kurulum dosyası henüz dijital olarak imzalı değil. Windows SmartScreen "Windows bilgisayarınızı korudu" uyarısı gösterirse **Ek bilgi → Yine de çalıştır** seçin.
   - Aynı sayfada MSI paketleri de var (`_tr-TR.msi` Türkçe arayüzlü). MSI, uygulamayı tüm kullanıcılar için Program Files'a kurar ve **yönetici izni** ister. Bu yüzden sessiz kurulum (`msiexec /i … /qn`) yalnızca yönetici komut isteminden çalışır. MSI ile kurulduğunda tarayıcı köprüsü, uygulama ilk açıldığında her kullanıcı için kaydedilir. Ev kullanımı için `setup.exe` önerilir.
3. Kurulum şunları kendiliğinden yapar:
   - Uygulamayı `%LOCALAPPDATA%\Nexus Download Manager` klasörüne kurar. Masaüstüne ve Başlat menüsüne kısayol ekler.
   - Tarayıcı köprüsünü (`nexus-host.exe`) Chrome, Edge, Brave ve Chromium için kaydeder. Kayıtlar `HKCU\Software\…\NativeMessagingHosts\com.nexusdm.host` altına yazılır.
4. Uygulama gerekirse WebView2'yi kurar. Windows 10/11'de WebView2 zaten bulunur.

Uygulama her açılışta tarayıcı kaydını yeniden doğrular. Uygulamanın yerini taşısanız bile köprü çalışmaya devam eder.

## 2. Chrome / Edge uzantısı

Uzantı henüz Chrome Web Mağazası'nda değil. Geliştirici modunda yüklenir:

1. Sürüm sayfasından `nexus-chrome-extension.zip` dosyasını indirin. Zip'i **kalıcı** bir klasöre açın, örneğin `C:\Nexus\uzanti`. Uzantı o klasörden çalışır, klasörü silmeyin.
2. Chrome'da `chrome://extensions` sayfasını açın (Edge'de `edge://extensions`).
3. Sağ üstten **Geliştirici modu**nu açın.
4. **Paketlenmemiş öğe yükle** düğmesine basıp açtığınız klasörü seçin.
5. Araç çubuğundaki Nexus simgesine tıklayın. Durum **Bağlı** görünmelidir.

Uzantı kimliği her zaman `appoaemllhhmcbkkfaccakdkomlngfee` olur. Köprü yalnızca bu kimliğe izin verir.

### Chrome Web Mağazası'nda yayınlama (geliştiriciler için)
- `extension` klasöründe `npm ci && node build.mjs --minify` çalıştırın, ardından `dist` klasörünü zip'leyin.
- Mağaza yeni bir uzantı kimliği verir. Bu kimliği `config/brand.json` → `extensionIds` listesine ekleyip uygulamayı yeniden derleyin. Böylece köprü iki kimliği de kabul eder.
- Mağazaya yüklemeden önce `manifest.json` içindeki `key` alanını kaldırın. Bu anahtar yalnızca geliştirici kurulumunda sabit kimlik için kullanılır.

## 3. Bağlantı sorunları

| Popup'ta görünen | Anlamı / çözüm |
|---|---|
| Bağlı | Her şey çalışıyor. |
| Uygulama bulunamadı | Masaüstü uygulaması kurulu değil veya kayıt silinmiş. Uygulamayı bir kez açın; kaydı kendisi yeniler. |
| Bağlantı kesildi | Uygulama kapalı. Bir indirme gönderdiğinizde uzantı uygulamayı kendisi başlatır. |
| Bağlantı kuruluyor | Birkaç saniye bekleyin. Durum değişmezse Chrome'u yeniden başlatın. |

## 4. Güncelleme

Uygulama açılışta yeni sürüm olup olmadığını denetler. Yeni sürüm varsa üstte bir bildirim çıkar; **Kurulumu indir** düğmesi sürüm dosyasını açar. Yeni kurulumu mevcut kurulumun üzerine çalıştırabilirsiniz; indirmeler, kuyruklar ve ayarlar korunur. Denetimi **Ayarlar → Genel** bölümünden kapatabilirsiniz. Elle denetlemek için **Ayarlar → Hakkında → Güncellemeleri denetle** kullanılır.

Otomatik sessiz güncelleme bilerek kullanılmıyor. Kurulum dosyaları imzalı olmadığı için doğrulanmamış bir dosyayı kendiliğinden çalıştırmak güvenli olmaz. İmzalama eklendiğinde Tauri'nin imzalı güncelleyicisine geçilecek.

## 5. Yedekleme ve geri yükleme

**Ayarlar → Hakkında → Ayarları yedekle** ayarları, kategorileri, kuyrukları, zamanlamaları ve site kurallarını tek bir `.json` dosyasına yazar. Proxy parolası Windows Kimlik Bilgisi Yöneticisi'nde tutulur ve yedeğe **yazılmaz**. **Yedekten geri yükle** ile başka bir bilgisayara taşıyabilirsiniz.

Veriler: `%APPDATA%\com.nexusdm.app\nexus.db` (SQLite). Yarım kalan parçalar ayarlardaki geçici klasörde tutulur.

## 6. Kaldırma

**Ayarlar → Uygulamalar → Nexus Download Manager → Kaldır.** Kaldırıcı uygulamayı kapatır, tarayıcı kayıtlarını ve Windows açılışı kaydını siler. İndirdiğiniz dosyalara dokunmaz. Kişisel verileri de silmek için `%APPDATA%\com.nexusdm.app` klasörünü elle silin. Ardından uzantıyı `chrome://extensions` sayfasından kaldırın.
