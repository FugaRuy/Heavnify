//! A real player on this PC, through the whole reader: what
//! .github/workflows/players.yml runs, on Windows and Linux.
//!
//!   STATUSIFY_EXPECT="Title|Artist" cargo test --lib live_player -- --ignored --nocapture
//!
//! STATUSIFY_MODE: the "Without Spicetify" setting (default: any).
//! STATUSIFY_PAUSE=1: also press pause, and see it pause.

use crate::bridge::Outbox;
use crate::config::Config;
use crate::engine::Engine;
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

async fn until(what: &str, secs: u64, f: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    while !f() {
        assert!(Instant::now() < end, "never: {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a player that plays"]
async fn live_player() {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("statusify-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = Arc::new(Config::open(&dir));
    let mode = var("STATUSIFY_MODE");
    config.set("preferences", "mpris", if mode.is_empty() { "any" } else { &mode });
    config.set("preferences", "lrclib_fallback", "false");
    let engine = Engine::new(None, |_| {});
    engine.set_config(config.clone());
    let out = Outbox::default();
    #[cfg(windows)]
    tokio::spawn(crate::winmedia::run(engine.clone(), out.clone(), config));
    #[cfg(target_os = "linux")]
    tokio::spawn(crate::mpris::run(engine.clone(), out.clone(), config));

    until("a song", 30, || engine.snapshot().track.is_some() && engine.snapshot().is_playing).await;
    let s = engine.snapshot();
    let t = s.track.clone().unwrap();
    println!("player   {}", s.extras.get("mpris").cloned().unwrap_or_default());
    println!("song     {t:?}, {} ms", s.duration_ms);
    if let Some((title, artist)) = var("STATUSIFY_EXPECT").split_once('|') {
        assert_eq!((t.title.as_str(), t.artist.as_str()), (title, artist));
    }
    assert!(s.duration_ms > 0);

    let at = || engine.snapshot().estimated_position(crate::state::now_ms());
    let (t0, p0) = (Instant::now(), at());
    tokio::time::sleep(Duration::from_secs(6)).await;
    let (real, moved) = (t0.elapsed().as_millis() as i64, at() - p0);
    println!("position {p0} ms, then {moved} ms further in {real} ms");
    assert!((real - moved).abs() < 400);

    if var("STATUSIFY_PAUSE") == "1" {
        out.send(json!({"type": "player", "action": "pause"}));
        until("paused", 8, || !engine.snapshot().is_playing).await;
        // Riff takes a second command within 350 ms for a double press.
        tokio::time::sleep(Duration::from_secs(1)).await;
        out.send(json!({"type": "player", "action": "play"}));
        until("playing again", 8, || engine.snapshot().is_playing).await;
        println!("pause and play work");
    }
}
