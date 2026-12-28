# Nexus Download Manager: Gizlilik Politikası

Son güncelleme: 28 Aralık 2026

Nexus Download Manager ("Nexus") bir masaüstü indirme yöneticisi ve ona bağlı bir tarayıcı eklentisinden oluşur. Bu politika hem uygulamayı hem eklentiyi kapsar.

## Kısaca
- Nexus hiçbir veriyi geliştiriciye veya üçüncü bir sunucuya **göndermez**. Analitik, reklam veya izleme kodu yoktur.
- Eklentinin topladığı her şey yalnızca aynı bilgisayardaki Nexus uygulamasına, tarayıcının "Native Messaging" kanalıyla iletilir. Bu kanal ağ kullanmaz.
- Veriler satılmaz, paylaşılmaz, kredi değerliliği veya reklam amacıyla kullanılmaz.

## Eklentinin işlediği veriler
| Veri | Neden | Nereye gider |
|---|---|---|
| İndirilen dosyanın adresi (URL), adı, boyutu, sayfa adresi (referrer) | İndirmeyi Nexus'a devretmek | Yalnızca yerel Nexus uygulaması |
| O adrese ait çerezler ve tarayıcının User-Agent bilgisi | Oturum gerektiren dosyaların (ör. giriş yapılmış sitelerdeki) aynı yetkiyle indirilebilmesi | Yalnızca yerel Nexus uygulaması; indirme bitince saklanmaz |
| Sayfadaki video/ses akışlarının adresleri | "Bu videoyu indir" düğmesini göstermek | Tarayıcı belleği; yalnızca düğmeye basınca uygulamaya gider |
| Eklenti ayarları (yakalama açık/kapalı, site kuralları) | Tercihleri hatırlamak | Tarayıcının yerel depolaması |

Eklenti, ziyaret ettiğiniz sayfaların içeriğini, şifrelerinizi, form verilerinizi veya tarama geçmişinizi toplamaz ve kaydetmez.

## Uygulamanın sakladığı veriler
- İndirme listesi, geçmiş ve ayarlar bilgisayarınızdaki yerel bir veritabanında (`%LOCALAPPDATA%\Nexus Download Manager`) tutulur.
- Günlük dosyalarına çerez, parola veya yetki başlıkları yazılmaz.
- Video sitelerinde tarayıcı çerezlerinin kullanılması varsayılan olarak **kapalıdır**; yalnızca Ayarlar > Video siteleri'nden açarsanız kullanılır ve geçici dosya iş bitince silinir.

## Uygulamanın kendi yaptığı ağ istekleri
- İndirmek istediğiniz dosyaların sunucuları.
- Güncelleme denetimi: GitHub'daki sürüm sayfası (ayarlardan kapatılabilir).
- Video siteleri için yardımcı araçların (yt-dlp, ffmpeg, Deno) GitHub'dan indirilmesi; dosyalar SHA-256 ile doğrulanır.

## Silme
Uygulamayı kaldırmak yerel verileri siler. Eklentiyi kaldırmak eklenti ayarlarını siler. İndirme geçmişini uygulama içinden istediğiniz zaman temizleyebilirsiniz.

## İletişim
Sorular için: https://github.com/sadrisadri710/nexus-dowland-manager/issues
