// Uygulamayı "web sayfası" gibi değil, masaüstü programı gibi davrandırır:
// arayüz yazıları seçilip kopyalanamaz, tarayıcının sağ tık menüsü ve
// geliştirici/yenileme/yazdırma/bul kısayolları çalışmaz. Yazı alanları normal çalışır.
const editable = (t: EventTarget | null) =>
  t instanceof HTMLElement && !!t.closest("input, textarea, select, [contenteditable='true'], .selectable");

const BLOCKED = new Set(["f5", "f7", "f12", "f3"]);
const BLOCKED_CTRL = new Set(["r", "p", "f", "g", "u", "j", "s", "o", "h", "+", "-", "=", "0"]);

export function installLockdown() {
  document.addEventListener("contextmenu", (e) => { if (!editable(e.target)) e.preventDefault(); });
  document.addEventListener("selectstart", (e) => { if (!editable(e.target)) e.preventDefault(); });
  document.addEventListener("dragstart", (e) => { if (!editable(e.target)) e.preventDefault(); });
  window.addEventListener("keydown", (e) => {
    const k = e.key.toLowerCase();
    if (BLOCKED.has(k)) { e.preventDefault(); return; }
    if ((e.ctrlKey || e.metaKey) && e.shiftKey && (k === "i" || k === "j" || k === "c")) { e.preventDefault(); return; }
    if ((e.ctrlKey || e.metaKey) && BLOCKED_CTRL.has(k)) e.preventDefault();
    // Ctrl+A yalnız yazı alanında çalışsın (bütün arayüzü seçmesin)
    if ((e.ctrlKey || e.metaKey) && k === "a" && !editable(e.target)) e.preventDefault();
  }, { capture: true });
}
