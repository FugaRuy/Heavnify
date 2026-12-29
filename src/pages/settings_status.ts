// Status templates: what the two text lines of the Discord status say.
// Free of the DOM, so it is testable on its own
// (tests-ts/settings_status.test.mjs). The rules mirror presence.rs
// (render_template); this copy only draws the preview in Settings.

import { applyFont } from "./status_font.ts";

export const DEFAULT_DETAILS = "{title} — {artist}";
export const DEFAULT_STATE = "{lyric}";

export type StatusVars = { title: string; artist: string; album: string; lyric: string };
export type StatusPreset = { id: string; name: string; details: string; state: string };

/** Ready-made layouts. The first is what Statusify has always shown. */
export const STATUS_PRESETS: StatusPreset[] = [
  { id: "default", name: "Standard", details: DEFAULT_DETAILS, state: DEFAULT_STATE },
  { id: "note", name: "With a note", details: DEFAULT_DETAILS, state: "♪ {lyric}" },
  { id: "quote", name: "Quoted", details: DEFAULT_DETAILS, state: "“{lyric}”" },
  { id: "artist", name: "Artist first", details: "{artist} — {title}", state: DEFAULT_STATE },
  { id: "lyric-top", name: "Lyric on top", details: "{lyric}", state: "{title} — {artist}" },
];

/** {title}, {artist}, {album} and {lyric} are filled in; anything else stays as typed. */
export function renderTemplate(template: string, v: StatusVars): string {
  return template.replace(/\{(title|artist|album|lyric)\}/g, (_, k: keyof StatusVars) => v[k] ?? "");
}

const MAX = 128;
const cut = (s: string, n: number) => [...s].slice(0, n).join("");

/** The two lines as Discord will show them (fallbacks included). */
export function previewStatus(details: string, state: string, v: StatusVars): { details: string; state: string } {
  const label = cut(`${v.title} — ${v.artist}`, MAX);
  const d = cut(renderTemplate(details.trim() || DEFAULT_DETAILS, v).trim(), MAX);
  const st = state.trim() || DEFAULT_STATE;
  const fixed = [...renderTemplate(st, { ...v, lyric: "" })].length;
  const room = st.includes("{lyric}") ? Math.max(32, MAX - fixed) : MAX;
  const s = cut(renderTemplate(st, { ...v, lyric: cut(v.lyric, room) }).trim(), MAX);
  return {
    details: [...d].length >= 2 ? d : label,
    state: /[\p{L}\p{N}]/u.test(s) && [...s].length >= 2 ? s : "—",
  };
}

/** The preset these two templates are, or null for a custom pair. */
export function presetOf(details: string, state: string): StatusPreset | null {
  const [d, s] = [details.trim() || DEFAULT_DETAILS, state.trim() || DEFAULT_STATE];
  return STATUS_PRESETS.find((p) => p.details === d && p.state === s) ?? null;
}

/** What the profile card looks like: presence.rs `activity`, for the preview. */
export type CardOptions = {
  details: string; state: string; font: string; fontOn: string; wrap: boolean; album: boolean;
  play: string | null; second: string | null;
};
export type Card = { details: string; state: string; third: string; buttons: string[] };

/** font.rs `card_line`: letters on one line of the card. */
const CARD_LINE: Record<string, number> = { bold: 30, italic: 30, serif: 30, script: 27, gothic: 27, outline: 27, typewriter: 27, bubbles: 20, wide: 17 };

/** A lyric too long for one line, in two halves at the space nearest the middle. */
export function wrapLyric(text: string, line: number): [string, string] | null {
  const len = (s: string) => [...s].length;
  if (len(text) <= line) return null;
  let best: [string, string] | null = null;
  for (const m of text.matchAll(/ /g)) {
    const halves: [string, string] = [text.slice(0, m.index).trim(), text.slice(m.index).trim()];
    if (halves.some((h) => len(h) < 2)) continue;
    if (!best || Math.max(...halves.map(len)) < Math.max(...best.map(len))) best = halves;
  }
  return best;
}

export function previewCard(o: CardOptions, v: StatusVars): Card {
  const lyric = (t: string) => (o.fontOn === "song" ? t : applyFont(o.font, t));
  const song = (t: string) => (o.fontOn === "lyrics" ? t : applyFont(o.font, t));
  // Discord counts like JavaScript does; what gets too long stays plain.
  const fit = (styled: string, plain: string) => (styled.length <= MAX ? styled : plain);
  const plain = previewStatus(o.details, o.state, v);
  const styled = previewStatus(o.details, o.state, { title: song(v.title), artist: song(v.artist), album: song(v.album), lyric: lyric(v.lyric) });
  const card: Card = {
    details: fit(styled.details, plain.details),
    state: fit(styled.state, plain.state),
    third: o.album ? fit(song(v.album), v.album) : "",
    buttons: [o.play, o.second].filter((b): b is string => !!b),
  };
  const halves = o.wrap && (o.state.trim() || DEFAULT_STATE) === DEFAULT_STATE ? wrapLyric(v.lyric, o.fontOn === "song" ? 34 : (CARD_LINE[o.font] ?? 34)) : null;
  if (halves) {
    const both = halves.map(lyric);
    [card.state, card.third] = both.every((h) => h.length <= MAX) ? both : halves;
  }
  return card;
}
