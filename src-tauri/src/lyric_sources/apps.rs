//! The lyrics LiMusic and Aeri already found, read from where they keep them on
//! this computer, so the status shows the same lines as the player. Read only:
//! nothing of theirs is changed.
//!
//! LiMusic (github.com/simohypers/limusic): an SQLite database,
//! `<data dir>/com.limusic.desktop/limusic.sqlite`. Table `lyrics_cache` holds a
//! song's lyrics as JSON by video id; the saved queue in table `settings` says
//! which video is the song playing, by its title.
//!
//! Aeri (github.com/grapedjuice/aeri): `<data dir>/ytm-rs[/data]/lyrics_cache/
//! <video id>-<0|1>.json.gz`, one gzip'd JSON file a song, and the lyrics the user
//! picked in `lyrics_custom/<video id>.json.gz`. Which song is playing comes from
//! its remote (the video id), or else from a file it wrote after the song started.

use super::{parse, Query};
use crate::lyrics::{Line, Lyrics};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The user's data folder: %APPDATA% on Windows, ~/.local/share on Linux.
fn data_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(PathBuf::from);
    }
    if cfg!(target_os = "macos") {
        return std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    }
    std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

// ── LiMusic ───────────────────────────────────────────────────────────

pub fn limusic_db() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("STATUSIFY_LIMUSIC_DB") {
        return Some(PathBuf::from(p));
    }
    Some(data_dir()?.join("com.limusic.desktop").join("limusic.sqlite")).filter(|p| p.is_file())
}

/// LiMusic's lyrics for the song, if it has found them.
pub fn limusic(db: &Path, q: &Query) -> Option<Lyrics> {
    let conn = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(400));
    let setting = |k: &str| conn.query_row("SELECT value FROM settings WHERE key = ?1", [k], |r| r.get::<_, String>(0)).ok();
    let mut ids = vec![];
    if let Some(id) = &q.video_id {
        ids.push(id.clone());
    }
    if let Some(queue) = setting("queue_json").and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
        let current = setting("queue_index").and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| v["current"].as_u64()).or_else(|| queue["current"].as_u64());
        ids.extend(limusic_ids(&queue, current, q));
    }
    for id in ids {
        let row: Option<Option<String>> = conn.query_row("SELECT lyrics FROM lyrics_cache WHERE video_id = ?1", [&id], |r| r.get(0)).ok();
        if let Some(l) = row.flatten().and_then(|json| limusic_lyrics(&json)) {
            return Some(l);
        }
    }
    None
}

/// Is the song in LiMusic's queue? Then LiMusic plays it, and is worth waiting for.
pub fn limusic_has(db: &Path, q: &Query) -> bool {
    let Ok(conn) = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX) else { return false };
    let _ = conn.busy_timeout(Duration::from_millis(400));
    let queue = conn.query_row("SELECT value FROM settings WHERE key = 'queue_json'", [], |r| r.get::<_, String>(0)).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    queue.is_some_and(|qv| !limusic_ids(&qv, None, q).is_empty())
}

/// The video ids in LiMusic's queue that are our song, the current one first.
fn limusic_ids(queue: &Value, current: Option<u64>, q: &Query) -> Vec<String> {
    let Some(items) = queue["items"].as_array() else { return vec![] };
    let want = parse::key(&q.title);
    let ours = |it: &Value| {
        let t = parse::key(it["title"].as_str().unwrap_or(""));
        !want.is_empty() && (t == want || (t.chars().count() >= 2 && (t.contains(&want) || want.contains(&t))))
    };
    let mut out = vec![];
    if let Some(it) = current.and_then(|c| items.get(c as usize)).filter(|it| ours(it)) {
        out.extend(it["video_id"].as_str().map(str::to_string));
    }
    for it in items.iter().filter(|it| ours(it)) {
        if let Some(id) = it["video_id"].as_str().filter(|id| !out.iter().any(|o| o == id)) {
            out.push(id.to_string());
        }
    }
    out
}

/// One row of `lyrics_cache`: {source, synced, instrumental, lines: [{time_ms, text}]}.
pub fn limusic_lyrics(json: &str) -> Option<Lyrics> {
    let v: Value = serde_json::from_str(json).ok()?;
    let name = format!("LiMusic ({})", v["source"].as_str().unwrap_or("saved"));
    let lines = v["lines"].as_array()?;
    if v["synced"].as_bool() == Some(true) {
        let timed: Vec<Line> = lines
            .iter()
            .filter_map(|l| Some(Line { start_ms: l["time_ms"].as_i64()?, words: l["text"].as_str().unwrap_or("").to_string() }))
            .collect();
        if let Some(l) = parse::synced(&name, timed) {
            return Some(l);
        }
    }
    let text: Vec<&str> = lines.iter().map(|l| l["text"].as_str().unwrap_or("")).collect();
    parse::plain(&name, &text.join("\n"))
}

// ── Aeri ──────────────────────────────────────────────────────────────

pub fn aeri_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("STATUSIFY_AERI_DIR").or_else(|| std::env::var_os("YTM_DATA_DIR")) {
        return Some(PathBuf::from(p));
    }
    let base = data_dir()?.join("ytm-rs");
    // ProjectDirs puts it in a "data" folder of its own on Windows.
    [base.join("data"), base].into_iter().find(|d| d.join("lyrics_cache").is_dir() || d.join("lyrics_custom").is_dir())
}

/// Aeri's lyrics for the song: the ones picked by hand first, then the cached ones.
/// `since`: when our song started, for telling Aeri's newest file is about it.
pub fn aeri(dir: &Path, q: &Query, since: SystemTime) -> Option<Lyrics> {
    let mut ids: Vec<String> = q.video_id.iter().cloned().collect();
    // A file Aeri wrote after the song started is the song's, when it is the only one.
    let fresh: Vec<String> = std::fs::read_dir(dir.join("lyrics_cache"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= since))
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json.gz")).and_then(|n| n.rsplit_once('-')).map(|(id, _)| id.to_string()))
        .collect();
    if let [only] = fresh.as_slice() {
        ids.push(only.clone());
    }
    for id in ids {
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || id.is_empty() {
            continue;
        }
        let files = [dir.join("lyrics_custom").join(format!("{id}.json.gz")), dir.join("lyrics_cache").join(format!("{id}-1.json.gz")), dir.join("lyrics_cache").join(format!("{id}-0.json.gz"))];
        for f in files {
            if let Some(l) = std::fs::read(&f).ok().and_then(|b| gunzip(&b)).and_then(|j| aeri_lyrics(&j)) {
                return Some(l);
            }
        }
    }
    None
}

fn gunzip(bytes: &[u8]) -> Option<String> {
    use std::io::Read;
    let mut s = String::new();
    flate2::read::GzDecoder::new(bytes).read_to_string(&mut s).ok()?;
    Some(s)
}

/// {set: {sources: [{lines: [{start, text}], sync: "Word" | "Line" | "None", provider}]}}:
/// the first timed source, else the first one with text.
pub fn aeri_lyrics(json: &str) -> Option<Lyrics> {
    let v: Value = serde_json::from_str(json).ok()?;
    let sources = v["set"]["sources"].as_array()?;
    let name = |s: &Value| format!("Aeri ({})", s["provider"].as_str().unwrap_or("saved"));
    for s in sources.iter().filter(|s| s["sync"].as_str().is_some_and(|k| k != "None")) {
        let lines: Vec<Line> = s["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| Some(Line { start_ms: l["start"].as_i64()?, words: l["text"].as_str().unwrap_or("").to_string() }))
            .collect();
        if let Some(l) = parse::synced(&name(s), lines) {
            return Some(l);
        }
    }
    sources.iter().find_map(|s| {
        let text: Vec<&str> = s["lines"].as_array()?.iter().map(|l| l["text"].as_str().unwrap_or("")).collect();
        parse::plain(&name(s), &text.join("\n"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn q(title: &str, id: Option<&str>) -> Query {
        Query { title: title.into(), artist: "뮤지".into(), album: String::new(), duration_ms: 202_000, video_id: id.map(str::to_string) }
    }

    #[test]
    fn limusic_database_gives_the_playing_songs_lyrics() {
        let dir = std::env::temp_dir().join(format!("statusify-limusic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("limusic.sqlite");
        let _ = std::fs::remove_file(&db);
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL); CREATE TABLE lyrics_cache (video_id TEXT PRIMARY KEY, lyrics TEXT, fetched_at INTEGER NOT NULL);").unwrap();
        let queue = json!({"items": [{"video_id": "other", "title": "Else", "artists": "X"}, {"video_id": "vid", "title": "아무것도 아니야 (feat. 스페이스 카우보이)", "artists": "뮤지"}], "current": 1});
        c.execute("INSERT INTO settings VALUES ('queue_json', ?1)", [queue.to_string()]).unwrap();
        c.execute("INSERT INTO settings VALUES ('queue_index', ?1)", [json!({"current": 1}).to_string()]).unwrap();
        let lyr = json!({"source": "Netease Cloud Music", "synced": true, "lines": [{"time_ms": 1000, "text": "그날처럼"}, {"time_ms": 4000, "text": "오 오직"}]});
        c.execute("INSERT INTO lyrics_cache VALUES ('vid', ?1, 1)", [lyr.to_string()]).unwrap();
        c.execute("INSERT INTO lyrics_cache VALUES ('other', NULL, 1)", []).unwrap();
        let l = limusic(&db, &q("아무것도 아니야 (feat. 스페이스 카우보이)", None)).expect("found");
        assert_eq!((l.mode.as_str(), l.source.as_str(), l.synced.len()), ("synced", "LiMusic (Netease Cloud Music)", 2));
        assert!(limusic(&db, &q("Else", None)).is_none(), "LiMusic found nothing for that one");
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn aeri_cache_files_are_read() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("statusify-aeri-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("lyrics_cache")).unwrap();
        let entry = json!({"version": 2, "saved": 1, "video_id": "vid", "netease": false, "set": {"sources": [
            {"lines": [{"start": 0, "dur": 0, "text": "plain one"}], "sync": "None", "provider": "UnisonPlain"},
            {"lines": [{"start": 1000, "dur": 900, "text": "a"}, {"start": 3000, "dur": 900, "text": "b"}], "sync": "Line", "provider": "LrclibSynced"}
        ]}});
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
        gz.write_all(entry.to_string().as_bytes()).unwrap();
        let since = SystemTime::now() - Duration::from_secs(5);
        std::fs::write(dir.join("lyrics_cache/vid-0.json.gz"), gz.finish().unwrap()).unwrap();
        let by_id = aeri(&dir, &q("x", Some("vid")), SystemTime::now() + Duration::from_secs(60)).expect("by id");
        assert_eq!((by_id.mode.as_str(), by_id.source.as_str()), ("synced", "Aeri (LrclibSynced)"));
        assert!(aeri(&dir, &q("x", None), since).is_some(), "the only file written since the song started");
        assert!(aeri(&dir, &q("x", None), SystemTime::now() + Duration::from_secs(60)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
