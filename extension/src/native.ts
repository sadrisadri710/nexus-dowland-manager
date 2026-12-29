// Native Messaging bağlantısı. Service worker uykuya geçip uyandığında yeniden bağlanır;
// açık bir native port, Chrome 116+ sürümlerinde service worker'ı canlı tutar.

import type { HostRequest, HostResponse } from "./protocol.ts";
import { PROTOCOL_VERSION } from "./protocol.ts";

declare const __HOST_NAME__: string;

export type ConnState = "connected" | "connecting" | "not_found" | "disconnected";

type Pending = { resolve: (r: HostResponse) => void; reject: (e: Error) => void; timer: ReturnType<typeof setTimeout> };

const MAX_MESSAGE = 4 * 1024 * 1024; // Chrome → host sınırı (bizim güvenlik sınırımız)

export class NativeClient {
  private port: chrome.runtime.Port | null = null;
  private nextId = 1;
  private pending = new Map<number, Pending>();
  private listeners = new Set<(s: ConnState, detail?: string) => void>();
  state: ConnState = "disconnected";
  lastError = "";
  appVersion = "";

  onState(cb: (s: ConnState, detail?: string) => void) { this.listeners.add(cb); return () => this.listeners.delete(cb); }

  private set(s: ConnState, detail?: string) {
    this.state = s;
    if (detail !== undefined) this.lastError = detail;
    this.listeners.forEach((l) => l(s, detail));
  }

  private connect(): chrome.runtime.Port {
    if (this.port) return this.port;
    this.set("connecting");
    const port = chrome.runtime.connectNative(__HOST_NAME__);
    this.port = port;
    port.onMessage.addListener((msg: HostResponse) => {
      if (this.state !== "connected") this.set("connected", "");
      const p = this.pending.get(msg.id);
      if (p) { clearTimeout(p.timer); this.pending.delete(msg.id); p.resolve(msg); }
    });
    port.onDisconnect.addListener(() => {
      const err = chrome.runtime.lastError?.message ?? "";
      this.port = null;
      // Host kurulu değilse Chrome "Specified native messaging host not found." döner.
      const notFound = /not found|bulunamadı|forbidden/i.test(err);
      this.set(notFound ? "not_found" : "disconnected", err);
      for (const [, p] of this.pending) { clearTimeout(p.timer); p.reject(new Error(notFound ? "Nexus masaüstü uygulaması bulunamadı." : "Bağlantı kesildi.")); }
      this.pending.clear();
    });
    return port;
  }

  /** Yanıt beklenen istek var mı (eklenti bu sırada kendini yenilemesin). */
  get busy(): boolean { return this.pending.size > 0; }

  async request(msg: HostRequest, timeoutMs = 8000): Promise<HostResponse> {
    const id = this.nextId++;
    const payload = { ...msg, id };
    if (JSON.stringify(payload).length > MAX_MESSAGE) throw new Error("Mesaj çok büyük.");
    return new Promise((resolve, reject) => {
      let port: chrome.runtime.Port;
      try { port = this.connect(); } catch (e) { reject(e as Error); return; }
      const timer = setTimeout(() => { this.pending.delete(id); reject(new Error("Masaüstü uygulaması yanıt vermedi.")); }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      try { port.postMessage(payload); } catch (e) { clearTimeout(timer); this.pending.delete(id); reject(e as Error); }
    });
  }

  /** Bağlantıyı doğrular; uygulama sürümünü öğrenir. */
  async hello(): Promise<boolean> {
    try {
      const r = await this.request({ type: "hello", protocol: PROTOCOL_VERSION, browser: detectBrowser(), extensionId: chrome.runtime.id, extensionVersion: chrome.runtime.getManifest().version }, 5000);
      if (r.type === "hello" || r.type === "pong") { this.appVersion = r.version; this.set("connected", ""); return true; }
      return false;
    } catch { return false; }
  }
}

/** Uygulamadaki "bağlı tarayıcılar" listesi için tarayıcıyı tanır. */
function detectBrowser(): string {
  const ua = navigator.userAgent;
  if ((navigator as unknown as { brave?: unknown }).brave) return "brave";
  if (/\bEdg\//.test(ua)) return "edge";
  if (/\bOPR\//.test(ua)) return "opera";
  return "chrome";
}
