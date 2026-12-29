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

test("a pair of templates is recognised as its preset", () => {
  for (const p of S.STATUS_PRESETS) assert.equal(S.presetOf(p.details, p.state)?.id, p.id);
  assert.equal(S.presetOf("", "")?.id, "default", "blank means the default");
  assert.equal(S.presetOf("{title}", "{lyric} !"), null);
  assert.equal(new Set(S.STATUS_PRESETS.map((p) => p.id)).size, S.STATUS_PRESETS.length);
});

const look = { details: "", state: "", font: "normal", fontOn: "lyrics", wrap: true, album: true, play: "Play on Spotify", second: "Get Statusify" };

test("the card shows the font, the second half of a long lyric and the buttons", () => {
  assert.deepEqual(S.previewCard(look, song), { details: "GODS — Lil Peep", state: "I'm a god", third: "X", buttons: ["Play on Spotify", "Get Statusify"] });
  const long = { ...song, lyric: "Walking all the way across the frozen river tonight" };
  const c = S.previewCard({ ...look, font: "bold", second: null }, long);
  assert.equal(c.state + " " + c.third, "𝗪𝗮𝗹𝗸𝗶𝗻𝗴 𝗮𝗹𝗹 𝘁𝗵𝗲 𝘄𝗮𝘆 𝗮𝗰𝗿𝗼𝘀𝘀 𝘁𝗵𝗲 𝗳𝗿𝗼𝘇𝗲𝗻 𝗿𝗶𝘃𝗲𝗿 𝘁𝗼𝗻𝗶𝗴𝗵𝘁");
  assert.deepEqual(c.buttons, ["Play on Spotify"]);
  assert.equal(S.previewCard({ ...look, wrap: false, album: false }, long).third, "");
  assert.equal(S.previewCard({ ...look, font: "bold", fontOn: "song" }, song).details, "𝗚𝗢𝗗𝗦 — 𝗟𝗶𝗹 𝗣𝗲𝗲𝗽");
  // Too long in the font: plain, not cut.
  const wall = "la ".repeat(30).trim();
  assert.equal(S.previewCard({ ...look, font: "bold", wrap: false }, { ...song, lyric: wall }).state, wall);
});
