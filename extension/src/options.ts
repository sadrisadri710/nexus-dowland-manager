import { DEFAULT_SETTINGS, type ExtSettings } from "./rules.ts";
import { loadSettings, saveSettings } from "./storage.ts";

const TOGGLES: [keyof ExtSettings, string][] = [
  ["captureEnabled", "İndirme yakalamayı etkinleştir"],
  ["redirectChromeDownloads", "Chrome indirmelerini masaüstü uygulamasına yönlendir"],
  ["askBeforeDownload", "İndirmeden önce onay iste"],
  ["autoDownload", "Otomatik indir (masaüstünde onay penceresi gösterme)"],
  ["videoDetection", "Video algılamayı etkinleştir"],
  ["showVideoButton", "Sayfada video indirme düğmesini göster"],
  ["notifications", "Bildirimleri etkinleştir"],
];
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const lines = (s: string) => s.split(/[\n,]/).map((x) => x.trim().toLowerCase()).filter(Boolean);

let current: ExtSettings = DEFAULT_SETTINGS;

async function init() {
  current = await loadSettings();
  const box = $("toggles");
  box.innerHTML = "<h2>Genel</h2>";
  for (const [k, label] of TOGGLES) {
    const row = document.createElement("label");
    row.className = "switch";
    row.innerHTML = `<span></span><input type="checkbox">`;
    row.querySelector("span")!.textContent = label;
    const cb = row.querySelector("input")!;
    cb.checked = current[k] as boolean;
    cb.addEventListener("change", () => ((current[k] as boolean) = cb.checked));
    box.append(row);
  }
  $<HTMLTextAreaElement>("exts").value = current.captureExtensions.join(", ");
  $<HTMLInputElement>("minSize").value = String(current.minSizeKb);
  $<HTMLTextAreaElement>("excluded").value = current.excludedSites.join("\n");
  $<HTMLTextAreaElement>("forced").value = current.forcedSites.join("\n");
}

$("save").addEventListener("click", async () => {
  current.captureExtensions = lines($<HTMLTextAreaElement>("exts").value).map((e) => e.replace(/^\./, ""));
  current.minSizeKb = Math.max(0, Number($<HTMLInputElement>("minSize").value) || 0);
  current.excludedSites = lines($<HTMLTextAreaElement>("excluded").value);
  current.forcedSites = lines($<HTMLTextAreaElement>("forced").value);
  await saveSettings(current);
  $("msg").textContent = "Kaydedildi.";
  setTimeout(() => ($("msg").textContent = ""), 1500);
});
init();
