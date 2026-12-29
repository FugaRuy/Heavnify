// node --test: the search box in Settings.
import test from "node:test";
import assert from "node:assert/strict";
import { search } from "../src/pages/settings_search.ts";

const all = [
  { title: "Ready-made looks", where: "Status look › Looks", text: "One click sets the fonts" },
  { title: "Lyric font", where: "Lyrics", text: "typeface" },
  { title: "Fonts and symbols", where: "Status look › Fonts", text: "" },
  { title: "Launch at sign-in", where: "Window and shortcuts", text: "Starts Statusify autostart boot" },
];
const titles = (typed, max) => search(all, typed, max).map((e) => e.title);

test("a setting named after the word comes first, one that only mentions it last", () => {
  assert.deepEqual(titles("FONT "), ["Fonts and symbols", "Lyric font", "Ready-made looks"]);
  assert.deepEqual(titles("font", 1), ["Fonts and symbols"]);
});

test("every word has to match, in the name, the page or the extra words", () => {
  assert.deepEqual(titles("lyric font"), ["Lyric font"]);
  assert.deepEqual(titles("boot"), ["Launch at sign-in"]);
  assert.deepEqual(titles("font boot"), []);
  assert.deepEqual(titles("   "), []);
});
