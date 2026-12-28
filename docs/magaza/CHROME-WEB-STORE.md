# Chrome Web Store ve Edge Eklentileri: gönderim metinleri

Paket: CI'daki `nexus-extension-store` çıktısı ya da `cd extension && node build.mjs --store` ile üretilen `extension/nexus-extension-store.zip`.
IDM'nin yolu izlenir: eklenti Chrome Web Mağazası'nda ve Microsoft Edge Eklentileri'nde **ayrı ayrı, herkese açık** yayınlanır; kurulum her iki kimliği de kayıt defteriyle tarayıcılara tanıtır. Mağaza paketi kurulumla gelen eklentiyle aynı özelliklere sahiptir (YouTube dahil).

Risk: Chrome Web Mağazası kuralları "telif hakkıyla korunan içeriğin izinsiz indirilmesini kolaylaştırmayı" yasaklar ve YouTube indirme özelliği olan eklentileri reddedebilir ya da sonradan kaldırabilir. Ret gelirse kurulumla gelen eklenti çalışmaya devam eder; mağaza paketi YouTube düğmesi kapatılarak yeniden gönderilebilir.

## Temel bilgiler
- **Ad:** Nexus Download Manager
- **Kategori:** Verimlilik (Productivity) → Araçlar
- **Dil:** Türkçe
- **Kısa açıklama (≤132 karakter):** Tarayıcı indirmelerini Nexus Download Manager'a aktarır: çok bağlantılı hızlı indirme, duraklat/sürdür, kuyruk ve zamanlayıcı.

## Ayrıntılı açıklama
Nexus Download Manager eklentisi, tarayıcıda başlattığınız indirmeleri bilgisayarınızdaki Nexus uygulamasına devreder. Nexus dosyayı birden çok bağlantıyla indirir, bağlantı koptuğunda kaldığı yerden sürdürür, indirmeleri kuyruğa ve zamanlayıcıya bağlar.

Özellikler:
• İndirmeleri otomatik yakalar; boyut sınırı ve site kurallarıyla neyin yakalanacağını siz seçersiniz
• Sağ tık menüsü: "Nexus ile indir", "Sayfadaki tüm bağlantıları Nexus'a gönder"
• Sayfadaki video ve ses akışlarını (HLS/DASH) bulur ve tek tıkla gönderir
• Video sitelerinde "Bu videoyu indir" düğmesi; kaliteyi Nexus'ta seçersiniz
• Oturum gerektiren dosyalar için çerezleri yalnızca yerel uygulamaya iletir
• Türkçe arayüz

Gereksinim: Nexus Download Manager masaüstü uygulaması (Windows). Ücretsiz: https://github.com/sadrisadri710/nexus-dowland-manager/releases

DRM ile korunan içerikleri indirmez ve hiçbir erişim korumasını aşmaz.

## Tek amaç (Single purpose)
Tarayıcıdaki indirmeleri ve medya bağlantılarını kullanıcının bilgisayarındaki Nexus Download Manager uygulamasına aktarmak.

## İzin gerekçeleri
- **downloads:** Tarayıcının başlattığı indirmeyi görmek, iptal edip Nexus'a devretmek.
- **nativeMessaging:** Aynı bilgisayardaki Nexus uygulamasıyla konuşmak (ağ kullanılmaz).
- **cookies:** Giriş gerektiren dosyaların aynı oturumla indirilebilmesi için, yalnızca indirilen adresin çerezlerini yerel uygulamaya iletmek.
- **webRequest:** Sayfanın yüklediği video/ses akışlarını (m3u8, mpd) ve indirme yanıtlarının boyut/tür bilgisini görmek. İstekler değiştirilmez veya engellenmez.
- **contextMenus:** "Nexus ile indir" sağ tık menüsü.
- **scripting:** Sayfadaki bağlantıları toplamak ve "indir" düğmesini göstermek için içerik betiğini çalıştırmak.
- **storage:** Eklenti ayarlarını ve site kurallarını saklamak.
- **notifications:** İndirmenin Nexus'a aktarıldığını veya uygulamanın kapalı olduğunu bildirmek.
- **tabs:** Etkin sekmenin adresini (referrer) ve bulunan medyayı o sekmeyle eşlemek.
- **Ana makine izni (<all_urls>):** İndirmeler ve medya her sitede olabileceği için; içerik okunmaz, yalnızca indirme ve medya istekleri izlenir.

## Uzaktan kod
Hayır. Eklenti tüm kodunu paketin içinde taşır; uzaktan betik yüklemez.

## Veri kullanımı beyanı
İşaretlenecekler: "Web geçmişi" yok; "Kimlik doğrulama bilgileri" yok; yalnızca **"Web sitesi içeriği"** (indirme ve medya adresleri) ve çerezler, tek amaç için ve yalnızca yerelde.
Üç onay kutusunun hepsi işaretlenir (satılmaz; tek amaç dışında kullanılmaz; kredi değerliliği için kullanılmaz).
Gizlilik politikası adresi: https://github.com/sadrisadri710/nexus-dowland-manager/blob/main/docs/GIZLILIK.md

## Görseller
- Simge 128×128: `extension/icons/128.png`
- Ekran görüntüleri 1280×800: `docs/magaza/ekran-*.png`
- Küçük tanıtım görseli 440×280: `docs/magaza/tanitim-440x280.png`

## Görünürlük
Herkese açık (Public). IDM de mağazada herkese açık yayınlıyor.

## Microsoft Edge Eklentileri
- Hesap: Microsoft Partner Center (ücretsiz), https://partner.microsoft.com/dashboard/microsoftedge
- Aynı zip, aynı metinler ve görseller kullanılır. Edge ayrı bir kimlik verir.

## Yayından sonra
1. Chrome Web Mağazası'nın verdiği 32 harflik kimliği `config/brand.json` → `storeExtensionId`, Edge'in verdiğini `edgeStoreExtensionId` alanına yazın.
2. Yeni sürüm derlendiğinde kurulum Chrome ve Brave'e Chrome kimliğini, Edge'e Edge kimliğini (yoksa Chrome kimliğini) tanıtır. Tarayıcı bir kez "Eklenti eklendi, etkinleştirilsin mi?" diye sorar.
3. Native host iki kimliğe de izin verir; kurulumla gelen geliştirici eklentisi de çalışmaya devam eder.
