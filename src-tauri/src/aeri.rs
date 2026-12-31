//! YouTube Music through Aeri (github.com/grapedjuice/aeri) and its remote for
//! a Stream Deck: a WebSocket on 127.0.0.1:26540, turned on in Aeri under
//! Settings → Stream Deck. No token and no question to answer.
//!
//! Seen with 0.5.x: the whole player state arrives as one JSON frame on
//! connect and whenever it changes. The position is whole seconds (rounded
//! down) and goes out the moment it ticks over while Aeri's window is open,
//! up to a second later while it is hidden. So `Translator` keeps the time on
//! our own clock, as for Pear Desktop, with a window of (0, 1000) ms.
//!
//! Without the remote Aeri is still read, like LiMusic, through the system's
//! media controls (players.rs); this adds likes, volume and the video id.

use super::*;

pub const BASE: &str = "127.0.0.1:26540";
const SLOT_ID: u64 = u64::MAX - 3;
/// "N" arrives between N.0 and N.99 s; the window is usually open, so early.
const LAG: (f64, f64) = (0.0, 1000.0);
const GUESS: f64 = 60.0;

/// What Aeri sends, as far as we use it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: String,
    pub playing: bool,
    pub liked: bool,
    /// "OFF" | "ALL" | "ONE", as Pear Desktop spells it.
    pub repeat: String,
    pub shuffle: bool,
    /// 0..1
    pub volume: f64,
    pub position: f64,
    pub duration: f64,
}

impl Snap {
    pub fn from(v: &Value) -> Option<Snap> {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let f = |k: &str| v.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x >= 0.0).unwrap_or(0.0);
        let b = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
        if !v.is_object() || v.get("title").is_none() {
            return None; // a reply to a command, not the state
        }
        Some(Snap {
            id: s("id"),
            title: s("title"),
            artist: s("artist"),
            album: s("album"),
            cover: s("cover_url"),
            playing: b("playing"),
            liked: b("liked"),
            repeat: s("repeat").to_uppercase(),
            shuffle: b("shuffle"),
            volume: v.get("volume").and_then(|x| x.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0),
            position: f("position"),
            duration: f("duration"),
        })
    }
}

/// Turns Aeri's frames into Pear Desktop's messages for `Translator`.
pub struct State {
    pub t: Translator,
    last: Option<Snap>,
}

impl State {
    pub fn new(now: Instant) -> Self {
        State { t: Translator::with_lag(now, LAG, GUESS), last: None }
    }

    pub fn on_frame(&mut self, v: &Value, now: Instant) -> Vec<Value> {
        let Some(s) = Snap::from(v) else { return vec![] };
        let prev = self.last.replace(s.clone()).unwrap_or_default();
        let mut out = vec![];
        if (s.volume, s.shuffle, &s.repeat) != (prev.volume, prev.shuffle, &prev.repeat) || self.t.liked != s.liked {
            self.t.liked = s.liked;
            out.extend(self.t.on_message(&json!({"volume": s.volume * 100.0, "shuffle": s.shuffle, "repeat": s.repeat}), now));
        }
        if s.id.is_empty() || s.title.is_empty() {
            if prev.playing && !prev.id.is_empty() {
                out.extend(self.t.on_message(&json!({"type": "PLAYER_STATE_CHANGED", "isPlaying": false}), now));
            }
            return out;
        }
        if s.id != prev.id {
            let song = json!({"videoId": s.id, "title": s.title, "artist": s.artist, "album": s.album, "imageSrc": s.cover,
                              "songDuration": s.duration, "isPaused": !s.playing});
            out.extend(self.t.on_message(&json!({"type": "VIDEO_CHANGED", "song": song, "isPlaying": s.playing, "position": s.position}), now));
            return out;
        }
        if s.album != prev.album || s.cover != prev.cover || s.duration != prev.duration {
            // Learned after the song started: the same song again fills it in.
            let song = json!({"videoId": s.id, "title": s.title, "artist": s.artist, "album": s.album, "imageSrc": s.cover, "songDuration": s.duration});
            out.extend(self.t.on_message(&json!({"type": "PLAYER_INFO", "song": song}), now));
        }
        if s.playing != prev.playing {
            out.extend(self.t.on_message(&json!({"type": "PLAYER_STATE_CHANGED", "isPlaying": s.playing, "position": s.position}), now));
        } else if s.position != prev.position {
            out.extend(self.t.on_message(&json!({"type": "POSITION_CHANGED", "position": s.position}), now));
        }
        out
    }

    /// Aeri's command for one of the app's, as a JSON frame.
    pub fn command(&self, m: &Value, engine: &Engine) -> Option<Value> {
        let seek = |ms: i64| json!({"cmd": "seek", "value": ms.max(0) as f64 / 1000.0});
        let playing = self.t.is_playing();
        Some(match m.get("type")?.as_str()? {
            "skip_track" => json!({"cmd": "next"}),
            "seek" => seek(m.get("position_ms")?.as_i64()?),
            "volume" => json!({"cmd": "set_volume", "value": m.get("value")?.as_f64()?.clamp(0.0, 1.0)}),
            "player" => match m.get("action")?.as_str()? {
                "next" => json!({"cmd": "next"}),
                "prev" => json!({"cmd": "prev"}),
                // Aeri only toggles: only when it would change something.
                "play" if playing => return None,
                "pause" if !playing => return None,
                "shuffle" => json!({"cmd": "shuffle"}),
                "repeat" => json!({"cmd": "repeat"}),
                "like" => json!({"cmd": "like"}),
                _ => json!({"cmd": "toggle"}),
            },
            "skip_instrumental" => {
                let s = engine.snapshot();
                let pos = s.estimated_position(crate::state::now_ms());
                seek(s.lyrics.synced.iter().find(|l| l.start_ms > pos + 500)?.start_ms)
            }
            _ => return None,
        })
    }
}

/// Keep a connection to Aeri while the setting is on.
pub async fn run(engine: Arc<Engine>, outbox: Outbox, base: String, board: Arc<Board>) {
    loop {
        if !enabled(&engine) {
            board.set(App::Aeri, "off", "");
            tokio::time::sleep(Duration::from_millis(700)).await;
            continue;
        }
        // Nothing listens: the common case, checked without a request.
        if tokio::time::timeout(Duration::from_secs(2), tokio::net::TcpStream::connect(&base)).await.is_ok_and(|r| r.is_ok()) {
            if let Ok(Ok((ws, _))) = tokio::time::timeout(Duration::from_secs(5), tokio_tungstenite::connect_async(format!("ws://{base}"))).await {
                board.set(App::Aeri, "connected", "");
                session(ws, &engine, &outbox).await;
            }
        }
        if enabled(&engine) {
            board.set(App::Aeri, "searching", "");
            tokio::time::sleep(RETRY).await;
        }
    }
}

async fn session(mut ws: Ws, engine: &Arc<Engine>, outbox: &Outbox) {
    use futures_util::SinkExt;
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    let (lease, _) = Lease::take(outbox, engine, SLOT_ID, tx, Source::YtMusic);
    let mut st = State::new(Instant::now());
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    loop {
        let out = tokio::select! {
            m = ws.next() => {
                let Some(Ok(m)) = m else { break };
                let Message::Text(text) = m else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                st.on_frame(&v, Instant::now())
            }
            cmd = rx.recv() => {
                let Some(cmd) = cmd else { break };
                if cmd["type"] == "request_state" {
                    st.t.state(Instant::now())
                } else {
                    if let Some(c) = st.command(&cmd, engine) {
                        if ws.send(Message::text(c.to_string())).await.is_err() {
                            crate::log("YouTube Music (aeri): a command failed");
                            break;
                        }
                    }
                    vec![]
                }
            }
            _ = tick.tick() => {
                if !enabled(engine) {
                    break;
                }
                st.t.tick(Instant::now())
            }
        };
        for v in out {
            lease.feed(&v);
        }
    }
}

#[cfg(test)]
#[path = "aeri_tests.rs"]
mod tests;
