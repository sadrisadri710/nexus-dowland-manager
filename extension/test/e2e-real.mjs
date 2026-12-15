// Gerçek native host + gerçek masaüstü uygulamasıyla uçtan uca test.
// Kullanım: node test/e2e-real.mjs <chrome> <nexus-host yolu>
import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import puppeteer from "puppeteer-core";

const [chromePath, hostPath] = process.argv.slice(2);
const work = fs.mkdtempSync(path.join(os.tmpdir(), "nexus-real-"));
const extId = fs.readFileSync(new URL("../extension-id.txt", import.meta.url), "utf8").trim();
const profile = path.join(work, "profile");
const manifest = { name: "com.nexusdm.host", description: "Nexus", path: path.resolve(hostPath), type: "stdio", allowed_origins: [`chrome-extension://${extId}/`] };
for (const dir of [path.join(profile, "NativeMessagingHosts"), path.join(os.homedir(), ".config/google-chrome-for-testing/NativeMessagingHosts")]) {
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, "com.nexusdm.host.json"), JSON.stringify(manifest));
}
const zip = Buffer.alloc(3 * 1024 * 1024, 3);
let slowStarted = false;
const server = http.createServer((req, res) => {
  if (req.url === "/") { res.setHeader("content-type", "text/html; charset=utf-8"); res.end(`<title>Test</title><a id="dl" href="/files/gercek-test.zip">indir</a>`); }
  else if (req.url === "/files/gercek-test.zip") {
    const cookie = req.headers.cookie ?? "";
    fs.appendFileSync(path.join(work, "server.log"), `${req.headers["user-agent"]?.slice(0, 40)} | cookie=${cookie}\n`);
    res.setHeader("content-type", "application/zip"); res.setHeader("content-length", zip.length);
    // Gerçek bir büyük dosya gibi yavaş akıt (≈1.3 MB/sn).
    let off = 0;
    const t = setInterval(() => {
      if (res.destroyed || off >= zip.length) { clearInterval(t); res.end(); return; }
      res.write(zip.subarray(off, off + 64 * 1024)); off += 64 * 1024;
    }, 50);
  } else { res.statusCode = 404; res.end(); }
});
await new Promise((r) => server.listen(8799, "127.0.0.1", r));
const browser = await puppeteer.launch({ executablePath: chromePath, headless: false, userDataDir: profile,
  args: [`--disable-extensions-except=${path.resolve("dist")}`, `--load-extension=${path.resolve("dist")}`, "--no-first-run", "--no-sandbox", "--window-position=700,0", "--window-size=700,500"] });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
try {
  await browser.waitForTarget((t) => t.type() === "service_worker" && t.url().includes(extId), { timeout: 15000 });
  const page = await browser.newPage();
  await page.setCookie({ name: "oturum", value: "abc123", url: "http://localhost:8799" });
  await page.goto("http://localhost:8799/", { waitUntil: "load" });
  await sleep(1500);
  await page.click("#dl");
  await sleep(3000);
  const popup = await browser.newPage();
  await popup.goto(`chrome-extension://${extId}/popup.html`);
  await sleep(2500);
  console.log("popup:", await popup.evaluate(() => ({ state: document.getElementById("state").textContent, active: document.getElementById("active").textContent })));
  await popup.screenshot({ path: path.join(work, "popup-real.png") });
  console.log("WORK", work);
  await sleep(45000); // bu sürede uygulamadaki onay penceresi test edilir
} finally {
  await browser.close();
  server.close();
}
