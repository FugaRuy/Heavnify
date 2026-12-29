// node --test: the preview's letters are the ones Statusify sends (font.rs reads the same file).
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { FONTS, applyFont } from "../src/pages/status_font.ts";

const cases = JSON.parse(readFileSync(new URL("../tests/status_fonts.json", import.meta.url), "utf8"));

test("every font gives the letters in tests/status_fonts.json", () => {
  assert.deepEqual(FONTS.map((f) => f.id).sort(), Object.keys(cases).sort());
  for (const [font, texts] of Object.entries(cases)) for (const [plain, styled] of Object.entries(texts)) assert.equal(applyFont(font, plain), styled, `${font}: ${plain}`);
});

test("an unknown font leaves the text alone", () => assert.equal(applyFont("comic sans", "abc"), "abc"));
