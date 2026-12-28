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

## 2. Chrome / Edge / Brave eklentisi

Eklenti Nexus kurulumuyla birlikte gelir ve `%APPDATA%\com.nexusdm.app\tarayici-eklentisi` klasörüne yerleşir. Nexus her güncellendiğinde bu klasör de kendiliğinden yenilenir; tarayıcı eklentiyi aynı yerden yüklemeye devam eder.

Nexus ilk açılışta, bağlı bir tarayıcı yoksa **Tarayıcı eklentisini kur** penceresini gösterir (sonra açmak için: Ayarlar > Tarayıcı > *Eklentiyi kur / bağlantıyı denetle*):

1. Tarayıcınızı seçip **aç, adresi kopyala**ya basın; açılan pencerede adres çubuğuna Ctrl+V yapıp Enter'a basın (tarayıcılar bu sayfayı dışarıdan açmaya izin vermez).
2. Sağ üstten **Geliştirici modu**nu açın.
3. **Paketlenmemiş öğe yükle**'ye basın (yolu pencerede **Yolu kopyala** ile alın), açılan pencerenin adres çubuğuna **Ctrl+V** ile yolu yapıştırıp **Klasör seç**'e basın.
4. Pencere eklentinin bağlandığını kendiliğinden görür ve "Eklenti bağlandı" der.

Chrome, Web Mağazası dışındaki eklentilerin kullanıcıya sorulmadan kurulmasına izin vermez; bu yüzden bu adımlar bir kez gerekir.

Geliştirici eklentisinin kimliği her zaman `appoaemllhhmcbkkfaccakdkomlngfee` olur. Köprü yalnızca izinli kimliklere yanıt verir.

### Mağaza sürümü
Eklenti Chrome Web Mağazası'nda ve Edge Eklentileri'nde yayınlanınca kimlikleri `config/brand.json` → `storeExtensionId` ve `edgeStoreExtensionId` alanlarına yazılır. Bundan sonraki kurulumlar eklentiyi Chrome, Edge ve Brave'e kendisi tanıtır; tarayıcı yeniden açıldığında bir kez "etkinleştirilsin mi?" diye sorar. Gönderim metinleri ve görseller: `docs/magaza/`.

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
