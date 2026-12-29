/** Silme penceresinde "Bu seçimi hatırla" ile kaydedilen tercih (yalnızca bu bilgisayarda). */
export type DeleteChoice = "ask" | "list" | "file";
const KEY = "nexus.deleteChoice";

export function getDeleteChoice(): DeleteChoice {
  const v = localStorage.getItem(KEY);
  return v === "list" || v === "file" ? v : "ask";
}

export function setDeleteChoice(v: DeleteChoice) {
  if (v === "ask") localStorage.removeItem(KEY);
  else localStorage.setItem(KEY, v);
}
