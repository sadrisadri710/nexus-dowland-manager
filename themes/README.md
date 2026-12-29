# Dönem temaları

Nexus açılışta `seasonal.json` dosyasını okur. Bugün `starts` ile `ends` arasındaysa kullanıcıya
temayı bir kez önerir. Kabul edilirse tema dönem sonuna kadar kullanılır, sonra önceki tema geri gelir.

- Yalnız veri: renkler `#rrggbb`, `mode` `dark`/`light`, `base` [r,g,b].
- Görsel `seasonal/` klasöründe durur (jpg/png/webp, en çok 4 MB). `sha256` görselin özetidir.
- Bir dönem en çok 45 gün sürebilir. `languages` boşsa tüm dillere gösterilir.
- Buraya yalnız proje sahibinin onayladığı temalar eklenir.
