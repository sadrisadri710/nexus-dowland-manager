// Nexus Download Manager — Telegram aracı sunucusu (Cloudflare Worker).
//
// POST /bildir     Uygulamadaki "Sorun Bildir" iletisini gizli gruba aktarır.
// POST /telegram   Telegram'ın gönderdiği güncellemeler: yeni gelenlere karşılama mesajı.
// GET  /kurulum    Telegram'a bu sunucunun adresini bildirir (WEBHOOK_SECRET ile korunur).
//
// Gizli değişkenler (Cloudflare panelinde "Variables and Secrets", depoya yazılmaz):
//   BOT_TOKEN        BotFather'ın verdiği anahtar
//   REPORT_CHAT_ID   Bildirimlerin gideceği gizli grubun kimliği (ör. -100123…)
//   WEBHOOK_SECRET   Rastgele uzun bir metin (Telegram'dan gelen isteği doğrulamak için)
// İsteğe bağlı: WELCOME_TEXT (karşılama metni). KV bağlaması: RATE (hız sınırı ve "karşılandı" kaydı).

const ID_RE = /^NX-[0-9A-HJKMNP-TV-Z]{4}-[0-9A-HJKMNP-TV-Z]{4}$/;
const KINDS = { hata: "Hata", oneri: "Öneri", diger: "Diğer" };
const LIMIT_PER_HOUR = 5;
const DEFAULT_WELCOME =
  "Merhaba, Nexus Download Manager topluluğuna hoş geldin! 👋\n\n" +
  "Yeni sürümler kanalda duyurulur. Bir sorun yaşarsan uygulamadaki \"Sorun Bildir\" düğmesini kullanabilirsin; " +
  "bildirimin kullanıcı kimliğinle birlikte bize ulaşır.";

export default {
  async fetch(req, env) {
    // Panele yapıştırırken kalan boşluk, satır sonu ya da baştaki "bot" kelimesi sorun çıkarmasın.
    if (typeof env.BOT_TOKEN === "string") {
      const token = env.BOT_TOKEN.trim().replace(/^bot/i, "").replace(/^["']|["']$/g, "");
      env = { BOT_TOKEN: token, REPORT_CHAT_ID: env.REPORT_CHAT_ID, WEBHOOK_SECRET: env.WEBHOOK_SECRET, WELCOME_TEXT: env.WELCOME_TEXT, RATE: env.RATE };
    }
    const url = new URL(req.url);
    try {
      if (req.method === "POST" && url.pathname === "/bildir") return await report(req, env);
      if (req.method === "POST" && url.pathname === "/telegram") return await update(req, env);
      if (req.method === "GET" && url.pathname === "/kurulum") return await setup(url, env);
      if (req.method === "GET" && url.pathname === "/") return new Response("Nexus bot çalışıyor.");
      return new Response("Bulunamadı", { status: 404 });
    } catch (e) {
      // Ayrıntı (anahtar, ileti) günlüğe yazılmaz.
      console.log("hata", e && e.name);
      return new Response("Sunucu hatası", { status: 500 });
    }
  },
};

const clean = (v, max) => (typeof v === "string" ? v.replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, "").trim().slice(0, max) : "");

const rateKey = (key) => `say:${key}:${Math.floor(Date.now() / 3600000)}`;
async function overLimit(env, key) {
  return parseInt((await env.RATE.get(rateKey(key))) || "0", 10) >= LIMIT_PER_HOUR;
}
// Yalnız Telegram'a ulaşan bildirimler sayılır; kurulum hatasında kullanıcının hakkı yanmaz.
async function count(env, key) {
  const k = rateKey(key);
  const n = parseInt((await env.RATE.get(k)) || "0", 10);
  await env.RATE.put(k, String(n + 1), { expirationTtl: 3700 });
}

async function tgFull(env, method, body) {
  const r = await fetch(`https://api.telegram.org/bot${env.BOT_TOKEN}/${method}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  let j = {};
  try { j = await r.json(); } catch { /* yok */ }
  if (!r.ok) console.log(`telegram ${method} başarısız: ${j.error_code || r.status} ${j.description || ""}`);
  return { ok: r.ok, parameters: j.parameters };
}

async function tg(env, method, body) {
  const r = await fetch(`https://api.telegram.org/bot${env.BOT_TOKEN}/${method}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!r.ok) {
    // Teşhis için yalnız yöntem ve Telegram'ın açıklaması yazılır (anahtar ve ileti yazılmaz).
    let why = "";
    try { why = (await r.json()).description || ""; } catch { /* yok */ }
    console.log(`telegram ${method} başarısız: ${r.status} ${why}`);
  }
  return r.ok;
}

async function report(req, env) {
  if (!env.RATE) return new Response("Hız sınırı deposu (RATE) bağlı değil", { status: 503 });
  const len = parseInt(req.headers.get("content-length") || "0", 10);
  if (len > 16384) return new Response("Çok büyük", { status: 413 });
  const text = await req.text();
  if (text.length > 16384) return new Response("Çok büyük", { status: 413 });
  let r;
  try { r = JSON.parse(text); } catch { return new Response("Geçersiz", { status: 400 }); }

  const id = clean(r.id, 12);
  const message = clean(r.message, 2000);
  const kind = KINDS[r.kind];
  const errors = Array.isArray(r.errors) ? r.errors.slice(0, 5).map((e) => clean(e, 300)).filter(Boolean) : [];
  if (!ID_RE.test(id) || !kind || message.length < 5) return new Response("Geçersiz", { status: 400 });

  const ip = req.headers.get("cf-connecting-ip") || "?";
  if ((await overLimit(env, `ip:${ip}`)) || (await overLimit(env, `id:${id}`))) return new Response("Sınır", { status: 429 });

  let out = `ID: ${id} · v${clean(r.version, 40)} · ${clean(r.os, 60)}\nTür: ${kind}\n\n${message}`;
  if (errors.length) out += "\n\nHata kayıtları:\n• " + errors.join("\n• ");
  // parse_mode verilmez: ileti düz metin olarak gider, biçimlendirme ya da bağlantı hilesi yapılamaz.
  // Grup süper gruba dönüşünce Telegram yeni kimliği bildirir; KV'de saklanıp kullanılır.
  const chat = (await env.RATE.get(`tasindi:${env.REPORT_CHAT_ID}`)) || env.REPORT_CHAT_ID;
  let res = await tgFull(env, "sendMessage", { chat_id: chat, text: out.slice(0, 4000), disable_web_page_preview: true });
  const moved = res.parameters && res.parameters.migrate_to_chat_id;
  if (!res.ok && moved) {
    await env.RATE.put(`tasindi:${env.REPORT_CHAT_ID}`, String(moved));
    res = await tgFull(env, "sendMessage", { chat_id: moved, text: out.slice(0, 4000), disable_web_page_preview: true });
  }
  if (res.ok) { await count(env, `ip:${ip}`); await count(env, `id:${id}`); }
  return new Response(res.ok ? "Tamam" : "İletilemedi", { status: res.ok ? 200 : 502 });
}

async function greet(env, chatId, user, replyTo) {
  if (!user || user.is_bot || !env.RATE) return; // depo yoksa herkesi tekrar tekrar karşılamamak için hiç yazma
  const key = `selam:${chatId}:${user.id}`;
  if (env.RATE && (await env.RATE.get(key))) return; // herkes bir kez karşılanır
  if (env.RATE) await env.RATE.put(key, "1");
  const name = clean(user.first_name, 40) || "";
  const text = (name ? `${name}, ` : "") + (env.WELCOME_TEXT || DEFAULT_WELCOME);
  await tg(env, "sendMessage", { chat_id: chatId, text, reply_to_message_id: replyTo, allow_sending_without_reply: true, disable_web_page_preview: true });
}

async function update(req, env) {
  if (!env.WEBHOOK_SECRET || req.headers.get("x-telegram-bot-api-secret-token") !== env.WEBHOOK_SECRET) {
    console.log("telegram isteği reddedildi: gizli başlık tutmuyor");
    return new Response("Yetkisiz", { status: 401 });
  }
  const u = await req.json();
  const kind = u.message ? `message/${u.message.chat && u.message.chat.type}` : Object.keys(u).filter((k) => k !== "update_id").join(",");
  console.log(`güncelleme geldi: ${kind}`);
  // Kanalda "/kimlik" yazılınca kanalın kimliğini söyler (TELEGRAM_CHANNEL_ID için). Kanalda başka bir şeye yanıt verilmez.
  const cp = u.channel_post;
  if (cp && cp.chat && typeof cp.text === "string" && /^\/kimlik(@\w+)?$/.test(cp.text.trim())) {
    await tg(env, "sendMessage", { chat_id: cp.chat.id, text: `Bu kanalın kimliği: ${cp.chat.id}` });
    return new Response("ok");
  }
  const m = u.message;
  if (!m || !m.chat) return new Response("ok");
  const chatId = String(m.chat.id);
  // Kurulum yardımı: bir grupta "/kimlik" yazılınca o grubun kimliğini söyler (REPORT_CHAT_ID için).
  if (typeof m.text === "string" && /^\/kimlik(@\w+)?$/.test(m.text.trim())) {
    await tg(env, "sendMessage", { chat_id: chatId, text: `Bu sohbetin kimliği: ${chatId}`, reply_to_message_id: m.message_id });
    return new Response("ok");
  }
  if (chatId === String(env.REPORT_CHAT_ID)) return new Response("ok"); // gizli grupta konuşma yok

  if (m.chat.type === "private") {
    if (typeof m.text === "string" && m.text.startsWith("/start") && env.RATE) await env.RATE.delete(`selam:${chatId}:${m.from && m.from.id}`);
    await greet(env, chatId, m.from, undefined);
  } else if (Array.isArray(m.new_chat_members)) {
    for (const user of m.new_chat_members) await greet(env, chatId, user, m.message_id);
  } else if (m.from && !m.is_automatic_forward) {
    await greet(env, chatId, m.from, m.message_id); // grupta ilk kez yazan
  }
  return new Response("ok");
}

async function setup(url, env) {
  if (!env.WEBHOOK_SECRET || url.searchParams.get("anahtar") !== env.WEBHOOK_SECRET) return new Response("Yetkisiz", { status: 401 });
  if (!/^[A-Za-z0-9_-]{1,256}$/.test(env.WEBHOOK_SECRET)) {
    return new Response("WEBHOOK_SECRET yalnız İngilizce harf, rakam, _ ve - içerebilir. Değiştirip yeniden deneyin.", { status: 400 });
  }
  if (!env.RATE) return new Response("KV bağlaması (RATE) eksik: Settings > Bindings'ten ekleyin.", { status: 400 });
  if (!env.BOT_TOKEN) return new Response("BOT_TOKEN eklenmemiş: Settings > Variables and Secrets'ten Secret olarak ekleyip Deploy deyin.", { status: 400 });
  if (!/^\d+:[A-Za-z0-9_-]{30,}$/.test(env.BOT_TOKEN)) {
    return new Response("BOT_TOKEN biçimi yanlış: 123456789:ABC… şeklinde olmalı; başında ya da sonunda boşluk, tırnak ya da 'bot' kelimesi olmamalı.", { status: 400 });
  }
  const r = await fetch(`https://api.telegram.org/bot${env.BOT_TOKEN}/setWebhook`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ url: `${url.origin}/telegram`, secret_token: env.WEBHOOK_SECRET, allowed_updates: ["message", "channel_post"] }),
  });
  if (r.ok) {
    let who = "";
    try { const me = await (await fetch(`https://api.telegram.org/bot${env.BOT_TOKEN}/getMe`)).json(); who = me.result && me.result.username ? ` Bağlanan bot: @${me.result.username}` : ""; } catch { /* yok */ }
    return new Response(`Telegram bağlantısı kuruldu.${who}`);
  }
  // Telegram'ın açıklaması anahtarı içermez; sorunu bulmak için gösterilir.
  let why = "";
  try { why = (await r.json()).description || ""; } catch { /* yok */ }
  return new Response(`Telegram bağlantısı kurulamadı (${r.status}): ${why}`, { status: 502 });
}
