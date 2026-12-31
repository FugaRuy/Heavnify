//! Windows' media controls (Windows): what is playing, read from the panel
//! that also answers the media keys (GlobalSystemMediaTransportControls).
//!
//! The stand-in for the Spicetify bridge, as mpris.rs is on Linux: it reads
//! Spotify without Spicetify, Spotifast, LiMusic and Aeri (with "Use YouTube
//! Music" on), and with "Any music player" whatever
//! else shows up there (Apple Music, TIDAL, ...). Lyrics come from the cache
//! and LRCLIB. It steps back the moment a bridge connects.
//!
//! A player reports its position now and then, with the time it did so; in
//! between `Clock` counts on. Some never report one: then the song is timed
//! from the moment it appeared. Windows hands out no web address for a cover,
//! so cover.rs looks one up.
//!
//! Only `sys` touches Windows; the rest is tested on every system.

use crate::players::{is_spotify, song_id, Mode};
use std::time::Instant;

/// Never a music player: a video in a browser is not a song. ("308046b0af4a39cb"
/// is how Firefox calls itself.)
const NOT_MUSIC: &[&str] = &[
    "chrome", "msedge", "firefox", "308046b0af4a39cb", "brave", "opera", "vivaldi", "zen", "librewolf", "floorp", "waterfox", "thorium", "arc",
    "thebrowsercompany", "microsoft.zunevideo", "discord",
];

/// One player as Windows reports it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raw {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    /// When the position was reported (epoch ms); 0 = never.
    pub updated_ms: i64,
    pub can_seek: bool,
    pub shuffle: Option<bool>,
    /// 0 off, 1 the context, 2 the track: the bridge's numbering.
    pub repeat: Option<u8>,
}

/// "Spotify.exe" -> "spotify", "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App" -> "appleinc.applemusicwin".
pub fn app_key(app: &str) -> String {
    let file = app.rsplit(['\\', '/']).next().unwrap_or(app).to_ascii_lowercase();
    let file = file.split('!').next().unwrap_or("");
    let stem = file.strip_suffix(".exe").unwrap_or(file);
    // A store app: name_publisher.
    let name = match stem.rsplit_once('_') {
        Some((name, id)) if id.len() == 13 => name,
        _ => stem,
    };
    if name.starts_with("spotifyab.") { "spotify".into() } else { name.into() }
}

/// The player's name for the page.
pub fn app_name(app: &str) -> String {
    let key = app_key(app);
    if let Some(name) = crate::players::ytmusic_app_name(&key) {
        return name.into();
    }
    for (part, name) in [("applemusic", "Apple Music"), ("tidal", "TIDAL"), ("zunemusic", "Media Player"), ("amazonmusic", "Amazon Music")] {
        if key.contains(part) {
            return name.into();
        }
    }
    let last = key.rsplit('.').next().unwrap_or(&key);
    let mut c = last.chars();
    c.next().map_or_else(|| "a player".into(), |f| f.to_uppercase().chain(c).collect())
}

#[cfg(test)]
pub fn allowed(app: &str, mode: Mode) -> bool {
    allowed_with(app, mode, false)
}

/// `ytmusic`: "Use YouTube Music" is on, which lets LiMusic and Aeri in.
pub fn allowed_with(app: &str, mode: Mode, ytmusic: bool) -> bool {
    crate::players::wanted(&app_key(app), mode, NOT_MUSIC, ytmusic)
}

/// Tidy what a player reports; None when there is no song in it.
pub fn clean(mut r: Raw) -> Option<Raw> {
    for t in [&mut r.title, &mut r.artist, &mut r.album] {
        *t = t.trim().to_string();
    }
    let key = app_key(&r.app);
    // Apple Music puts "Artist — Album" in the artist field.
    if key.contains("applemusic") {
        if let Some((artist, album)) = r.artist.clone().split_once(" — ") {
            r.artist = artist.trim().into();
            if r.album.is_empty() {
                r.album = album.trim().into();
            }
        }
    }
    let ad = is_spotify(&key) && (r.artist.is_empty() || (r.album.is_empty() && matches!(r.title.as_str(), "Advertisement" | "Spotify")));
    (!r.title.is_empty() && !ad).then_some(r)
}

/// Which player to follow: one that plays before one that does not, the one
/// already followed before a newcomer, a Spotify client before the rest.
pub fn pick(players: &[Raw], following: Option<&str>) -> Option<usize> {
    let rank = |r: &Raw| (r.playing, Some(r.app.as_str()) == following, is_spotify(&app_key(&r.app)));
    (0..players.len()).max_by_key(|&i| (rank(&players[i]), std::cmp::Reverse(i)))
}

pub fn uri(r: &Raw) -> String {
    song_id("media", &app_key(&r.app), &r.artist, &r.title, &r.album)
}

/// A report this old says nothing about now.
const STALE_MS: i64 = 20 * 60_000;
/// Closer than this the clock is left alone, so the lyrics do not jitter.
const JITTER_MS: f64 = 150.0;

/// Where the song is, between reports.
pub struct Clock {
    song: String,
    playing: bool,
    anchor: (f64, Instant),
    /// The last report taken in: (position, when).
    seen: (i64, i64),
}

impl Clock {
    pub fn new(now: Instant) -> Self {
        Clock { song: String::new(), playing: false, anchor: (0.0, now), seen: (0, 0) }
    }

    fn at(&self, now: Instant) -> f64 {
        self.anchor.0 + if self.playing { now.saturating_duration_since(self.anchor.1).as_secs_f64() * 1000.0 } else { 0.0 }
    }

    /// Take in what a player reports for `song`; the position now (ms).
    pub fn read(&mut self, song: &str, r: &Raw, now: Instant, now_ms: i64) -> i64 {
        let new = self.song != song;
        if new {
            self.song = song.into();
            // The position still standing there is the last song's.
            self.anchor = (0.0, now);
        } else if self.playing != r.playing {
            self.anchor = (self.at(now), now);
        }
        self.playing = r.playing;
        let report = (r.position_ms, r.updated_ms);
        if r.updated_ms > 0 && report != self.seen {
            self.seen = report;
            let age = now_ms - r.updated_ms;
            let run = if r.playing && (0..STALE_MS).contains(&age) { age } else { 0 };
            let p = (r.position_ms + run) as f64;
            // Past the end: a leftover from before.
            if (r.duration_ms <= 0 || p <= r.duration_ms as f64 + 2000.0) && (new || (p - self.at(now)).abs() > JITTER_MS) {
                self.anchor = (p, now);
            }
        }
        let p = self.at(now).max(0.0) as i64;
        if r.duration_ms > 0 { p.min(r.duration_ms) } else { p }
    }
}

#[cfg(windows)]
pub use run::run;

#[cfg(windows)]
mod run {
    use super::*;
    use crate::bridge::Outbox;
    use crate::config::Config;
    use crate::engine::Engine;
    use crate::lyrics::same_artists;
    use crate::players::mode_from;
    use serde_json::{json, Value};
    use std::sync::{mpsc as std_mpsc, Arc};
    use std::time::Duration;
    use tokio::sync::{mpsc, watch};

    /// As on Linux: a Spotify that is still starting, or a bridge that
    /// reconnects, gets this long before the stand-in takes over.
    const GRACE: Duration = Duration::from_secs(6);

    struct Following {
        app: String,
        uri: String,
        state: Value,
        extra: Value,
        last: (i64, i64),
    }

    /// The song the bridge played last keeps its Spotify id, and with it its
    /// saved lyrics, when this takes over in the middle of it.
    fn known_uri(engine: &Engine, r: &Raw) -> Option<(String, String)> {
        let t = engine.snapshot().track?;
        let same = t.uri.starts_with("spotify:track:") && t.title.eq_ignore_ascii_case(&r.title);
        (same && (same_artists(&t.artist, &r.artist) || same_artists(&r.artist, &t.artist))).then_some((t.uri, t.album_art))
    }

    /// Run for the life of the app.
    pub async fn run(engine: Arc<Engine>, outbox: Outbox, config: Arc<Config>) {
        let (raw_tx, mut raws) = watch::channel(None::<Vec<Raw>>);
        let (ask, asked) = std_mpsc::channel::<super::sys::Ask>();
        if std::thread::Builder::new().name("media-controls".into()).spawn(move || super::sys::serve(asked, raw_tx)).is_err() {
            return;
        }
        let (cmd_tx, mut cmds) = mpsc::unbounded_channel::<Value>();
        let http = crate::lrclib::client();
        let mut clock = Clock::new(Instant::now());
        let mut following: Option<Following> = None;
        let mut bridge_seen = Instant::now();
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        loop {
            tokio::select! {
                _ = tick.tick() => {}
                Some(cmd) = cmds.recv() => {
                    if let Some(f) = &following {
                        let _ = ask.send(super::sys::Ask::Do(f.app.clone(), command(&cmd, &engine)));
                    }
                    continue;
                }
            }
            let mode = mode_from(config.get("preferences", "mpris").as_deref());
            let yt = crate::players::ytmusic_on(&config);
            let bridge = engine.snapshot().bridge_connected;
            if bridge {
                bridge_seen = Instant::now();
            }
            let wanted = !bridge && (mode != Mode::Off || yt) && (following.is_some() || bridge_seen.elapsed() >= GRACE);
            let mut found = None;
            if wanted {
                raws.borrow_and_update();
                let _ = ask.send(super::sys::Ask::Read);
                if !matches!(tokio::time::timeout(Duration::from_secs(3), raws.changed()).await, Ok(Ok(()))) {
                    continue;
                }
                let mut players: Vec<Raw> = raws.borrow_and_update().clone().unwrap_or_default().into_iter().filter(|r| allowed_with(&r.app, mode, yt)).filter_map(clean).collect();
                found = pick(&players, following.as_ref().map(|f| f.app.as_str())).map(|i| players.swap_remove(i));
                // It may have connected while the players were being asked.
                if engine.snapshot().bridge_connected {
                    continue;
                }
            }
            let Some(r) = found else {
                if let Some(f) = following.take() {
                    outbox.set_stand_in(None);
                    engine.set_extra("mpris", Value::Null);
                    crate::log(&format!("Media controls  ·  no longer following {}", app_name(&f.app)));
                    if !bridge {
                        engine.handle(&json!({"type": "position", "position_ms": f.last.0, "duration_ms": f.last.1, "is_playing": false}));
                    }
                }
                continue;
            };
            if following.as_ref().is_none_or(|f| f.app != r.app) {
                crate::log(&format!("Media controls  ·  following {} (no Spicetify bridge: lyrics come from the cache and LRCLIB)", app_name(&r.app)));
                outbox.set_stand_in(Some(cmd_tx.clone()));
                following = Some(Following { app: r.app.clone(), uri: String::new(), state: Value::Null, extra: Value::Null, last: (0, 0) });
            }
            let song = uri(&r);
            let mut position = clock.read(&song, &r, Instant::now(), crate::state::now_ms());
            let f = following.as_mut().expect("set above");
            if f.uri != song {
                f.uri = song.clone();
                // LiMusic and Aeri: the song as YouTube Music has it, with its cover and a link.
                let yt = if crate::players::is_ytmusic_app(&app_key(&r.app)) && known_uri(&engine, &r).is_none() {
                    crate::ytm_search::find(&http, crate::ytm_search::URL, &r.artist, &r.title).await
                } else {
                    None
                };
                let album = match &yt {
                    Some(f) if r.album.is_empty() => f.album.clone(),
                    _ => r.album.clone(),
                };
                let (id, art) = match (known_uri(&engine, &r), yt) {
                    (Some(known), _) => known,
                    (None, Some(f)) => (format!("{}{}", crate::ytmusic::URI, f.video_id), f.art),
                    (None, None) => (song.clone(), crate::cover::find(&http, crate::cover::URL, &r.artist, &r.title).await.unwrap_or_default()),
                };
                // Players that name every artist do it in one text.
                let main = r.artist.split(", ").next().unwrap_or("").to_string();
                engine.handle(&json!({"type": "track_change", "track_uri": id, "artist": main, "artists": r.artist, "title": r.title,
                    "album": album, "album_art": art, "duration_ms": r.duration_ms}));
                if engine.snapshot().lyrics.is_none() {
                    engine.fetch_lrclib(id);
                }
                // The cover took a moment.
                position = clock.read(&song, &r, Instant::now(), crate::state::now_ms());
            }
            f.last = (position, r.duration_ms);
            engine.handle(&json!({"type": "position", "position_ms": position, "duration_ms": r.duration_ms, "is_playing": r.playing}));
            let state = json!({"type": "player_state", "volume": null, "shuffle": r.shuffle, "repeat": r.repeat, "liked": false});
            if f.state != state {
                f.state = state.clone();
                engine.handle(&state);
            }
            let extra = json!({"player": app_name(&r.app), "name": app_key(&r.app), "can_seek": r.can_seek, "can_control": true});
            if f.extra != extra {
                f.extra = extra.clone();
                engine.set_extra("mpris", extra);
            }
        }
    }

    /// The app's command, as `sys` takes it.
    fn command(cmd: &Value, engine: &Engine) -> super::sys::Do {
        use super::sys::Do;
        match cmd["type"].as_str().unwrap_or("") {
            "skip_track" => Do::Next,
            "player" => match cmd["action"].as_str().unwrap_or("toggle") {
                "next" => Do::Next,
                "prev" => Do::Previous,
                "play" => Do::Play,
                "pause" => Do::Pause,
                "shuffle" => Do::Shuffle,
                "repeat" => Do::Repeat,
                "toggle" => Do::Toggle,
                _ => Do::Nothing,
            },
            "seek" => Do::Seek(cmd["position_ms"].as_f64().unwrap_or(0.0) as i64),
            "skip_instrumental" => {
                let snap = engine.snapshot();
                let now = snap.estimated_position(crate::state::now_ms());
                snap.lyrics.synced.iter().map(|l| l.start_ms).find(|s| *s > now + 500).map_or(Do::Nothing, Do::Seek)
            }
            // The volume, likes and the queue are the bridge's.
            _ => Do::Nothing,
        }
    }
}

/// The part that talks to Windows, on a thread of its own: its answers are
/// waited for.
#[cfg(windows)]
pub mod sys {
    use super::Raw;
    use std::sync::mpsc::Receiver;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Media::MediaPlaybackAutoRepeatMode as Repeat;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Do {
        Nothing,
        Play,
        Pause,
        Toggle,
        Next,
        Previous,
        Shuffle,
        Repeat,
        Seek(i64),
    }

    pub enum Ask {
        Read,
        Do(String, Do),
    }

    /// Windows counts in 100 ns, dates from 1601.
    const TICKS_PER_MS: i64 = 10_000;
    const EPOCH_1601_MS: i64 = 11_644_473_600_000;

    pub fn manager() -> windows::core::Result<Manager> {
        // SAFETY: sets up WinRT for this thread; asking twice is harmless.
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        Manager::RequestAsync()?.join()
    }

    fn read_one(s: &Session) -> windows::core::Result<Raw> {
        let info = s.GetPlaybackInfo()?;
        let song = s.TryGetMediaPropertiesAsync()?.join()?;
        let line = s.GetTimelineProperties()?;
        let ms = |t: windows::Foundation::TimeSpan| t.Duration / TICKS_PER_MS;
        let start = ms(line.StartTime()?);
        let updated = line.LastUpdatedTime()?.UniversalTime / TICKS_PER_MS - EPOCH_1601_MS;
        let (end, position) = (ms(line.EndTime()?), ms(line.Position()?));
        Ok(Raw {
            app: s.SourceAppUserModelId()?.to_string(),
            title: song.Title()?.to_string(),
            artist: [song.Artist()?.to_string(), song.AlbumArtist()?.to_string()].into_iter().find(|a| !a.trim().is_empty()).unwrap_or_default(),
            album: song.AlbumTitle()?.to_string(),
            playing: info.PlaybackStatus()? == Status::Playing,
            position_ms: (position - start).max(0),
            duration_ms: (end - start).max(0),
            // Without a length there is no timeline, only zeros.
            updated_ms: if end > start { updated.max(0) } else { 0 },
            can_seek: info.Controls().and_then(|c| c.IsPlaybackPositionEnabled()).unwrap_or(false),
            shuffle: info.IsShuffleActive().and_then(|v| v.Value()).ok(),
            repeat: info.AutoRepeatMode().and_then(|v| v.Value()).ok().map(|r| match r {
                Repeat::Track => 2,
                Repeat::List => 1,
                _ => 0,
            }),
        })
    }

    pub fn read(m: &Manager) -> windows::core::Result<Vec<Raw>> {
        // One that closes while it is asked is left out.
        Ok(m.GetSessions()?.into_iter().filter_map(|s| read_one(&s).ok()).collect())
    }

    pub fn act(m: &Manager, app: &str, what: Do) -> windows::core::Result<bool> {
        let Some(s) = m.GetSessions()?.into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|a| a == app)) else { return Ok(false) };
        match what {
            Do::Nothing => return Ok(true),
            Do::Play => s.TryPlayAsync()?,
            Do::Pause => s.TryPauseAsync()?,
            Do::Toggle => s.TryTogglePlayPauseAsync()?,
            Do::Next => s.TrySkipNextAsync()?,
            Do::Previous => s.TrySkipPreviousAsync()?,
            Do::Seek(ms) => s.TryChangePlaybackPositionAsync(ms.max(0) * TICKS_PER_MS)?,
            Do::Shuffle => s.TryChangeShuffleActiveAsync(!s.GetPlaybackInfo()?.IsShuffleActive()?.Value()?)?,
            Do::Repeat => s.TryChangeAutoRepeatModeAsync(match s.GetPlaybackInfo()?.AutoRepeatMode()?.Value()? {
                Repeat::None => Repeat::List,
                Repeat::List => Repeat::Track,
                _ => Repeat::None,
            })?,
        }
        .join()
    }

    pub fn serve(asked: Receiver<Ask>, out: tokio::sync::watch::Sender<Option<Vec<Raw>>>) {
        let mut m: Option<Manager> = None;
        let mut said = false;
        while let Ok(ask) = asked.recv() {
            if m.is_none() {
                m = manager()
                    .map_err(|e| {
                        if !std::mem::replace(&mut said, true) {
                            crate::log(&format!("Media controls  ·  Windows won't share them: {e}"));
                        }
                    })
                    .ok();
            }
            let Some(mgr) = &m else {
                // Asked again with the next question, not in a hurry.
                std::thread::sleep(std::time::Duration::from_secs(5));
                let _ = out.send(None);
                continue;
            };
            match ask {
                Ask::Read => {
                    let players = read(mgr);
                    if players.is_err() {
                        m = None;
                    }
                    let _ = out.send(players.ok());
                }
                Ask::Do(app, what) => match act(mgr, &app, what) {
                    Ok(true) => {}
                    Ok(false) => crate::log(&format!("Media controls  ·  the player did not take it: {what:?}")),
                    Err(e) => crate::log(&format!("Media controls  ·  {what:?} failed: {e}")),
                },
            }
        }
    }
}

#[cfg(test)]
#[path = "winmedia_tests.rs"]
mod tests;
