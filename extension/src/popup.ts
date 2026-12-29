import { formatBytes } from "./rules.ts";
import { loadSettings, saveSettings } from "./storage.ts";
import type { StatusResponse } from "./protocol.ts";

declare const __BUILD_ID__: string;
// Arka plan betiği eski kaldıysa (eklenti güncellendi ama tarayıcı yenilemedi) eklentiyi yenile.
chrome.runtime.sendMessage({ type: "get-build" }).then((r: { id?: string } | undefined) => {
  if (r?.id !== __BUILD_ID__) chrome.runtime.reload();
}).catch(() => chrome.runtime.reload());

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const STATES: Record<string, [string, string]> = {
  connected: ["Bağlı", "var(--ok)"],
  connecting: ["Bağlantı kuruluyor…", "var(--wait)"],
  not_found: ["Uygulama bulunamadı", "var(--bad)"],
  disconnected: ["Bağlantı kesildi", "var(--bad)"],
};
const STATUS_TR: Record<string, string> = { downloading: "İndiriliyor", completed: "Tamamlandı", paused: "Duraklatıldı", failed: "Hata", queued: "Kuyrukta" };

async function refresh() {
  const r: { state: string; lastError: string; status: StatusResponse | null } = await chrome.runtime.sendMessage({ type: "get-state" });
  let state = r.state;
  if (state !== "connected" && r.status) state = "connected";
  const [label, color] = STATES[state] ?? STATES.disconnected;
  $("state").textContent = label;
  $("dot").style.background = color;
  const help = $("help");
  if (state === "not_found") {
    help.style.display = "block";
    help.textContent = "Nexus masaüstü uygulaması bu bilgisayarda kurulu değil veya tarayıcı bağlantısı kaydedilmemiş. Uygulamayı kurun; indirmeler o zamana kadar Chrome ile yapılır.";
  } else if (state === "disconnected" && r.lastError) {
    help.style.display = "block";
    help.textContent = `Bağlantı kesildi: ${r.lastError}`;
  } else help.style.display = "none";
  if (r.status) {
    $("active").textContent = String(r.status.active);
    $("speed").textContent = r.status.totalSpeed > 0 ? `${formatBytes(r.status.totalSpeed)}/sn` : "—";
    const ul = $("recent");
    ul.innerHTML = "";
    for (const d of r.status.recent.slice(0, 5)) {
      const li = document.createElement("li");
      const a = document.createElement("span"); a.textContent = d.fileName;
      const b = document.createElement("span"); b.className = "muted"; b.textContent = STATUS_TR[d.status] ?? d.status;
      li.append(a, b); ul.append(li);
    }
    if (!r.status.recent.length) ul.innerHTML = `<li class="muted">Henüz indirme yok</li>`;
  }
}

$("add").addEventListener("click", async () => {
  const url = $<HTMLInputElement>("url").value;
  $("addMsg").textContent = "Gönderiliyor…";
  const r = await chrome.runtime.sendMessage({ type: "add-url", url });
  $("addMsg").textContent = r.ok ? "Masaüstü uygulamasına gönderildi." : r.error;
  $("addMsg").className = r.ok ? "muted" : "err";
});
$("open").addEventListener("click", async () => {
  const r = await chrome.runtime.sendMessage({ type: "open-app" });
  if (!r.ok) { $("addMsg").textContent = r.error; $("addMsg").className = "err"; }
});
$("opts").addEventListener("click", () => chrome.runtime.openOptionsPage());
const cap = $<HTMLInputElement>("capture");
loadSettings().then((s) => (cap.checked = s.captureEnabled));
cap.addEventListener("change", async () => { const s = await loadSettings(); s.captureEnabled = cap.checked; await saveSettings(s); });

chrome.runtime.sendMessage({ type: "reconnect" }).finally(refresh);
setInterval(refresh, 1500);
