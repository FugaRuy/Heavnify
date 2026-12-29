// node --test: status looks, shared as a file.
import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import * as L from "../src/pages/settings_look.ts";
import { layoutOf } from "../src/pages/settings_status.ts";

const mine = {
  status_font: "gothic", status_song_font: "normal", status_details_template: "{title} — {artist}", status_state_template: "☾ {lyric} ☽", status_name: "custom",
  status_name_text: "the rain", status_badge: "custom", badge_image: "https://a.example/b.gif", custom_image: "", instrumental_text: "…", wrap_lyrics: true, show_album: false,
  button_label: "Buy my stuff", button_url: "https://x.example", blacklist: "secret song", active_app_id: "123",
};

test("a look goes into a file and comes back the same, with nothing private in it", () => {
  const text = L.lookFile("Rainy", mine);
  for (const s of ["Buy my", "x.example", "secret", "123"]) assert.ok(!text.includes(s), s);
  const { name, settings } = L.readLook(text);
  assert.equal(name, "Rainy");
  assert.deepEqual(settings, L.lookOf(mine));
  assert.deepEqual(L.readLook("look at this!\n```json\n" + text + "```\nnice?").settings, settings, "copied out of a chat");
  assert.deepEqual(L.pictureSites(settings), ["a.example"]);
});

test("a look cannot change anything but the look", () => {
  const evil = { statusify_look: 1, name: "x", settings: { status_font: "bold", button_url: "https://ad.example", save_history: false, blacklist: "", custom_image: "http://plain.example/x.png", badge_image: "javascript:alert(1)", wrap_lyrics: "yes" } };
  assert.deepEqual(L.readLook(JSON.stringify(evil)).settings, { status_font: "bold", custom_image: "", badge_image: "" });
});

test("what is not a look says so", () => {
  for (const bad of ["", "hello", "{}", "[1]", '{"statusify_look":1}', "{ broken", '{"statusify_look":1,"settings":{}}']) assert.throws(() => L.readLook(bad), /look/i, bad);
  for (const s of [{ status_font: "comic" }, { status_badge: "cat" }, { status_name: "lyric" }]) assert.throws(() => L.readLook(JSON.stringify({ statusify_look: 1, settings: s })), /Update Statusify/);
  assert.throws(() => L.readLook(JSON.stringify({ statusify_look: 1, settings: { status_name_text: "x".repeat(300) } })), /too long/);
});

test("the ready-made looks are all different and made of the page's own choices", () => {
  assert.equal(new Set(L.LOOKS.map((l) => JSON.stringify(l.settings))).size, L.LOOKS.length);
  for (const l of L.LOOKS) {
    assert.ok(layoutOf(l.settings.status_details_template, l.settings.status_state_template), l.name);
    assert.deepEqual(L.readLook(L.lookFile(l.name, l.settings)).settings, { ...l.settings, badge_image: "", custom_image: "" });
    assert.ok(L.isLook({ ...mine, ...l.settings }, l));
  }
});

test("the badges are the ones the status knows, and their pictures exist", () => {
  const rust = readFileSync(new URL("../src-tauri/src/presence.rs", import.meta.url), "utf8");
  for (const b of L.BADGES) {
    assert.ok(rust.includes(`("${b.id}", "${b.file}")`), b.id);
    assert.ok(existsSync(new URL(`../public/badges/${b.file}`, import.meta.url)), b.file);
  }
});

test("a Giphy page becomes the GIF itself", () => {
  const gif = "https://media.giphy.com/media/3o7TKSjRrfIPjeiVyM/giphy.gif";
  assert.equal(L.pictureLink("https://giphy.com/gifs/cat-music-3o7TKSjRrfIPjeiVyM"), gif);
  assert.equal(L.pictureLink(" https://giphy.com/gifs/3o7TKSjRrfIPjeiVyM?utm=x "), gif);
  assert.equal(L.pictureLink(gif), gif);
  assert.equal(L.pictureLink("https://i.imgur.com/a.gif"), "https://i.imgur.com/a.gif");
});
