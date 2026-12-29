// node --test: the status templates as Settings previews them.
import test from "node:test";
import assert from "node:assert/strict";
import * as S from "../src/pages/settings_status.ts";

const song = { title: "GODS", artist: "Lil Peep", album: "X", lyric: "I'm a god" };

test("placeholders are filled and everything else is kept", () => {
  assert.equal(S.renderTemplate(S.DEFAULT_DETAILS, song), "GODS — Lil Peep");
  assert.equal(S.renderTemplate("♪ {lyric} · {artist} ({album})", song), "♪ I'm a god · Lil Peep (X)");
  assert.equal(S.renderTemplate("{nope} {title} {", song), "{nope} GODS {");
  // One pass: a title that looks like a placeholder is not filled again.
  assert.equal(S.renderTemplate("{title} / {lyric}", { ...song, title: "{lyric}" }), "{lyric} / I'm a god");
});

test("the preview falls back the way the status does", () => {
  assert.deepEqual(S.previewStatus("", "", song), { details: "GODS — Lil Peep", state: "I'm a god" });
  // The lyric on the first line, between lines: the song instead of nothing.
  assert.equal(S.previewStatus("{lyric}", "{title}", { ...song, lyric: "" }).details, "GODS — Lil Peep");
  // Quotes around nothing are not a status.
  assert.equal(S.previewStatus(S.DEFAULT_DETAILS, "“{lyric}”", { ...song, lyric: "" }).state, "—");
  const long = S.previewStatus(S.DEFAULT_DETAILS, "♪ {lyric} · {artist}", { ...song, lyric: "la ".repeat(100).trim() }).state;
  assert.ok([...long].length <= 128 && long.endsWith("· Lil Peep"), long);
});

test("the layout choices go together in any way and are recognised again", () => {
  const seen = new Set();
  let n = 0;
  for (const first of ["title", "artist"]) for (const lyric of ["below", "above"]) for (const [, between] of S.SEPARATORS)
    for (const a of S.DECORATIONS) for (const b of S.DECORATIONS) {
      const l = { first, lyric, between, lyricStyle: a.id, songStyle: b.id };
      const t = S.layoutTemplates(l);
      n++;
      seen.add(t.details + "\n" + t.state);
      assert.deepEqual(S.layoutOf(t.details, t.state), l);
    }
  assert.equal(seen.size, n, "no two choices look the same");
  const some = { ...S.DEFAULT_LAYOUT, first: "artist", lyricStyle: "quote" };
  assert.deepEqual(S.layoutTemplates(some), { details: "{artist} — {title}", state: "“{lyric}”" });
  assert.deepEqual(S.layoutOf("", ""), S.DEFAULT_LAYOUT, "blank means the default");
  for (const [d, s] of [["{title}", "{lyric} !"], ["{lyric}", "{lyric}"], ["{title} — {artist}", "{title} — {artist}"]]) assert.equal(S.layoutOf(d, s), null);
});

test("symbols are short enough to go on to a second line", () => {
  for (const d of S.DECORATIONS) assert.ok([...d.before, ...d.after].length <= 6 && d.name, d.id);
});

test("the heading says what was chosen", () => {
  const head = (kind, text = "") => S.previewHeading(kind, text, song, "Music");
  assert.deepEqual([head("player"), head("artist"), head("song"), head("custom", "my sad {artist} list"), head("custom", " ")], ["Music", "Lil Peep", "GODS", "my sad Lil Peep list", "Music"]);
});

test("quotes go around a lyric on two lines, and never around nothing", () => {
  const t = S.layoutTemplates({ ...S.DEFAULT_LAYOUT, lyricStyle: "quote" });
  const c = S.previewCard({ ...look, ...t }, { ...song, lyric: "Walking all the way across the frozen river tonight" });
  assert.ok(c.state.startsWith("“Walking") && !c.state.endsWith("”") && c.third.endsWith("tonight”"), JSON.stringify(c));
  assert.equal(S.previewCard({ ...look, ...t }, song).state, "“I'm a god”");
  assert.equal(S.previewStatus("“{lyric}”", "{title}", { ...song, lyric: "" }).details, "GODS — Lil Peep");
});

const look = { details: "", state: "", lyricFont: "normal", songFont: "normal", wrap: true, album: true, play: "Play on Spotify", second: "Get Statusify" };

test("the card shows the font, the second half of a long lyric and the buttons", () => {
  assert.deepEqual(S.previewCard(look, song), { details: "GODS — Lil Peep", state: "I'm a god", third: "X", buttons: ["Play on Spotify", "Get Statusify"] });
  const long = { ...song, lyric: "Walking all the way across the frozen river tonight" };
  const c = S.previewCard({ ...look, lyricFont: "bold", second: null }, long);
  assert.equal(c.state + " " + c.third, "𝗪𝗮𝗹𝗸𝗶𝗻𝗴 𝗮𝗹𝗹 𝘁𝗵𝗲 𝘄𝗮𝘆 𝗮𝗰𝗿𝗼𝘀𝘀 𝘁𝗵𝗲 𝗳𝗿𝗼𝘇𝗲𝗻 𝗿𝗶𝘃𝗲𝗿 𝘁𝗼𝗻𝗶𝗴𝗵𝘁");
  assert.deepEqual(c.buttons, ["Play on Spotify"]);
  assert.equal(S.previewCard({ ...look, wrap: false, album: false }, long).third, "");
  const two = S.previewCard({ ...look, lyricFont: "smallcaps", songFont: "bold" }, song);
  assert.deepEqual([two.details, two.state], ["𝗚𝗢𝗗𝗦 — 𝗟𝗶𝗹 𝗣𝗲𝗲𝗽", "I'ᴍ ᴀ ɢᴏᴅ"], "one font each");
  // Too long in the font: plain, not cut.
  const wall = "la ".repeat(30).trim();
  assert.equal(S.previewCard({ ...look, lyricFont: "bold", wrap: false }, { ...song, lyric: wall }).state, wall);
});
