# Nexus Telegram botu (aracı sunucu)

Uygulamadaki **Sorun Bildir** iletilerini gizli bir Telegram grubuna aktarır, kanala bağlı
tartışma grubunda ve bota özelden yazanlara karşılama mesajı verir. Bot anahtarı yalnız
Cloudflare'de durur; uygulamada ve bu depoda yoktur. Yeni sürüm duyurusunu ise GitHub
derlemesi gönderir (aşağıda 5. adım).

## Kurulum (bir kez)

1. **Bot:** Telegram'da @BotFather → `/newbot`. Verilen anahtarı kimseyle paylaşma.
2. **Kanal ve gruplar:** duyuru kanalı, kanala bağlı tartışma grubu ve yalnız senin olduğun
   gizli bir grup aç. Botu üçüne de yönetici olarak ekle.
3. **Cloudflare:** dash.cloudflare.com → Workers & Pages → Create → Worker. Adı `nexus-bot`.
   "Edit code" ile `worker.js` dosyasının içeriğini yapıştır → Deploy.
   - Settings → Bindings → KV namespace ekle, değişken adı `RATE`.
   - Settings → Variables and Secrets → **Secret** olarak ekle:
     - `BOT_TOKEN`: BotFather'ın anahtarı
     - `WEBHOOK_SECRET`: rastgele uzun bir metin (en az 32 karakter; yalnız İngilizce harf, rakam, `_` ve `-`). Sonradan değiştirirsen 4. adımı yeniden yap.
     - `REPORT_CHAT_ID`: şimdilik `0`, 4. adımda değiştirilecek
4. Tarayıcıda `https://nexus-bot.<hesabın>.workers.dev/kurulum?anahtar=<WEBHOOK_SECRET>` aç.
   "Telegram bağlantısı kuruldu" yazmalı. Sonra botu gizli grupta **önce yönetici yap** (grup bu sırada süper gruba dönüşüp kimliği değişebilir), ardından gruba `/kimlik` yaz (yanıt gelmezse `/kimlik@botunun_adi`); botun söylediği
   sayıyı (`-100…`) `REPORT_CHAT_ID` olarak gir.
5. **Duyuru:** GitHub deposu → Settings → Secrets and variables → Actions → New secret:
   `TELEGRAM_BOT_TOKEN` (aynı anahtar) ve `TELEGRAM_CHANNEL_ID` (`@kanaladi` ya da kanala `/kimlik` yazınca botun söylediği `-100…`).
6. Uygulamaya sunucunun adresi `config/brand.json` içindeki `reportEndpoint` alanına
   `https://nexus-bot.<hesabın>.workers.dev/bildir` olarak yazılır ve yeni sürüm derlenir.

## Güvenlik

- Bildirim uç noktası herkese açıktır: boyut sınırı, alan denetimi, IP ve kimlik başına
  saatte 5 bildirim sınırı vardır. İletiler düz metin gider (`parse_mode` yok).
- Telegram'dan gelen istekler `WEBHOOK_SECRET` başlığıyla doğrulanır.
- Kullanıcı kimliği (`NX-XXXX-XXXX`) rastgeledir ve doğrulanmaz; yalnız ayırt etmeye yarar.
- Sunucu günlüğüne ileti ya da anahtar yazılmaz.
