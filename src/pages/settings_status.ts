// Status templates: what the two text lines of the Discord status say.
// Free of the DOM, so it is testable on its own
// (tests-ts/settings_status.test.mjs). The rules mirror presence.rs
// (render_template); this copy only draws the preview in Settings.

import { applyFont } from "./status_font.ts";

export const DEFAULT_DETAILS = "{title} — {artist}";
export const DEFAULT_STATE = "{lyric}";

export type StatusVars = { title: string; artist: string; album: string; lyric: string };

/** Something around a line. presence.rs `lyric_frame` allows 6 characters. */
export type Decoration = { id: string; name: string; before: string; after: string };
const around = (id: string, name: string, before: string, after = ""): Decoration => ({ id, name, before, after });
export const DECORATIONS: Decoration[] = [
  around("plain", "None", ""),
  around("note", "Note", "♪ "),
  around("quote", "Quotes", "“", "”"),
  around("stars", "Stars", "✦ ", " ✦"),
  around("moon", "Moons", "☾ ", " ☽"),
  around("hearts", "Hearts", "♡ ", " ♡"),
  around("waves", "Waves", "~ ", " ~"),
  around("arrows", "Arrows", "» ", " «"),
  around("corners", "Corners", "『", "』"),
  around("notes", "Music", "🎶 ", " 🎶"),
  around("mic", "Microphone", "🎤 "),
  around("headphones", "Headphones", "🎧 "),
  around("fire", "Fire", "🔥 ", " 🔥"),
  around("blackheart", "Black hearts", "🖤 ", " 🖤"),
  around("broken", "Broken hearts", "💔 ", " 💔"),
  around("sparkles", "Sparkles", "✨ ", " ✨"),
];
export const SEPARATORS: [text: string, id: string][] = [["—", "dash"], ["·", "dot"], ["|", "bar"], ["/", "slash"], ["✦", "star"], ["♡", "heart"]];

/** A layout is choices that go together in any way. */
export type Layout = { first: string; lyric: string; between: string; lyricStyle: string; songStyle: string };
/** What Statusify has always shown. */
export const DEFAULT_LAYOUT: Layout = { first: "title", lyric: "below", between: "dash", lyricStyle: "plain", songStyle: "plain" };

const decorate = (id: string, text: string) => {
  const d = DECORATIONS.find((x) => x.id === id) ?? DECORATIONS[0];
  return d.before + text + d.after;
};

export function layoutTemplates(l: Layout): { details: string; state: string } {
  const mid = ` ${SEPARATORS.find((s) => s[1] === l.between)?.[0] ?? "—"} `;
  const song = decorate(l.songStyle, l.first === "artist" ? `{artist}${mid}{title}` : `{title}${mid}{artist}`);
  const lyric = decorate(l.lyricStyle, "{lyric}");
  return l.lyric === "above" ? { details: lyric, state: song } : { details: song, state: lyric };
}

/** What a line made by layoutTemplates was made of; null for anything else. */
function readLine(line: string): Partial<Layout> | null {
  for (const d of DECORATIONS) {
    if (!line.startsWith(d.before) || !line.endsWith(d.after)) continue;
    const inner = line.slice(d.before.length, line.length - d.after.length);
    if (inner === "{lyric}") return { lyricStyle: d.id };
    for (const [text, between] of SEPARATORS) {
      if (inner === `{title} ${text} {artist}`) return { songStyle: d.id, between, first: "title" };
      if (inner === `{artist} ${text} {title}`) return { songStyle: d.id, between, first: "artist" };
    }
  }
  return null;
}

/** The choices these two templates are, or null for the user's own text. */
export function layoutOf(details: string, state: string): Layout | null {
  const d = readLine(details.trim() || DEFAULT_DETAILS);
  const s = readLine(state.trim() || DEFAULT_STATE);
  if (!d || !s || !!d.lyricStyle === !!s.lyricStyle) return null;
  return { ...DEFAULT_LAYOUT, ...d, ...s, lyric: d.lyricStyle ? "above" : "below" };
}

/** What follows "Listening to": presence.rs `heading`. `player` = nothing chosen. */
export function previewHeading(kind: string, text: string, v: StatusVars, player: string): string {
  const template = kind === "artist" ? "{artist}" : kind === "song" ? "{title}" : kind === "custom" ? text : "";
  const own = cut(renderTemplate(template, { ...v, lyric: "" }).trim(), MAX);
  return [...own].length >= 2 ? own : player;
}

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
  const bare = !v.lyric && details.includes("{lyric}");
  const st = state.trim() || DEFAULT_STATE;
  const fixed = [...renderTemplate(st, { ...v, lyric: "" })].length;
  const room = st.includes("{lyric}") ? Math.max(32, MAX - fixed) : MAX;
  const s = cut(renderTemplate(st, { ...v, lyric: cut(v.lyric, room) }).trim(), MAX);
  return {
    details: [...d].length >= 2 && !(bare && !/[\p{L}\p{N}]/u.test(d)) ? d : label,
    state: /[\p{L}\p{N}]/u.test(s) && [...s].length >= 2 ? s : "—",
  };
}

/** What the profile card looks like: presence.rs `activity`, for the preview. */
export type CardOptions = {
  details: string; state: string; lyricFont: string; songFont: string; wrap: boolean; album: boolean;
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

/** presence.rs `lyric_frame`: the decoration around a lyric that is alone on its line. */
function lyricFrame(template: string): [string, string] | null {
  const at = template.indexOf("{lyric}");
  if (at < 0) return null;
  const [before, after] = [template.slice(0, at), template.slice(at + 7)];
  return !/\{/.test(before + after) && [...before, ...after].length <= 6 ? [before, after] : null;
}

export function previewCard(o: CardOptions, v: StatusVars): Card {
  const lyric = (t: string) => applyFont(o.lyricFont, t);
  const song = (t: string) => applyFont(o.songFont, t);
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
  const frame = lyricFrame(o.state.trim() || DEFAULT_STATE);
  const halves = o.wrap && frame ? wrapLyric(v.lyric, (CARD_LINE[o.lyricFont] ?? 34) - [...frame.join("")].length) : null;
  if (frame && halves) {
    const framed = ([a, b]: string[]) => [frame[0] + a, b + frame[1]];
    const both = framed(halves.map(lyric));
    [card.state, card.third] = both.every((t) => t.length <= MAX) ? both : framed(halves);
  }
  return card;
}
