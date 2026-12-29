// The status in other letters: src-tauri/src/font.rs for the preview in
// Settings. Free of the DOM. tests/status_fonts.json checks both.

export type FontId = "normal" | "bold" | "italic" | "serif" | "script" | "gothic" | "typewriter" | "outline" | "wide" | "smallcaps" | "bubbles";

export const FONTS: { id: FontId; name: string }[] = [
  { id: "normal", name: "Normal" },
  { id: "bold", name: "Bold" },
  { id: "italic", name: "Italic" },
  { id: "serif", name: "Book" },
  { id: "script", name: "Script" },
  { id: "gothic", name: "Gothic" },
  { id: "typewriter", name: "Typewriter" },
  { id: "outline", name: "Outline" },
  { id: "smallcaps", name: "Small caps" },
  { id: "bubbles", name: "Bubbles" },
  { id: "wide", name: "Wide" },
];

/** First letters: capitals, small letters, digits (0 = none). */
const STARTS: Partial<Record<FontId, [number, number, number]>> = {
  bold: [0x1d5d4, 0x1d5ee, 0x1d7ec],
  italic: [0x1d608, 0x1d622, 0],
  serif: [0x1d400, 0x1d41a, 0x1d7ce],
  script: [0x1d4d0, 0x1d4ea, 0],
  gothic: [0x1d56c, 0x1d586, 0],
  typewriter: [0x1d670, 0x1d68a, 0x1d7f6],
  outline: [0x1d538, 0x1d552, 0x1d7d8],
  wide: [0xff21, 0xff41, 0xff10],
  bubbles: [0x24b6, 0x24d0, 0],
};
const ODD: Partial<Record<FontId, Record<string, string>>> = {
  outline: { C: "ℂ", H: "ℍ", N: "ℕ", P: "ℙ", Q: "ℚ", R: "ℝ", Z: "ℤ" },
  bubbles: { "0": "⓪", "1": "①", "2": "②", "3": "③", "4": "④", "5": "⑤", "6": "⑥", "7": "⑦", "8": "⑧", "9": "⑨" },
  smallcaps: Object.fromEntries([..."ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘǫʀꜱᴛᴜᴠᴡxʏᴢ"].map((c, i) => [String.fromCharCode(97 + i), c])),
};

function glyph(font: FontId, c: string): string {
  const odd = ODD[font]?.[c];
  if (odd) return odd;
  const s = STARTS[font];
  if (!s) return c;
  const [start, first] = /[A-Z]/.test(c) ? [s[0], 65] : /[a-z]/.test(c) ? [s[1], 97] : /[0-9]/.test(c) ? [s[2], 48] : [0, 0];
  return start ? String.fromCodePoint(start + c.charCodeAt(0) - first) : c;
}

export function applyFont(font: string, text: string): string {
  if (font === "normal" || !FONTS.some((f) => f.id === font)) return text;
  return [...text]
    .map((c) => {
      const [base, ...marks] = [...c.normalize("NFD")];
      if (!marks.length) return glyph(font as FontId, c);
      return /[A-Za-z]/.test(base) && marks.every((m) => /\p{M}/u.test(m)) ? glyph(font as FontId, base) + marks.join("") : c;
    })
    .join("");
}
