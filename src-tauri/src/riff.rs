//! Riff (github.com/rootscripts/riff), a player for YouTube Music, SoundCloud
//! and local files.
//!
//! Riff answers other Riffs on the network ("Connect to a device") on port
//! 48321: the song, the exact position, whether it plays. We ask the same
//! question on this PC once a second (seen with 0.8.2). It takes no commands
//! there that we could use, so pausing and skipping stay in Riff.
//!
//! Unlike the YouTube Music apps it has a place in the outbox only while it
//! plays, and a little after: paused, it must not keep others from being read.

use crate::bridge::{Lease, Outbox, Source};
use crate::engine::Engine;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::Instant;

pub const BASE: &str = "127.0.0.1:48321";
const SLOT_ID: u64 = u64::MAX - 2;
const POLL: Duration = Duration::from_secs(1);
const RETRY: Duration = Duration::from_secs(4);
/// Paused for this long, it makes room.
const LINGER: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: String,
    pub link: String,
    pub duration_ms: i64,
    pub position_ms: i64,
    pub playing: bool,
}

/// Riff's answer; None when it has no song.
pub fn read(v: &Value, now_ms: i64) -> Option<Now> {
    let t = &v["track"];
    let s = |k: &str| t[k].as_str().unwrap_or("").trim().to_string();
    let web = |u: String| if u.starts_with("https://") { u } else { String::new() };
    let youtube = matches!(s("platform").as_str(), "ytmusic" | "youtube");
    // "Artist - Title" uploads, everywhere but on YouTube Music itself.
    let kind = if s("platform") == "ytmusic" { "" } else { "USER_GENERATED_CONTENT" };
    let (title, artist) = crate::ytmusic::split_title(&s("title"), &s("artist"), kind);
    if title.is_empty() {
        return None;
    }
    let id = s("videoId");
    let video = youtube && id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let uri = if video { format!("{}{id}", crate::ytmusic::URI) } else { crate::players::song_id("riff", "song", &artist, &title, &s("album")) };
    let ms = |x: &Value| x.as_f64().filter(|n| n.is_finite() && *n >= 0.0).map_or(0, |n| (n * 1000.0) as i64);
    let playing = v["isPlaying"] == true;
    let age = v["updatedAt"].as_i64().map_or(0, |at| (now_ms - at).clamp(0, 2000));
    let duration_ms = ms(&t["duration"]);
    let position = ms(&v["currentTime"]) + if playing { age } else { 0 };
    let art = [s("thumbnail"), s("cover")].map(web).into_iter().find(|a| !a.is_empty()).unwrap_or_default();
    Some(Now {
        uri, title, artist, album: s("album"), art, link: web(s("url")), duration_ms,
        position_ms: if duration_ms > 0 { position.min(duration_ms) } else { position },
        playing,
    })
}

impl Now {
    fn song(&self) -> [Value; 2] {
        [
            json!({"type": "track_change", "track_uri": self.uri, "artist": self.artist, "title": self.title, "album": self.album,
                   "album_art": self.art, "link": self.link, "duration_ms": self.duration_ms}),
            // None of its own that we could read: straight to LRCLIB (cached ones stay up).
            json!({"type": "lyrics", "track_uri": self.uri, "mode": "none", "source": "Riff"}),
        ]
    }
    fn position(&self) -> Value {
        json!({"type": "position", "position_ms": self.position_ms, "duration_ms": self.duration_ms, "is_playing": self.playing})
    }
}

fn enabled(e: &Engine) -> bool {
    e.config().is_some_and(|c| c.get_bool("preferences", "riff", false))
}

pub async fn ask(http: &reqwest::Client, base: &str) -> Option<Value> {
    let r = http.get(format!("http://{base}/riff-sync/state")).timeout(Duration::from_millis(1500)).send().await.ok()?;
    r.json::<Value>().await.ok().filter(|v| v["app"] == "riff")
}

/// Ask Riff while the setting is on. Publishes extras.riff = off | searching | connected.
pub async fn run(engine: Arc<Engine>, outbox: Outbox, base: String) {
    let http = reqwest::Client::builder().no_proxy().build().expect("http client");
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    let mut lease: Option<Lease> = None;
    let mut told: Option<String> = None;
    let mut status = "";
    let mut noted = false;
    let mut played = Instant::now();
    loop {
        let on = enabled(&engine);
        let answer = if on { ask(&http, &base).await } else { None };
        let new = match (on, &answer) {
            (false, _) => "off",
            (true, None) => "searching",
            (true, Some(_)) => "connected",
        };
        if new != status {
            status = new;
            engine.set_extra("riff", json!(status));
            if status != "off" {
                crate::log(&format!("Riff: {status}"));
            }
        }
        let now = answer.as_ref().and_then(|v| read(v, crate::state::now_ms()));
        if now.as_ref().is_some_and(|n| n.playing) {
            played = Instant::now();
        }
        match &now {
            Some(n) if n.playing || (lease.is_some() && played.elapsed() < LINGER) => {
                if lease.is_none() {
                    told = None;
                    lease = Some(Lease::take(&outbox, &engine, SLOT_ID, tx.clone(), Source::Riff).0);
                }
                let l = lease.as_ref().expect("taken above");
                if told.as_deref() != Some(n.uri.as_str()) {
                    told = Some(n.uri.clone());
                    n.song().iter().for_each(|m| l.feed(m));
                }
                l.feed(&n.position());
            }
            // Not playing (any more): say so, once, and make room.
            _ => {
                if let Some(l) = lease.take() {
                    l.feed(&json!({"type": "paused"}));
                }
            }
        }
        let until = Instant::now() + if on && answer.is_none() { RETRY } else { POLL };
        // Commands meanwhile; a player that is followed anew is asked at once.
        while let Ok(Some(cmd)) = tokio::time::timeout_at(until, rx.recv()).await {
            if cmd["type"] == "request_state" {
                told = None;
                break;
            }
            if !std::mem::replace(&mut noted, true) {
                crate::log("Riff can't be controlled from here: pause and skip in Riff itself");
            }
        }
    }
}

#[cfg(test)]
#[path = "riff_tests.rs"]
mod tests;
