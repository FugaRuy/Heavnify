// Finding a setting by what someone types (no DOM here, so it can be tested).
export type Entry = { title: string; where: string; text: string };

/** The entries that have every word typed, the ones named after it first. */
export function search<T extends Entry>(entries: T[], typed: string, max = 12): T[] {
  const words = typed.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const rank = (e: T) => {
    const at = e.title.toLowerCase().indexOf(words[0]);
    return at === 0 ? 0 : at > 0 ? 1 : 2;
  };
  return entries
    .filter((e) => words.every((w) => `${e.title} ${e.where} ${e.text}`.toLowerCase().includes(w)))
    .sort((a, b) => rank(a) - rank(b))
    .slice(0, max);
}
