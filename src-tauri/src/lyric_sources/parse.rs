//! The formats lyric sources answer in, made into Statusify's `Lyrics`: LRC (also
//! with word tags), TTML (Apple Music, Better Lyrics, Unison), timed JSON rows and
//! plain text. Plus the test of whether a search result is our song.

use crate::lyrics::{bare_title, parse_lrc, same_artists, Line, Lyrics};
use regex::Regex;
use std::sync::LazyLock;

/// Lines this far from our song's length are another cut of it, or another song.
pub const LENGTH_TOLERANCE_S: f64 = 4.0;

/// Timed lines, or None when there are none worth showing (no lines, or every
/// line at the same moment: that is plain text dressed as LRC).
pub fn synced(source: &str, mut lines: Vec<Line>) -> Option<Lyrics> {
    for l in &mut lines {
        l.words = tidy(&l.words);
    }
    lines.sort_by_key(|l| l.start_ms);
    let words = lines.iter().filter(|l| !l.words.is_empty()).count();
    let first = lines.first()?.start_ms;
    if words < 2 || lines.iter().all(|l| l.start_ms == first) {
        return None;
    }
    Some(Lyrics { mode: "synced".into(), synced: lines, plain: vec![], source: source.into() })
}

/// Plain text, or None when it is empty or is a "no lyrics" notice.
pub fn plain(source: &str, text: &str) -> Option<Lyrics> {
    let lines: Vec<String> = text.replace('\r', "").lines().map(|l| tidy(l)).collect();
    let words = lines.iter().filter(|l| !l.is_empty()).count();
    if words < 2 {
        return None;
    }
    let start = lines.iter().position(|l| !l.is_empty()).unwrap_or(0);
    let end = lines.iter().rposition(|l| !l.is_empty()).map_or(lines.len(), |i| i + 1);
    Some(Lyrics { mode: "plain".into(), synced: vec![], plain: lines[start..end].to_vec(), source: source.into() })
}

/// LRC, TTML or plain text, whichever `text` is.
pub fn any(source: &str, text: &str) -> Option<Lyrics> {
    let t = text.trim();
    if t.starts_with('<') && t.contains("<p") {
        return synced(source, ttml(t)).or_else(|| plain(source, &ttml_text(t)));
    }
    let lrc = lrc(t);
    if !lrc.is_empty() {
        return synced(source, lrc);
    }
    plain(source, t)
}

static WORD_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<\d+:\d+(?:[.:]\d+)?>|\(\d+,\d+(?:,\d+)?\)").unwrap());

/// LRC lines, without the word tags of "enhanced" LRC (`<00:12.34>`) and KRC/YRC
/// word stamps (`(120,300,0)`), which a status line has no use for.
pub fn lrc(text: &str) -> Vec<Line> {
    let mut lines = parse_lrc(text);
    for l in &mut lines {
        l.words = WORD_TAG.replace_all(&l.words, "").to_string();
    }
    lines
}

static P_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<p\b([^>]*)>(.*?)</p>").unwrap());
static BEGIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\bbegin="([^"]+)""#).unwrap());
static BG_SPAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?s)<span[^>]*ttm:role="x-(?:bg|translation|roman)[^"]*"[^>]*>.*?</span>"#).unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());

/// TTML: every `<p begin=...>` a line, background vocals and translations left out.
pub fn ttml(doc: &str) -> Vec<Line> {
    let mut out = vec![];
    for c in P_TAG.captures_iter(doc) {
        let Some(begin) = BEGIN.captures(&c[1]).and_then(|b| clock_ms(&b[1])) else { continue };
        // Nested spans of a background part: drop them first, innermost included.
        let mut body = c[2].to_string();
        for _ in 0..3 {
            let next = BG_SPAN.replace_all(&body, "").to_string();
            if next == body {
                break;
            }
            body = next;
        }
        let text = entities(&TAG.replace_all(&body.replace("<br/>", " ").replace("<br />", " "), ""));
        out.push(Line { start_ms: begin, words: text.split_whitespace().collect::<Vec<_>>().join(" ") });
    }
    out
}

/// The text of a TTML document without its times, one `<p>` a line.
pub fn ttml_text(doc: &str) -> String {
    P_TAG.captures_iter(doc).map(|c| entities(&TAG.replace_all(&c[2], "")).trim().to_string()).collect::<Vec<_>>().join("\n")
}

/// "12.5s", "1:02.5", "01:02:03.250", "750ms" -> milliseconds.
pub fn clock_ms(t: &str) -> Option<i64> {
    let t = t.trim();
    if let Some(ms) = t.strip_suffix("ms") {
        return ms.parse::<f64>().ok().map(|v| v as i64);
    }
    let t = t.strip_suffix('s').unwrap_or(t);
    let mut secs = 0.0;
    for part in t.split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    (secs.is_finite() && secs >= 0.0).then(|| (secs * 1000.0).round() as i64)
}

pub fn entities(s: &str) -> String {
    s.replace("&amp;", "&").replace("&apos;", "'").replace("&#39;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ")
}

fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A title as catalogues file it: no "(feat. ...)", "(Official Video)" or "- Remastered",
/// letters and digits only, lower case. Characters of every script count.
pub fn key(title: &str) -> String {
    let t = title.split('|').next().unwrap_or(title);
    bare_title(t).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// A YouTube title without what no catalogue files a song under: what follows a
/// `|` and every bracketed aside.
pub fn search_title(title: &str) -> String {
    let title = title.split('|').next().unwrap_or_default();
    let mut depth = 0u32;
    let mut out = String::new();
    for c in title.chars() {
        match c {
            '(' | '[' | '【' | '（' => depth += 1,
            ')' | ']' | '】' | '）' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let t = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { title.trim().to_string() } else { t }
}

/// How well a search result fits our song: None when it is another song, else the
/// distance in length (seconds, 0 when either is unknown). A result must have our
/// title (or one inside the other: "아무것도 아니야" in "아무것도 아니야 (feat. X)"),
/// and our artist unless the lengths agree to the second.
pub fn fits(title: &str, artist: &str, secs: Option<f64>, q: &super::Query) -> Option<f64> {
    let (a, b) = (key(title), key(&q.title));
    let short = a.chars().count().min(b.chars().count());
    let title_ok = !a.is_empty() && !b.is_empty() && (a == b || (short >= 2 && (a.contains(&b) || b.contains(&a))));
    if !title_ok {
        return None;
    }
    let diff = match (secs.filter(|s| *s > 0.0), q.secs()) {
        (Some(x), Some(y)) => Some((x - y).abs()),
        _ => None,
    };
    if diff.is_some_and(|d| d > LENGTH_TOLERANCE_S) {
        return None;
    }
    let artist_ok = artist.trim().is_empty()
        || q.artist.trim().is_empty()
        || same_artists(artist, &q.artist)
        || same_artists(&q.artist, artist)
        || key(artist).contains(&key(&q.artist))
        || key(&q.artist).contains(&key(artist));
    if !artist_ok && !diff.is_some_and(|d| d <= 1.5) {
        return None;
    }
    Some(diff.unwrap_or(0.0) + if a == b { 0.0 } else { 0.5 } + if artist_ok { 0.0 } else { 1.0 })
}

/// The best fitting of several results.
pub fn best<T>(q: &super::Query, items: impl IntoIterator<Item = T>, info: impl Fn(&T) -> (String, String, Option<f64>)) -> Option<T> {
    let mut best: Option<(f64, T)> = None;
    for it in items {
        let (t, a, s) = info(&it);
        if let Some(score) = fits(&t, &a, s, q) {
            if best.as_ref().is_none_or(|(b, _)| score < *b) {
                best = Some((score, it));
            }
        }
    }
    best.map(|(_, it)| it)
}

#[cfg(test)]
mod tests {
    use super::super::Query;
    use super::*;

    fn q(title: &str, artist: &str, secs: i64) -> Query {
        Query { title: title.into(), artist: artist.into(), album: String::new(), duration_ms: secs * 1000, video_id: None }
    }

    #[test]
    fn ttml_lines_without_background_vocals() {
        let doc = r#"<tt><body><div><p begin="00:12.500" end="00:14.000"><span begin="12.5s">Hello</span> <span>world</span><span ttm:role="x-bg"><span>(ooh)</span></span></p><p begin="1:02.25">Rock &amp; roll</p></div></body></tt>"#;
        let l = any("T", doc).unwrap();
        assert_eq!(l.mode, "synced");
        assert_eq!(l.synced, vec![Line { start_ms: 12_500, words: "Hello world".into() }, Line { start_ms: 62_250, words: "Rock & roll".into() }]);
    }

    #[test]
    fn enhanced_lrc_loses_its_word_tags() {
        let l = any("T", "[00:01.00]<00:01.00>Hel<00:01.50>lo\n[00:03.00]Next line").unwrap();
        assert_eq!(l.synced[0].words, "Hello");
        assert_eq!(l.synced.len(), 2);
    }

    #[test]
    fn lyrics_all_at_zero_are_plain_text() {
        assert!(any("T", "[00:00.00]a\n[00:00.00]b").is_none());
        assert_eq!(any("T", "one\ntwo\n").unwrap().mode, "plain");
    }

    #[test]
    fn a_result_must_be_our_song() {
        let ours = q("아무것도 아니야 (feat. 스페이스 카우보이)", "뮤지", 202);
        assert!(fits("아무것도 아니야", "뮤지", Some(201.0), &ours).is_some());
        assert!(fits("아무것도 아니야", "Muzie", Some(202.0), &ours).is_some(), "the length vouches for another spelling of the artist");
        assert!(fits("아무것도 아니야", "Muzie", Some(190.0), &ours).is_none());
        assert!(fits("Something else", "뮤지", Some(202.0), &ours).is_none());
        assert!(fits("Money", "Pink Floyd", None, &q("Money", "Someone", 0)).is_none());
        assert!(fits("Money (Remastered)", "Pink Floyd", None, &q("Money", "Pink Floyd", 0)).is_some());
    }

    #[test]
    fn clock_formats() {
        assert_eq!(clock_ms("12.5s"), Some(12_500));
        assert_eq!(clock_ms("01:02:03.250"), Some(3_723_250));
        assert_eq!(clock_ms("750ms"), Some(750));
        assert_eq!(clock_ms("x"), None);
    }

    #[test]
    fn youtube_titles_are_searched_bare() {
        assert_eq!(search_title("Bad Apple (English Cover) | Lyrics"), "Bad Apple");
        assert_eq!(search_title("【MV】"), "【MV】");
    }
}
