//! "Font": the status in other letters.
//!
//! Discord has no fonts for a status. Unicode has whole alphabets that look
//! like one (𝗯𝗼𝗹𝗱, 𝓼𝓬𝓻𝓲𝓹𝓽), so the letters are swapped for those. Only a-z, A-Z
//! and digits have them. An accented letter is swapped with its accent put
//! back on top; other scripts stay as they are. src/pages/status_font.ts is
//! the same table for the preview in Settings, and tests/status_fonts.json
//! holds both to the same answers.

use unicode_normalization::char::{decompose_canonical, is_combining_mark};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Font {
    #[default]
    Normal,
    Bold,
    Italic,
    Serif,
    Script,
    Gothic,
    Typewriter,
    Outline,
    Wide,
    SmallCaps,
    Bubbles,
}

/// The values of the settings `status_font` (lyrics) and `status_song_font`.
pub const NAMES: &[&str] = &["normal", "bold", "italic", "serif", "script", "gothic", "typewriter", "outline", "wide", "smallcaps", "bubbles"];
const ALL: [Font; 11] = [
    Font::Normal, Font::Bold, Font::Italic, Font::Serif, Font::Script, Font::Gothic, Font::Typewriter, Font::Outline, Font::Wide, Font::SmallCaps,
    Font::Bubbles,
];
const SMALL_CAPS: [char; 26] = [
    'ᴀ', 'ʙ', 'ᴄ', 'ᴅ', 'ᴇ', 'ꜰ', 'ɢ', 'ʜ', 'ɪ', 'ᴊ', 'ᴋ', 'ʟ', 'ᴍ', 'ɴ', 'ᴏ', 'ᴘ', 'ǫ', 'ʀ', 'ꜱ', 'ᴛ', 'ᴜ', 'ᴠ', 'ᴡ', 'x', 'ʏ', 'ᴢ',
];

impl Font {
    pub fn named(name: &str) -> Font {
        NAMES.iter().position(|n| n.eq_ignore_ascii_case(name.trim())).map_or(Font::Normal, |i| ALL[i])
    }

    /// First letters of the alphabets: capitals, small letters, digits (0 = none).
    fn starts(self) -> (u32, u32, u32) {
        match self {
            Font::Bold => (0x1D5D4, 0x1D5EE, 0x1D7EC),
            Font::Italic => (0x1D608, 0x1D622, 0),
            Font::Serif => (0x1D400, 0x1D41A, 0x1D7CE),
            Font::Script => (0x1D4D0, 0x1D4EA, 0),
            Font::Gothic => (0x1D56C, 0x1D586, 0),
            Font::Typewriter => (0x1D670, 0x1D68A, 0x1D7F6),
            Font::Outline => (0x1D538, 0x1D552, 0x1D7D8),
            Font::Wide => (0xFF21, 0xFF41, 0xFF10),
            Font::Bubbles => (0x24B6, 0x24D0, 0),
            Font::Normal | Font::SmallCaps => (0, 0, 0),
        }
    }

    fn glyph(self, c: char) -> char {
        // Letters that were in Unicode before the rest of their alphabet.
        match (self, c) {
            (Font::Outline, 'C') => return 'ℂ',
            (Font::Outline, 'H') => return 'ℍ',
            (Font::Outline, 'N') => return 'ℕ',
            (Font::Outline, 'P') => return 'ℙ',
            (Font::Outline, 'Q') => return 'ℚ',
            (Font::Outline, 'R') => return 'ℝ',
            (Font::Outline, 'Z') => return 'ℤ',
            (Font::Bubbles, '0') => return '⓪',
            (Font::Bubbles, '1'..='9') => return char::from_u32(0x2460 + c as u32 - '1' as u32).unwrap_or(c),
            (Font::SmallCaps, 'a'..='z') => return SMALL_CAPS[c as usize - 'a' as usize],
            _ => {}
        }
        let (upper, lower, digit) = self.starts();
        let (start, first) = match c {
            'A'..='Z' => (upper, 'A'),
            'a'..='z' => (lower, 'a'),
            '0'..='9' => (digit, '0'),
            _ => return c,
        };
        if start == 0 {
            return c;
        }
        char::from_u32(start + c as u32 - first as u32).unwrap_or(c)
    }

    pub fn apply(self, text: &str) -> String {
        if self == Font::Normal {
            return text.into();
        }
        let mut out = String::with_capacity(text.len() * 4);
        for c in text.chars() {
            if c.is_ascii() {
                out.push(self.glyph(c));
                continue;
            }
            let mut parts = Vec::with_capacity(3);
            decompose_canonical(c, |p| parts.push(p));
            if parts.len() > 1 && parts[0].is_ascii_alphabetic() && parts[1..].iter().all(|p| is_combining_mark(*p)) {
                out.push(self.glyph(parts[0]));
                out.extend(&parts[1..]);
            } else {
                out.push(c);
            }
        }
        out
    }

    /// Do its letters count twice against Discord's limits (see `units`)?
    pub fn is_double(self) -> bool {
        self.starts().0 > 0xFFFF
    }

    /// About how many letters fit on one line of the Discord card, where 34
    /// of the normal ones do.
    pub fn card_line(self) -> usize {
        match self {
            Font::Normal | Font::SmallCaps => 34,
            Font::Bold | Font::Italic | Font::Serif => 30,
            Font::Script | Font::Gothic | Font::Outline | Font::Typewriter => 27,
            Font::Bubbles => 20,
            Font::Wide => 17,
        }
    }
}

/// Length as a JavaScript string, which Discord's client is written in: most
/// of these letters count as two.
pub fn units(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_letters_as_the_preview() {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../tests/status_fonts.json")).unwrap();
        for (name, cases) in v.as_object().unwrap() {
            assert!(NAMES.contains(&name.as_str()), "{name}");
            for (plain, styled) in cases.as_object().unwrap() {
                assert_eq!(Font::named(name).apply(plain), styled.as_str().unwrap(), "{name}: {plain}");
            }
        }
        assert_eq!(v.as_object().unwrap().len(), NAMES.len());
    }

    #[test]
    fn every_letter_changes_and_none_is_shared() {
        let abc: String = ('a'..='z').chain('A'..='Z').collect();
        for f in ALL {
            let out = f.apply(&abc);
            assert_eq!(out.chars().count(), 52, "{f:?}");
            let distinct: std::collections::HashSet<char> = out.chars().collect();
            assert_eq!(distinct.len(), 52, "{f:?}");
            let kept = out.chars().zip(abc.chars()).filter(|(a, b)| a == b).count();
            let want = match f { Font::Normal => 52, Font::SmallCaps => 27, _ => 0 };
            assert_eq!(kept, want, "{f:?}");
            assert!(out.chars().all(char::is_alphanumeric), "{f:?}");
            assert_eq!(f.is_double(), units(&out) > 90, "{f:?}"); // Outline has 7 older letters
        }
    }

    #[test]
    fn an_unknown_name_is_the_normal_font() {
        assert_eq!(Font::named("comic sans"), Font::Normal);
        assert_eq!(Font::named(" Bold "), Font::Bold);
    }
}
