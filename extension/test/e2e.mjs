// Gerçek Chrome ile uçtan uca test: uzantıyı yükler, sahte bir native host kaydeder,
// yerel bir web sunucusundaki dosya bağlantısına tıklar ve videoyu algılar.
// Kullanım: node test/e2e.mjs <chrome-yolu> [host-komutu]
import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import puppeteer from "puppeteer-core";

const chromePath = process.argv[2];
const hostCmd = process.argv[3]; // verilmezse sahte Python host kullanılır
const work = fs.mkdtempSync(path.join(os.tmpdir(), "nexus-e2e-"));
const log = path.join(work, "host.log");
const extId = fs.readFileSync(new URL("../extension-id.txt", import.meta.url), "utf8").trim();

let hostPath = hostCmd;
if (!hostPath) {
  hostPath = path.join(work, "host.py");
  fs.writeFileSync(hostPath, `#!/usr/bin/env python3
import sys, json, struct
log = open(${JSON.stringify(log)}, "a")
while True:
    h = sys.stdin.buffer.read(4)
    if len(h) < 4: break
    msg = json.loads(sys.stdin.buffer.read(struct.unpack("=I", h)[0]))
    log.write(json.dumps(msg) + "\\n"); log.flush()
    t = msg.get("type")
    if t == "hello": r = {"type": "hello", "version": "test"}
    elif t == "status": r = {"type": "status", "active": 2, "queued": 0, "totalSpeed": 1048576, "recent": [{"id": "1", "fileName": "ornek.zip", "status": "downloading", "totalSize": 10, "downloaded": 5}]}
    elif t == "add": r = {"type": "added", "downloadId": "x", "fileName": msg.get("fileName") or "dosya"}
    elif t == "site_info":
        n = globals().get("site_n", 0); globals()["site_n"] = n + 1
        r = {"type": "site_info", "pending": True} if n < 2 else {"type": "site_info", "pending": False, "title": "Deneme", "fileStem": "Deneme", "qualities": [{"id": "1080", "label": "1080p", "size": 1000, "ext": "mp4"}, {"id": "720", "label": "720p", "size": 500, "ext": "mp4"}]}
    else: r = {"type": "ok"}
    r["id"] = msg["id"]
    b = json.dumps(r).encode()
    sys.stdout.buffer.write(struct.pack("=I", len(b)) + b); sys.stdout.buffer.flush()
`);
  fs.chmodSync(hostPath, 0o755);
}

const profile = path.join(work, "profile");
const manifest = { name: "com.nexusdm.host", description: "Nexus test", path: hostPath, type: "stdio", allowed_origins: [`chrome-extension://${extId}/`] };
for (const dir of [path.join(profile, "NativeMessagingHosts"), path.join(os.homedir(), ".config/google-chrome-for-testing/NativeMessagingHosts"), path.join(os.homedir(), ".config/google-chrome/NativeMessagingHosts")]) {
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, "com.nexusdm.host.json"), JSON.stringify(manifest));
}

const zip = Buffer.alloc(200 * 1024, 7);
const server = http.createServer((req, res) => {
  if (req.url === "/") {
    res.setHeader("content-type", "text/html; charset=utf-8");
    res.end(`<html><head><title>Deneme Videosu</title></head><body><a id="dl" href="/files/rapor.zip">indir</a> <a id="dl2" href="/files/ozel.zip">ozel</a> <a id="dl3" href="/indir?id=5">uzantisiz</a><video id="v" src="/media/klip.mp4" muted style="display:block;width:480px;height:270px;margin:40px 20px;background:#333"></video></body></html>`);
  } else if (req.url === "/files/rapor.zip" || req.url === "/files/ozel.zip") {
    res.setHeader("content-type", "application/zip");
    res.setHeader("content-length", zip.length);
    res.end(zip);
  } else if (req.url === "/indir?id=5") {
    // Adı yalnız Content-Disposition'da, türü genel olan bağlantı.
    res.setHeader("content-type", "application/octet-stream");
    res.setHeader("content-disposition", 'attachment; filename="yillik-rapor.zip"');
    res.setHeader("content-length", zip.length);
    res.end(zip);
  } else if (req.url?.startsWith("/media/klip.mp4")) {
    res.setHeader("content-type", "video/mp4");
    res.setHeader("content-length", 4096);
    res.end(Buffer.alloc(4096));
  } else { res.statusCode = 404; res.end(); }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://localhost:${server.address().port}`;

const browser = await puppeteer.launch({
  executablePath: chromePath, headless: false, userDataDir: profile,
  args: [`--disable-extensions-except=${path.resolve("dist")}`, `--load-extension=${path.resolve("dist")}`, "--no-first-run", "--no-sandbox"],
});
const results = [];
const check = (name, ok, extra = "") => { results.push([name, ok]); console.log(`${ok ? "✓" : "✗"} ${name} ${extra}`); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

try {
  const sw = await browser.waitForTarget((t) => t.type() === "service_worker" && t.url().includes(extId), { timeout: 15000 });
  check("Uzantı yüklendi (sabit kimlik)", !!sw, extId);
  await sleep(1500);
  const hello = fs.existsSync(log) && fs.readFileSync(log, "utf8").includes('"hello"');
  check("Native Messaging bağlantısı (hello)", hello);

  const page = await browser.newPage();
  await page.goto(base, { waitUntil: "load" });
  await sleep(2500);
  const hasButton = await page.evaluate(() => !!document.getElementById("nexus-dm-root"));
  check("Video algılandı ve indirme düğmesi gösterildi", hasButton);

  await page.click("#dl");
  await sleep(3000);
  const lines = fs.readFileSync(log, "utf8").trim().split("\n").map((l) => JSON.parse(l));
  const add = lines.find((m) => m.type === "add" && m.source === "browser");
  check("Bağlantıya tıklanınca indirme masaüstüne aktarıldı", !!add && add.url.endsWith("/files/rapor.zip"), add ? `referrer=${add.referrer}` : "");
  const dlDir = path.join(os.homedir(), "Downloads");
  const leaked = fs.existsSync(path.join(dlDir, "rapor.zip"));
  check("Chrome dosyayı ayrıca indirmedi", !leaked);
  await page.click("#dl3");
  await sleep(3000);
  const cd = fs.readFileSync(log, "utf8").trim().split("\n").map((l) => JSON.parse(l)).find((m) => m.type === "add" && m.url?.endsWith("/indir?id=5"));
  check("Uzantısız bağlantı (ad Content-Disposition'da) yakalandı", !!cd && cd.fileName === "yillik-rapor.zip", JSON.stringify(cd ?? null));

  // Alt + tıklama: yakalanmamalı, Chrome kendisi indirmeli.
  await page.keyboard.down("Alt");
  await page.click("#dl2");
  await page.keyboard.up("Alt");
  await sleep(3000);
  const sentAlt = fs.readFileSync(log, "utf8").includes("/files/ozel.zip");
  const altFile = path.join(dlDir, "ozel.zip");
  check("Alt+tıklama yakalanmadı, Chrome indirdi", !sentAlt && fs.existsSync(altFile), `gönderildi=${sentAlt}`);
  fs.rmSync(altFile, { force: true });

  // Popup: durum ve aktif indirme sayısı
  const popup = await browser.newPage();
  await popup.goto(`chrome-extension://${extId}/popup.html`);
  await sleep(2000);
  const st = await popup.evaluate(() => ({ state: document.getElementById("state").textContent, active: document.getElementById("active").textContent }));
  check("Popup bağlantı durumunu gösteriyor", st.state === "Bağlı" && st.active === "2", JSON.stringify(st));
  await popup.screenshot({ path: path.join(work, "popup.png") });
  // Popup'tan URL ekleme
  await popup.type("#url", "https://ornek.com/dosya.iso");
  await popup.click("#add");
  await sleep(1000);
  const added = fs.readFileSync(log, "utf8").includes('"source": "popup"');
  check("Popup'tan URL eklendi", added);
  // Video sitesi sayfası: sayfa adresi "site" türüyle uygulamaya gitmeli (uygulama yt-dlp ile çözer).
  const yt = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
  const sr = await popup.evaluate((u) => chrome.runtime.sendMessage({ type: "download-page", url: u, title: "Deneme" }), yt);
  await sleep(800);
  const siteSent = fs.readFileSync(log, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)).find((m) => m.type === "add" && m.url === yt);
  check("Video sitesi sayfası uygulamaya gönderildi", sr?.ok === true && siteSent?.mediaKind === "site" && siteSent?.interactive === true, JSON.stringify(siteSent ?? sr));
  // Sayfadaki kalite menüsü (IDM gibi): hazırlanıyorsa bekler, seçilen kalite pencere açmadan iner.
  const q = await popup.evaluate((u) => chrome.runtime.sendMessage({ type: "site-qualities", url: u }), yt);
  check("Kaliteler alındı (hazırlanırken beklendi)", q?.ok === true && q.qualities?.length === 2, JSON.stringify(q));
  const qr = await popup.evaluate((u) => chrome.runtime.sendMessage({ type: "download-page", url: u, title: "Deneme", quality: "720" }), yt);
  await sleep(800);
  const direct = fs.readFileSync(log, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)).find((m) => m.type === "add" && m.mediaKind === "site:720");
  check("Seçilen kalite doğrudan indirildi", qr?.ok === true && direct?.interactive === false, JSON.stringify(direct ?? qr));
  // "Diğer seçenekler": oynatıcıdan bilinen kaliteler pencereye taşınır (pencere beklemeden dolu açılır).
  await popup.evaluate((u) => chrome.runtime.sendMessage({ type: "download-page", url: u, title: "Deneme", qualities: [{ id: "720", label: "720p (HD)", size: 1000, ext: "mp4" }] }), yt);
  await sleep(800);
  const withQ = fs.readFileSync(log, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)).reverse().find((m) => m.type === "add" && m.mediaKind === "site");
  check("Bilinen kaliteler pencereye taşındı", withQ?.interactive === true && withQ?.qualities?.[0]?.id === "720", JSON.stringify(withQ));
  await page.bringToFront();
  await page.evaluate(() => document.getElementById("nexus-dm-root") && null);
  await page.screenshot({ path: path.join(work, "page.png") });
  // Yüzen düğme: tıklayınca pencere düğmenin yanında açılır; düğme sürüklenebilir (ekran görüntüleriyle bakılır).
  await page.mouse.click(560, 88);
  await sleep(800);
  await page.screenshot({ path: path.join(work, "panel.png") });
  await page.mouse.move(560, 88); await page.mouse.down(); await page.mouse.move(400, 300, { steps: 8 }); await page.mouse.move(300, 450, { steps: 8 }); await page.mouse.up();
  await sleep(500);
  await page.screenshot({ path: path.join(work, "drag.png") });
} catch (e) {
  check("Beklenmeyen hata", false, String(e));
} finally {
  await browser.close();
  server.close();
}
console.log(`Ekran görüntüleri ve günlük: ${work}`);
process.exit(results.every(([, ok]) => ok) ? 0 : 1);
