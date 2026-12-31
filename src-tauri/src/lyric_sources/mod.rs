//! Where lyrics come from when the player has none of its own (everything but
//! Spotify with Spicetify), in three tiers:
//!
//! 1. LiMusic and Aeri on this computer: the lyrics they already found for the
//!    song, so the status shows exactly what the player shows.
//! 2. Lyrics timed to the singer, from many services, asked all at once. The
//!    first in the user's order that has timed lyrics wins.
//! 3. Plain text, only when no service has timed lyrics.
//!
//! Settings: `[lyric_sources] order` (ids, comma-separated) and `off` (the ones
//! switched off). Sources missing from `order` go where `ALL` has them.

pub mod apps;
pub mod online;
pub mod parse;

use crate::lyrics::Lyrics;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// The song to find lyrics for.
#[derive(Clone, Debug, Default)]
pub struct Query {
    pub title: String,
    /// Every artist, as the player names them.
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    /// Its YouTube video, when the player plays one.
    pub video_id: Option<String>,
}

impl Query {
    pub fn secs(&self) -> Option<f64> {
        (self.duration_ms > 0).then(|| self.duration_ms as f64 / 1000.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// A music app on this computer.
    App,
    /// A service with lyrics timed to the singer (plain text from it is kept for tier 3).
    Synced,
    /// A service with plain text only.
    Plain,
}

pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    pub tier: Tier,
    pub about: &'static str,
}

const fn src(id: &'static str, name: &'static str, tier: Tier, about: &'static str) -> Source {
    Source { id, name, tier, about }
}

/// Every source, in the order they are asked by default.
pub const ALL: &[Source] = &[
    src("limusic_app", "LiMusic on this PC", Tier::App, "The lyrics LiMusic already found for the song"),
    src("aeri_app", "Aeri on this PC", Tier::App, "The lyrics Aeri already found for the song"),
    src("limusic", "Limusic Lyrics", Tier::Synced, "LiMusic's own lyrics, filed by YouTube video"),
    src("unison", "Unison", Tier::Synced, "Better Lyrics' community lyrics, often word by word"),
    src("better_lyrics", "Better Lyrics", Tier::Synced, "Apple Music style lyrics through Better Lyrics"),
    src("lyricsplus", "LyricsPlus", Tier::Synced, "YouLy+'s lyrics servers"),
    src("lrc_red", "Lrc.Red", Tier::Synced, "30 million tracks, by release"),
    src("lrclib", "LRCLIB", Tier::Synced, "The open lyrics database"),
    src("youtube_music", "YouTube Music", Tier::Synced, "YouTube Music's own lyrics"),
    src("netease", "NetEase Cloud Music", Tier::Synced, "Huge catalogue, strong for Asian music"),
    src("qq_music", "QQ Music", Tier::Synced, "Chinese, Korean and Japanese music"),
    src("kugou", "KuGou", Tier::Synced, "Chinese catalogue with karaoke timing"),
    src("musixmatch", "Musixmatch", Tier::Synced, "The largest lyrics catalogue (often busy)"),
    src("apple_music", "Apple Music", Tier::Synced, "Apple Music's lyrics, through Paxsenix"),
    src("binilyrics", "BiniLyrics", Tier::Synced, "Community TTML lyrics"),
    src("letras", "Letras", Tier::Synced, "Strong for Portuguese and Spanish songs"),
    src("liriqo", "LiriQo", Tier::Synced, "Asks 11 services: Kuwo, Migu, PetitLyrics, Apple Music, Musixmatch and more"),
    src("megalobiz", "Megalobiz", Tier::Synced, "LRC files people made"),
    src("genius", "Genius", Tier::Plain, "Plain text only"),
    src("lyrics_ovh", "lyrics.ovh", Tier::Plain, "Plain text only"),
];

pub fn source(id: &str) -> Option<&'static Source> {
    ALL.iter().find(|s| s.id == id)
}

/// The sources in the user's order, and whether each is on.
pub fn order(config: Option<&crate::config::Config>) -> Vec<(&'static Source, bool)> {
    let raw = config.and_then(|c| c.get("lyric_sources", "order")).unwrap_or_default();
    let off = config.and_then(|c| c.get("lyric_sources", "off")).unwrap_or_default();
    let off: Vec<&str> = off.split(',').map(str::trim).collect();
    let mut out: Vec<&'static Source> = raw.split(',').filter_map(|id| source(id.trim())).collect();
    out.dedup_by_key(|s| s.id);
    // New sources go where they stand by default: after the one before them.
    for (i, s) in ALL.iter().enumerate() {
        if !out.iter().any(|o| o.id == s.id) {
            let at = ALL[..i].iter().rev().find_map(|prev| out.iter().position(|o| o.id == prev.id)).map_or(0, |p| p + 1);
            out.insert(at.min(out.len()), s);
        }
    }
    out.into_iter().map(|s| (s, !off.contains(&s.id))).collect()
}

/// What a search came to.
#[derive(Debug)]
pub enum Outcome {
    Found(Lyrics),
    /// Every source answered: none has lyrics for this song.
    NotFound,
    /// Some sources did not answer: worth asking again later.
    Failed(String),
}

/// How long the apps get to find lyrics for a song they play.
const APP_WAIT: Duration = Duration::from_secs(6);
const APP_POLL: Duration = Duration::from_millis(600);
/// How long one service gets.
const SOURCE_WAIT: Duration = Duration::from_secs(12);

type Fut = Pin<Box<dyn Future<Output = online::Answer> + Send>>;

fn ask(id: &str, c: Arc<online::Ctx>, q: Query) -> Option<Fut> {
    macro_rules! go {
        ($f:path) => {
            Some(Box::pin(async move { $f(&c, &q).await }))
        };
    }
    match id {
        "limusic" => go!(online::limusic_service),
        "unison" => go!(online::unison),
        "better_lyrics" => go!(online::better_lyrics),
        "lyricsplus" => go!(online::lyricsplus),
        "lrc_red" => go!(online::lrc_red),
        "lrclib" => go!(online::lrclib),
        "youtube_music" => go!(online::youtube_music),
        "netease" => go!(online::netease),
        "qq_music" => go!(online::qq_music),
        "kugou" => go!(online::kugou),
        "musixmatch" => go!(online::musixmatch),
        "apple_music" => go!(online::apple_music),
        "binilyrics" => go!(online::binilyrics),
        "letras" => go!(online::letras),
        "liriqo" => go!(online::liriqo),
        "megalobiz" => go!(online::megalobiz),
        "genius" => go!(online::genius),
        "lyrics_ovh" => go!(online::lyrics_ovh),
        _ => None,
    }
}

/// Is the song in LiMusic's queue, or does Aeri say it plays it? Only then are
/// the apps waited for.
pub struct Apps {
    pub limusic: Option<std::path::PathBuf>,
    pub aeri: Option<std::path::PathBuf>,
    /// When the song started, for Aeri's new files.
    pub since: SystemTime,
}

impl Apps {
    pub fn find() -> Self {
        Apps { limusic: apps::limusic_db(), aeri: apps::aeri_dir(), since: SystemTime::now() - Duration::from_secs(3) }
    }
}

/// The apps' lyrics, waiting a little for an app that is still looking. Synced
/// ones at once; plain ones only once the wait is over.
async fn from_apps(on: Vec<&'static str>, apps: Arc<Apps>, q: Query) -> Option<Lyrics> {
    let started = std::time::Instant::now();
    let mut plain = None;
    loop {
        let (a, q2) = (apps.clone(), q.clone());
        let on2 = on.clone();
        let found = tokio::task::spawn_blocking(move || {
            let mut out = vec![];
            for id in on2 {
                let l = match id {
                    "limusic_app" => a.limusic.as_deref().and_then(|db| apps::limusic(db, &q2)),
                    "aeri_app" => a.aeri.as_deref().and_then(|d| apps::aeri(d, &q2, a.since)),
                    _ => None,
                };
                out.extend(l);
            }
            out
        })
        .await
        .unwrap_or_default();
        if let Some(l) = found.iter().find(|l| l.mode == "synced") {
            return Some(l.clone());
        }
        if plain.is_none() {
            plain = found.into_iter().next();
        }
        if started.elapsed() + APP_POLL > APP_WAIT {
            return plain;
        }
        tokio::time::sleep(APP_POLL).await;
    }
}

/// Look for the song's lyrics in the sources that are on, in their order.
pub async fn find(ctx: Arc<online::Ctx>, plan: Vec<(&'static Source, bool)>, apps: Apps, q: Query) -> Outcome {
    let on: Vec<&'static Source> = plan.into_iter().filter(|(_, on)| *on).map(|(s, _)| s).collect();
    let app_ids: Vec<&'static str> = on.iter().filter(|s| s.tier == Tier::App).map(|s| s.id).collect();
    let apps = Arc::new(apps);
    // Waited for only when the song is one of theirs: in LiMusic's queue, or a YouTube
    // video (Aeri's songs are, through its remote or the lookup in winmedia.rs).
    let (a, q2) = (apps.clone(), q.clone());
    let relevant = tokio::task::spawn_blocking(move || {
        Apps {
            limusic: a.limusic.clone().filter(|db| apps::limusic_has(db, &q2)),
            aeri: a.aeri.clone().filter(|_| q2.video_id.is_some()),
            since: a.since,
        }
    })
    .await
    .ok();
    let apps = Arc::new(relevant.unwrap_or(Apps { limusic: None, aeri: None, since: apps.since }));
    let wait_apps = !app_ids.is_empty() && (apps.limusic.is_some() || apps.aeri.is_some());
    let app_task = wait_apps.then(|| tokio::spawn(from_apps(app_ids, apps.clone(), q.clone())));

    // Every timed source at once; their answers are taken in the user's order.
    let mut running = vec![];
    for s in on.iter().filter(|s| s.tier == Tier::Synced) {
        if let Some(f) = ask(s.id, ctx.clone(), q.clone()) {
            running.push((*s, tokio::spawn(async move { tokio::time::timeout(SOURCE_WAIT, f).await.unwrap_or_else(|_| Err("took too long".into())) })));
        }
    }
    let abort_all = |running: &[(&Source, tokio::task::JoinHandle<online::Answer>)]| running.iter().for_each(|(_, h)| h.abort());

    let mut plain: Vec<Lyrics> = vec![];
    if let Some(t) = app_task {
        if let Ok(Some(l)) = t.await {
            if l.mode == "synced" {
                crate::log(&format!("Lyrics: {} has them", l.source));
                abort_all(&running);
                return Outcome::Found(l);
            }
            plain.push(l);
        }
    }

    let mut failed = vec![];
    for (s, h) in &mut running {
        match h.await {
            Ok(Ok(Some(l))) if l.mode == "synced" => {
                crate::log(&format!("Lyrics: timed lyrics from {}", s.name));
                abort_all(&running);
                return Outcome::Found(l);
            }
            Ok(Ok(Some(l))) => plain.push(l),
            Ok(Ok(None)) => crate::log(&format!("Lyrics: {} has none", s.name)),
            Ok(Err(e)) => {
                crate::log(&format!("Lyrics: {} failed: {e}", s.name));
                failed.push(s.name);
            }
            Err(_) => failed.push(s.name),
        }
    }

    // Tier 3: plain text, from a timed source that had only that, then the plain ones.
    if let Some(l) = plain.into_iter().next() {
        crate::log(&format!("Lyrics: only plain text, from {}", l.source));
        return Outcome::Found(l);
    }
    for s in on.iter().filter(|s| s.tier == Tier::Plain) {
        let Some(f) = ask(s.id, ctx.clone(), q.clone()) else { continue };
        match tokio::time::timeout(SOURCE_WAIT, f).await {
            Ok(Ok(Some(l))) => {
                crate::log(&format!("Lyrics: only plain text, from {}", s.name));
                return Outcome::Found(l);
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => {
                crate::log(&format!("Lyrics: {} failed: {e}", s.name));
                failed.push(s.name);
            }
            Err(_) => failed.push(s.name),
        }
    }
    let asked = on.iter().filter(|s| s.tier != Tier::App).count();
    if !failed.is_empty() && failed.len() * 2 >= asked {
        Outcome::Failed(format!("{} of {asked} sources did not answer", failed.len()))
    } else {
        Outcome::NotFound
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_can_be_asked() {
        let c = Arc::new(online::Ctx { http: online::client(), ua: "t".into(), client_id: "t".into(), lrclib_url: String::new(), lrclib_backoff: Duration::ZERO });
        for s in ALL.iter().filter(|s| s.tier != Tier::App) {
            assert!(ask(s.id, c.clone(), Query::default()).is_some(), "{}", s.id);
        }
    }

    #[test]
    fn the_users_order_and_new_sources() {
        let dir = std::env::temp_dir().join(format!("statusify-ls-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = crate::config::Config::open(&dir);
        c.set("lyric_sources", "order", "netease,lrclib,limusic_app");
        c.set("lyric_sources", "off", "lrclib");
        let o = order(Some(&c));
        assert_eq!(o.len(), ALL.len());
        let at = |id: &str| o.iter().position(|(s, _)| s.id == id).unwrap();
        assert!(at("netease") < at("lrclib") && at("lrclib") < at("limusic_app"), "the saved order holds");
        assert!(!o[at("lrclib")].1 && o[at("netease")].1);
        // A source missing from the saved order goes after the one before it by default.
        assert_eq!(at("aeri_app"), at("limusic_app") + 1);
        assert_eq!(at("qq_music"), at("netease") + 1);
        assert!(order(None).iter().all(|(_, on)| *on));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
