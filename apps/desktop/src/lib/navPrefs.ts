import { useSyncExternalStore } from "react";
import { pushUndo } from "./undo";

/** Kenar menüsü tercihleri: sıralama, gizleme, yeniden adlandırma ve kullanıcının eklediği sekmeler
 *  (bir kategorinin ya da kuyruğun indirmeleri). Yalnız bu bilgisayarda saklanır. */
export type CustomTab = { id: string; kind: "cat" | "queue"; ref: string; name: string };
export type NavPrefs = { order: string[]; hidden: string[]; names: Record<string, string>; custom: CustomTab[] };

const KEY = "nexus.nav";
const EMPTY: NavPrefs = { order: [], hidden: [], names: {}, custom: [] };
let prefs: NavPrefs = load();
const subs = new Set<() => void>();

function load(): NavPrefs {
  try { return { ...EMPTY, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") }; } catch { return EMPTY; }
}

export function setNavPrefs(next: NavPrefs, undoKey = "menu") {
  const before = prefs;
  pushUndo(undoKey, () => setNavPrefs(before));
  prefs = next;
  localStorage.setItem(KEY, JSON.stringify(prefs));
  subs.forEach((f) => f());
}

export const getNavPrefsNow = () => prefs;

export function useNavPrefs(): NavPrefs {
  return useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, () => prefs, () => prefs);
}

/** Varsayılan sekmeler + eklenenler, kullanıcının sırasıyla. */
export function orderedIds(builtin: string[], p: NavPrefs): string[] {
  const all = [...builtin, ...p.custom.map((c) => c.id)];
  const known = p.order.filter((id) => all.includes(id));
  return [...known, ...all.filter((id) => !known.includes(id))];
}
