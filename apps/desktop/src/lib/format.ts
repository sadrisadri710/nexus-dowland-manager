const UNITS = ["B", "KB", "MB", "GB", "TB"];

export function bytes(n: number | null | undefined): string {
  if (n == null) return "Bilinmiyor";
  let v = n, i = 0;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  return `${v.toLocaleString("tr-TR", { maximumFractionDigits: i === 0 ? 0 : 1 })} ${UNITS[i]}`;
}

export const speed = (bps: number) => (bps > 0 ? `${bytes(bps)}/sn` : "—");

export function eta(remaining: number | null, bps: number): string {
  if (remaining == null || bps <= 0) return "—";
  const s = Math.round(remaining / bps);
  if (s < 60) return `${s} sn`;
  if (s < 3600) return `${Math.floor(s / 60)} dk ${s % 60} sn`;
  return `${Math.floor(s / 3600)} sa ${Math.floor((s % 3600) / 60)} dk`;
}

export function percent(done: number, total: number | null): number | null {
  if (!total) return null;
  return Math.min(100, (done / total) * 100);
}

export const dateTime = (iso: string) =>
  new Date(iso).toLocaleString("tr-TR", { dateStyle: "short", timeStyle: "short" });

export function fileType(name: string): string {
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(i + 1).toUpperCase() : "—";
}
