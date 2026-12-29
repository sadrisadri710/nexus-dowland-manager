import { useSyncExternalStore } from "react";

/** Ayarlar için "Geri al" yığını: her adım son değişikliği geri alır. Aynı alanda art arda
 *  yapılan değişiklikler (ör. kaydırıcıyı sürüklemek) tek adım sayılır. */
type Step = { key: string; at: number; undo: () => void };
const stack: Step[] = [];
const subs = new Set<() => void>();
const notify = () => subs.forEach((f) => f());
let replaying = false;

export function pushUndo(key: string, undo: () => void) {
  if (replaying) return;
  const top = stack[stack.length - 1];
  const now = Date.now();
  if (top && top.key === key && now - top.at < 1500) { top.at = now; return; } // ilk durumu koru
  stack.push({ key, at: now, undo });
  if (stack.length > 30) stack.shift();
  notify();
}

export function undoLast() {
  const s = stack.pop();
  if (!s) return;
  replaying = true;
  try { s.undo(); } finally { replaying = false; }
  notify();
}

export function useUndoCount() {
  return useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, () => stack.length, () => 0);
}
