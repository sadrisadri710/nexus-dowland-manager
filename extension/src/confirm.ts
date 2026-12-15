import { formatBytes } from "./rules.ts";

const q = new URLSearchParams(location.search);
const id = Number(q.get("id"));
const url = q.get("url") ?? "";
const name = q.get("name")?.split(/[\\/]/).pop() || decodeURIComponent(url.split("?")[0].split("/").pop() || "dosya");
document.getElementById("name")!.textContent = name;
document.getElementById("url")!.textContent = url;
const size = Number(q.get("size"));
document.getElementById("size")!.textContent = size > 0 ? formatBytes(size) : "Boyut bilinmiyor";
const choose = async (choice: "nexus" | "chrome") => { await chrome.runtime.sendMessage({ type: "confirm-choice", id, choice }); window.close(); };
document.getElementById("nexus")!.addEventListener("click", () => choose("nexus"));
document.getElementById("chrome")!.addEventListener("click", () => choose("chrome"));
