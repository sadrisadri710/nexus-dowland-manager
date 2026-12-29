import { test } from "node:test";
import assert from "node:assert/strict";
import { canonicalVideoPage, DEFAULT_SETTINGS, extensionOf, hostMatches, isStreamFragmentHost, isVideoSite, isYouTubeVideoPage, mediaKindFrom, parseM3u8, parseMpd, qualitiesFromPlayer, shouldCapture, urlFromSelection, validUrl } from "../src/rules.ts";

test("URL doğrulama", () => {
  assert.ok(validUrl("https://ornek.com/a.zip"));
  assert.ok(validUrl("ftp://ftp.ornek.com/pub/a.iso"));
  assert.equal(validUrl("file:///C:/Windows/win.ini"), null);
  assert.equal(validUrl("javascript:alert(1)"), null);
  assert.equal(validUrl("blob:https://x.com/123"), null);
  assert.equal(validUrl("data:text/plain,abc"), null);
  assert.equal(validUrl("https://intranet/a.zip"), null);
  assert.ok(validUrl("http://localhost:8080/a.zip"));
});

test("seçili metinden URL", () => {
  assert.equal(urlFromSelection("  (https://ornek.com/dosya.zip).  ")?.href, "https://ornek.com/dosya.zip");
  assert.equal(urlFromSelection("www.ornek.com/a.pdf")?.href, "https://www.ornek.com/a.pdf");
  assert.equal(urlFromSelection("merhaba dünya"), null);
});

test("uzantı", () => {
  assert.equal(extensionOf("https://x.com/a/B.ZIP?x=1"), "zip");
  assert.equal(extensionOf("C:\\Users\\a\\Downloads\\kurulum.exe"), "exe");
  assert.equal(extensionOf("https://x.com/download"), null);
});

test("site eşleştirme", () => {
  assert.ok(hostMatches("cdn.ornek.com", "ornek.com"));
  assert.ok(hostMatches("ornek.com", "ornek.com"));
  assert.ok(!hostMatches("kotuornek.com", "ornek.com"));
  assert.ok(hostMatches("a.ornek.com", "*.ornek.com"));
  assert.ok(!hostMatches("ornek.com", "*.ornek.com"));
});

test("yakalama kararı", () => {
  const s = { ...DEFAULT_SETTINGS };
  assert.ok(shouldCapture(s, { url: "https://x.com/a.zip" }).capture);
  assert.ok(!shouldCapture(s, { url: "https://x.com/a.txt" }).capture);
  assert.ok(!shouldCapture({ ...s, captureEnabled: false }, { url: "https://x.com/a.zip" }).capture);
  assert.ok(!shouldCapture({ ...s, excludedSites: ["x.com"] }, { url: "https://cdn.x.com/a.zip" }).capture);
  assert.ok(!shouldCapture(s, { url: "https://y.com/a.zip", pageUrl: "https://x.com" }).capture === false);
  assert.ok(!shouldCapture({ ...s, excludedSites: ["x.com"] }, { url: "https://y.com/a.zip", pageUrl: "https://x.com/" }).capture);
  assert.ok(shouldCapture({ ...s, forcedSites: ["files.com"] }, { url: "https://files.com/get?id=5" }).capture);
  assert.ok(!shouldCapture({ ...s, minSizeKb: 100 }, { url: "https://x.com/a.zip", fileSize: 1000 }).capture);
  assert.ok(shouldCapture(s, { url: "https://x.com/get?id=1", filename: "C:\\D\\rapor.pdf" }).capture);
  assert.ok(!shouldCapture(s, { url: "blob:https://x.com/1" }).capture);
});

test("medya türü", () => {
  assert.equal(mediaKindFrom("video/mp4", "https://x.com/v"), "file");
  assert.equal(mediaKindFrom("application/vnd.apple.mpegurl", "https://x.com/p"), "hls");
  assert.equal(mediaKindFrom(undefined, "https://x.com/m.mpd"), "dash");
  assert.equal(mediaKindFrom("video/mp2t", "https://x.com/seg1.ts"), null);
  assert.equal(mediaKindFrom("text/html", "https://x.com/"), null);
});

test("HLS ana liste ve DRM", () => {
  const master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360\nlow/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=3000000,RESOLUTION=1920x1080\nhd/index.m3u8\n";
  const h = parseM3u8(master, "https://cdn.x.com/v/master.m3u8");
  assert.ok(h.master);
  assert.equal(h.variants[0].resolution, "1920x1080");
  assert.equal(h.variants[0].url, "https://cdn.x.com/v/hd/index.m3u8");
  assert.ok(!h.drm);
  assert.ok(parseM3u8('#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI="skd://x",KEYFORMAT="com.apple.streamingkeydelivery"\n', "https://x.com/").drm);
  const aes = parseM3u8('#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="key.bin"\n', "https://x.com/");
  assert.ok(aes.encrypted && !aes.drm);
});

test("DASH DRM", () => {
  assert.ok(parseMpd('<MPD><AdaptationSet><ContentProtection schemeIdUri="urn:uuid:edef8ba9"/></AdaptationSet></MPD>').drm);
  const d = parseMpd('<MPD><Representation id="1" bandwidth="500000" height="720" mimeType="video/mp4"/></MPD>');
  assert.ok(!d.drm);
  assert.equal(d.representations[0].height, 720);
});

test("video siteleri ve YouTube video sayfaları", () => {
  assert.equal(isYouTubeVideoPage("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), true);
  assert.equal(isYouTubeVideoPage("https://m.youtube.com/shorts/abc"), true);
  assert.equal(isYouTubeVideoPage("https://youtu.be/abc"), true);
  assert.equal(isYouTubeVideoPage("https://www.youtube.com/"), false);
  assert.equal(isYouTubeVideoPage("https://www.youtube.com/results?search_query=x"), false);
  assert.equal(isYouTubeVideoPage("https://notyoutube.com/watch?v=x"), false);
  assert.equal(isVideoSite("https://vimeo.com/123"), true);
  assert.equal(isVideoSite("https://www.tiktok.com/@a/video/1"), true);
  assert.equal(isVideoSite("https://example.com/v.mp4"), false);
  assert.equal(isStreamFragmentHost("https://rr1---sn-x.googlevideo.com/videoplayback?itag=137"), true);
  assert.equal(isStreamFragmentHost("https://cdn.example.com/a.mp4"), false);
});

test("youtu.be adresi youtube.com izleme sayfasına çevrilir", () => {
  assert.equal(canonicalVideoPage("https://youtu.be/abc123?t=42"), "https://www.youtube.com/watch?v=abc123&t=42");
  assert.equal(canonicalVideoPage("https://www.youtube.com/watch?v=x"), "https://www.youtube.com/watch?v=x");
});

test("YouTube oynatıcı biçimlerinden kalite listesi", () => {
  const q = qualitiesFromPlayer([
    { height: 1080, mimeType: 'video/mp4; codecs="avc1.640028"', contentLength: "1000" },
    { height: 1080, mimeType: 'video/webm; codecs="vp9"', contentLength: "800" },
    { height: 720, mimeType: 'video/webm; codecs="vp9"', contentLength: "500" },
    { height: 360, mimeType: 'video/mp4; codecs="avc1.42001E, mp4a.40.2"', contentLength: "700" },
    { height: 360, mimeType: 'video/mp4; codecs="avc1.4d401e"', contentLength: "300" },
    { height: 240, mimeType: 'video/mp4; codecs="avc1.42001E, mp4a.40.2"', contentLength: "200" },
    { mimeType: 'audio/mp4; codecs="mp4a.40.2"', contentLength: "100", bitrate: 128000 },
    { mimeType: 'audio/webm; codecs="opus"', contentLength: "90", bitrate: 160000 },
  ]);
  assert.deepEqual(q.map((x) => x.id), ["1080", "720", "360", "240", "audio"]);
  assert.equal(q[2].size, 400); // birleşik 18 yerine uyarlamalı 360p + ses
  assert.equal(q[3].size, 200); // yalnız birleşik varsa ses ikinci kez eklenmez
  assert.equal(q[0].label, "1080p (Full HD)");
  assert.equal(q[0].size, 1100); // H.264 tercih edilir + m4a ses
  assert.equal(q[4].size, 100);
});

test("Uzantısız bağlantı: türden uzantı ya da ad beklenir", () => {
  const s = { ...DEFAULT_SETTINGS };
  assert.equal(shouldCapture(s, { url: "https://ornek.com/indir?id=5", mime: "application/zip" }).capture, true);
  const d = shouldCapture(s, { url: "https://ornek.com/indir?id=5", mime: "application/octet-stream" });
  assert.equal(d.capture, false);
  assert.equal(!d.capture && d.waitForName, true);
  assert.equal(shouldCapture(s, { url: "https://ornek.com/indir?id=5", filename: "/tmp/rapor.zip" }).capture, true);
});

test("uygulama yakalama ayarları esas alınır", async () => {
  const { mergeAppCapture } = await import("../src/rules.ts");
  const ext = { ...DEFAULT_SETTINGS, minSizeKb: 0, excludedSites: ["eski.com"] };
  const s = mergeAppCapture(ext, { enabled: true, extensions: ["zip", ".PDF"], excludedExtensions: ["exe"], minSizeKb: 100, ask: true, excludedSites: ["yeni.com"], forcedSites: [] });
  assert.deepEqual(s.captureExtensions, ["zip", "pdf"]);
  assert.equal(s.minSizeKb, 100);
  assert.equal(s.autoDownload, false);
  assert.deepEqual(s.excludedSites.sort(), ["eski.com", "yeni.com"]);
  assert.equal(shouldCapture(s, { url: "https://a.com/x.zip", fileSize: 50 * 1024 }).capture, false, "100 KB altı yakalanmaz");
  assert.equal(shouldCapture(s, { url: "https://a.com/x.zip", fileSize: 500 * 1024 }).capture, true);
  assert.equal(shouldCapture({ ...s, captureExtensions: ["exe"] }, { url: "https://a.com/x.exe" }).capture, false, "hariç uzantı");
  assert.equal(shouldCapture(mergeAppCapture(ext, { enabled: false, extensions: ["zip"], excludedExtensions: [], minSizeKb: 0, ask: false, excludedSites: [], forcedSites: [] }), { url: "https://a.com/x.zip" }).capture, false, "uygulamada kapalı");
  assert.equal(mergeAppCapture(ext, null), ext);
});
