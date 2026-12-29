// Status looks: everything about how the status looks, set at once, saved to a
// file and read back. Free of the DOM (tests-ts/settings_look.test.mjs).

import { DEFAULT_LAYOUT, layoutTemplates, type Layout } from "./settings_status.ts";
import { FONTS } from "./status_font.ts";

export const BADGES: { id: string; name: string; file: string }[] = [
  { id: "vinyl", name: "Vinyl", file: "vinyl.gif" },
  { id: "equalizer", name: "Equalizer", file: "equalizer.gif" },
  { id: "cassette", name: "Cassette", file: "cassette.png" },
  { id: "headphones", name: "Headphones", file: "headphones.png" },
  { id: "note", name: "Note", file: "note.png" },
  { id: "heart", name: "Heart", file: "heart.png" },
  { id: "brokenheart", name: "Broken heart", file: "brokenheart.png" },
  { id: "star", name: "Star", file: "star.png" },
  { id: "moon", name: "Moon", file: "moon.png" },
  { id: "flame", name: "Flame", file: "flame.png" },
];

export type Values = Record<string, string | boolean>;
export type Look = { name: string; settings: Values };

const style = (font: string, songFont: string, badge: string, layout: Partial<Layout>): Values => {
  const t = layoutTemplates({ ...DEFAULT_LAYOUT, ...layout });
  return { status_font: font, status_song_font: songFont, status_badge: badge, status_details_template: t.details, status_state_template: t.state };
};
/** The heading, the pictures and the buttons stay as they are with these. */
export const LOOKS: Look[] = [
  { name: "Classic", settings: style("normal", "normal", "off", {}) },
  { name: "Gothic", settings: style("gothic", "bold", "brokenheart", { lyricStyle: "quote" }) },
  { name: "Soft", settings: style("script", "italic", "heart", { lyricStyle: "hearts", between: "heart" }) },
  { name: "Retro", settings: style("typewriter", "typewriter", "cassette", { lyricStyle: "note", between: "slash" }) },
  { name: "Night", settings: style("italic", "smallcaps", "moon", { lyricStyle: "moon", between: "dot" }) },
  { name: "Loud", settings: style("bold", "bold", "flame", { lyricStyle: "fire", between: "bar" }) },
  { name: "Record", settings: style("serif", "serif", "vinyl", { lyricStyle: "note" }) },
  { name: "Minimal", settings: style("smallcaps", "normal", "off", { between: "dot" }) },
];

export const isLook = (prefs: Record<string, unknown>, look: Look) => Object.entries(look.settings).every(([k, v]) => prefs[k] === v);

/** What a shared look may set, and nothing else: no buttons (they are links
 *  someone else would be advertising), nothing about privacy or accounts. */
const TEXTS = ["status_font", "status_song_font", "status_details_template", "status_state_template", "status_name", "status_name_text", "status_badge", "badge_image", "custom_image", "instrumental_text"];
const SWITCHES = ["wrap_lyrics", "show_album"];
const PICTURES = ["badge_image", "custom_image"];
export const LOOK_KEYS = [...TEXTS, ...SWITCHES];

/** Discord can load it for everyone; the name of an upload is the user's own. */
const sharable = (link: string) => (link.startsWith("https://") ? link : "");

export function lookOf(prefs: Record<string, unknown>): Values {
  const v: Values = {};
  for (const k of TEXTS) if (typeof prefs[k] === "string") v[k] = prefs[k] as string;
  for (const k of SWITCHES) if (typeof prefs[k] === "boolean") v[k] = prefs[k] as boolean;
  return v;
}

export function lookFile(name: string, prefs: Record<string, unknown>): string {
  const settings = lookOf(prefs);
  for (const k of PICTURES) settings[k] = sharable(String(settings[k] ?? ""));
  return JSON.stringify({ statusify_look: 1, name: name.trim() || "My look", settings }, null, 2) + "\n";
}

/** Read a look someone else made. Throws a message for the user. */
export function readLook(text: string): Look {
  const [from, to] = [text.indexOf("{"), text.lastIndexOf("}")];
  let v: any = null;
  try {
    // Copied from a chat, it can have words or ``` around it.
    if (text.length <= 64 * 1024 && from >= 0) v = JSON.parse(text.slice(from, to + 1));
  } catch {
    /* said below */
  }
  if (!v || typeof v !== "object" || !v.statusify_look || !v.settings || typeof v.settings !== "object") {
    throw new Error("That isn't a Statusify look. It has to be the whole text or file someone shared.");
  }
  const settings: Values = {};
  for (const k of TEXTS) {
    const x = v.settings[k];
    if (typeof x !== "string") continue;
    if (x.length > 256) throw new Error("A text in this look is too long for Discord.");
    settings[k] = PICTURES.includes(k) ? sharable(x.trim()) : x;
  }
  for (const k of SWITCHES) if (typeof v.settings[k] === "boolean") settings[k] = v.settings[k];
  const known = (k: string, ids: string[]) => settings[k] === undefined || ids.includes(String(settings[k]));
  const fonts = FONTS.map((f) => f.id as string);
  if (!known("status_font", fonts) || !known("status_song_font", fonts) || !known("status_badge", ["off", "custom", ...BADGES.map((b) => b.id)]) || !known("status_name", ["player", "artist", "song", "custom"])) {
    throw new Error("This look uses something your Statusify doesn't have. Update Statusify and try again.");
  }
  if (!Object.keys(settings).length) throw new Error("This look is empty.");
  return { name: String(v.name ?? "").trim().slice(0, 60) || "A look", settings };
}

/** The sites a look's pictures come from, to say before it is used. */
export function pictureSites(v: Values): string[] {
  const used = [v.custom_image, v.status_badge === "custom" ? v.badge_image : ""];
  const hosts = used.flatMap((u) => { try { return u ? [new URL(String(u)).hostname] : []; } catch { return []; } });
  return [...new Set(hosts)];
}

/** Giphy's Share button gives a page; the GIF itself has a fixed address. */
export function pictureLink(link: string): string {
  const id = link.trim().match(/^https?:\/\/(?:www\.)?giphy\.com\/(?:gifs|stickers|embed)\/(?:[^/?#]*-)?([A-Za-z0-9]{8,})(?:[/?#].*)?$/)?.[1];
  return id ? `https://media.giphy.com/media/${id}/giphy.gif` : link.trim();
}
