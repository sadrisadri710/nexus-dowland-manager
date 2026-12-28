# Kullanım Kılavuzu

## İndirme ekleme
- **Yeni indirme** düğmesi (`Ctrl+N`) veya **URL yapıştır** (`Ctrl+V`) ile adresi girin. Nexus sunucudan dosya adını, boyutunu ve türünü alır. Sunucu bunları vermezse alanlarda "Bilinmiyor" görünür.
- Pencerede dosya adını, kayıt klasörünü, bağlantı sayısını (1–32, varsayılan 8) ve kuyruğu değiştirebilirsiniz. Klasör, dosya türüne göre kendiliğinden seçilir (Videolar, Müzikler, Belgeler, Arşivler, Programlar…).
- **Tarayıcıdan:** Uzantı açıkken desteklenen bir dosyaya tıkladığınızda indirme Nexus'a geçer ve Chrome aynı dosyayı ayrıca indirmez. Oturum gerektiren sitelerde çerezler Nexus'a aktarılır; bu bilgiler diske yazılmaz.

## FTP
`ftp://` ve `ftps://` (açık TLS, AUTH TLS) adresleri desteklenir. Kullanıcı adı ve parola adreste verilebilir: `ftp://kullanici:parola@sunucu/yol/dosya.zip`; verilmezse anonim giriş yapılır. Sunucu `REST` komutunu destekliyorsa dosya çok parçalı indirilir ve kaldığı yerden devam eder; desteklemiyorsa tek bağlantı kullanılır. Parola hata mesajlarına ve günlüklere yazılmaz. FTP bağlantıları proxy ayarlarını kullanmaz. Klasör indirme ve örtük FTPS (990 portu) desteklenmez.

## İndirme listesi
Her satırda: başlat, duraklat, devam ettir, iptal, yeniden başlat, sil, klasörde göster, URL kopyala ve özellikler. Satıra çift tıklayınca ayrıntı penceresi açılır. Pencerede altı sekme var: genel bilgi, bağlantı, parça durumları, HTTP başlıkları, geçmiş ve hatalar. Dosya bazında hız sınırı da buradan verilir.

## Çok parçalı indirme ve devam etme
- Sunucu destekliyorsa dosya parçalara bölünür ve parçalar aynı anda indirilir. Biten bağlantılar, kalan en büyük parçayı ikiye bölerek yardıma gider.
- Sunucu parçalı indirmeyi desteklemiyorsa tek bağlantıya geçilir. Bu durumda duraklatılan indirme baştan başlar; ayrıntı penceresinde "Devam ettirilebilir: Hayır" yazar.
- Uygulama kapansa veya elektrik gitse bile parça durumları her saniye kaydedilir. Uygulama yeniden açıldığında yarım indirmeler **Duraklatıldı** durumunda görünür; **Devam ettir** ile kaldığı yerden sürer.
- Sunucudaki dosya bu arada değiştiyse (boyut veya ETag farklıysa), bozuk dosya oluşmasın diye indirme baştan başlar.

## Hız sınırı
**Ayarlar → Hız** bölümünde genel sınır, alternatif hız profili ve bu profilin otomatik devreye gireceği saatler ayarlanır. Kuyruk bazında sınır **Kuyruklar** sayfasında, dosya bazında sınır ise ayrıntı penceresinde verilir. 0 değeri sınırsız demektir.

## Kuyruklar ve zamanlayıcı
- **Kuyruklar:** Her kuyruğun aynı anda indireceği dosya sayısı, çalışma saatleri ve günleri, hız sınırı ve sırası ayrı ayrı ayarlanır. Çalışma saati dışında kuyruk otomatik durur, saati gelince kendiliğinden devam eder.
- **Zamanlanmış indirmeler:** Belirli bir tarih ve saatte bir kuyruğu başlatın veya durdurun.
- **İndirmeler bitince:** Uygulamayı kapat, bilgisayarı uyut veya kapat. Bu işlemlerden önce 60 saniyelik bir geri sayım çıkar ve iptal edebilirsiniz.
- İndirme sürerken bilgisayarın uykuya geçmesi engellenebilir (Ayarlar → Genel).

## Video ve medya
Uzantı, sayfadaki MP4/WebM/OGG videolarını ve şifresiz HLS (`.m3u8`) akışlarını algılar. Algıladığında sağ altta bir indirme düğmesi gösterir; düğme başlığı, biçimi, çözünürlüğü ve biliniyorsa boyutu listeler.

**Sınırlar (bilerek):**
- DRM korumalı içerik (Netflix, Disney+ gibi) ve şifreli HLS indirilmez. Bu korumaları aşmaya çalışılmaz.
- `blob:` adresli, sayfanın kendi kodu ile oluşturulan akışlar (MSE) Chrome tarafından uzantıya açılmaz.
- Canlı yayınlar ve birden çok bölümlü (reklam araları gibi) DASH sunumları indirilmez.

**DASH (`.mpd`):** En yüksek kalitedeki görüntü ve ses izleri indirilir. İkisi de MP4 ise tek bir `.mp4` dosyasında birleştirilir; WebM akışlarında ses, `<ad> (ses).webm` adıyla ayrı bir dosyaya yazılır (birleştirme için harici bir araç gerekmez, ancak WebM birleştirme henüz yok).

## Ayarlar
| Bölüm | İçerik |
|---|---|
| Genel | Windows açılışında başlat, tepsi, tema, dil, bildirimler, uyku engelleme, güncelleme denetimi |
| Bağlantı | Varsayılan bağlantı sayısı, eş zamanlı indirme, zaman aşımı, yeniden deneme sayısı ve aralığı |
| İndirme | İndirme ve geçici dosya klasörü, çok parçalı indirme, üzerine yazma politikası, SHA-256 doğrulama |
| Hız | Genel sınır, alternatif profil ve saatleri |
| Dosya türleri | Kategoriler, klasör eşleştirmeleri, uzantılar |
| Tarayıcı | Yakalanacak/hariç uzantılar, site kuralları, bağlı tarayıcılar |
| Proxy | Sistem, yok, HTTP, HTTPS veya SOCKS5; kullanıcı adı/parola; bağlantı testi |
| Hakkında | Sürüm, veri klasörü, yedekleme ve geri yükleme, güncelleme denetimi |

## Uzantı ayarları
Uzantı simgesine sağ tıklayıp **Seçenekler**'i açın. Bu sayfada şunlar ayarlanır: indirme yakalamayı açma/kapama, video algılama ve düğmesi, yakalanacak dosya türleri, en küçük dosya boyutu, hariç tutulan ve yakalamanın zorunlu olduğu siteler, indirmeden önce onay ve bildirimler. Kısa süreliğine yakalamayı atlamak için tıklarken **Alt** tuşunu basılı tutun.

## Sağ tık menüsü
Bir bağlantıya sağ tıklayınca şu seçenekler çıkar: *Nexus ile indir*, *Bağlantıyı hemen indir*, *Kuyruğa ekle*, *Daha sonra indir* ve *Adresi kopyala*. Seçili bir metin üzerinde *Seçili metni URL olarak indir* çıkar; metin geçerli bir http/https adresi değilse reddedilir. Video, ses ve resim üzerinde *Medyayı indir* seçeneği çıkar.

## Hata mesajları
Hatalar Türkçe gösterilir, **Geçmiş** sayfasında saklanır ve istenirse bildirim olarak da gelir. Ağ kopmaları ve sunucunun bağlantı sınırlaması (HTTP 429/503) gibi geçici hatalarda Nexus belirlenen aralıklarla kendisi yeniden dener. Kalıcı hatalarda (404, erişim reddi, disk dolu) indirme **Hata** durumunda durur ve nedeni satırda görünür.
