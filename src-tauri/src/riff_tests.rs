use super::*;
use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn state(platform: &str, title: &str, artist: &str, id: &str, playing: bool) -> Value {
    json!({"app": "riff", "platform": "desktop", "currentTime": 61.5, "isPlaying": playing, "updatedAt": 1_000_000, "queue": [], "queueIndex": 0,
        "track": {"id": id, "videoId": id, "title": title, "artist": artist, "album": "", "duration": 200.4, "url": "https://soundcloud.com/a/b",
                  "thumbnail": "/api/image-proxy?u=x", "cover": "https://i1.sndcdn.com/x.jpg", "platform": platform}})
}

#[test]
fn a_song_is_read_with_its_exact_position() {
    let n = read(&state("ytmusic", "Take My Breath", "The Weeknd", "dQw4w9WgXcQ", true), 1_000_250).unwrap();
    assert_eq!(n.uri, "ytmusic:track:dQw4w9WgXcQ", "the YouTube Music apps' id, so saved lyrics are shared");
    assert_eq!((n.position_ms, n.duration_ms), (61_750, 200_400));
    assert_eq!(n.art, "https://i1.sndcdn.com/x.jpg", "an address inside Riff is no use to Discord");
    let paused = read(&state("ytmusic", "T", "A", "dQw4w9WgXcQ", false), 1_900_000).unwrap();
    assert_eq!((paused.position_ms, paused.playing), (61_500, false));
}

#[test]
fn uploads_named_artist_title_are_split() {
    let n = read(&state("soundcloud", "Some Band - Some Song", "uploader99", "sc123", true), 0).unwrap();
    assert_eq!((n.artist.as_str(), n.title.as_str()), ("Some Band", "Some Song"));
    assert!(n.uri.starts_with("riff:song:"));
    let song = read(&state("ytmusic", "Intro - Live", "Band", "dQw4w9WgXcQ", true), 0).unwrap();
    assert_eq!(song.title, "Intro - Live");
}

#[test]
fn no_song_is_none() {
    assert!(read(&json!({"app": "riff", "track": null, "isPlaying": false}), 0).is_none());
    assert!(read(&json!({}), 0).is_none());
}

/// A Riff that answers with whatever is in the box.
async fn fake(answer: Arc<Mutex<Value>>) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = l.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let _ = s.read(&mut [0; 4096]).await;
            let body = answer.lock().unwrap().to_string();
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
        }
    });
    base
}

async fn until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..200 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never: {what}");
}

fn with_config(on: bool) -> (Arc<Engine>, Arc<crate::config::Config>) {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("statusify-riff-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let c = Arc::new(crate::config::Config::open(&dir));
    c.set("preferences", "riff", if on { "true" } else { "false" });
    c.set("preferences", "lrclib_fallback", "false");
    let e = Engine::new(None, |_| {});
    e.set_config(c.clone());
    (e, c)
}

#[tokio::test]
async fn riff_is_followed_while_it_plays_and_let_go_when_switched_off() {
    let answer = Arc::new(Mutex::new(state("ytmusic", "One", "Band", "aaaaaaaaaaa", false)));
    let base = fake(answer.clone()).await;
    let (e, c) = with_config(true);
    let out = Outbox::default();
    tokio::spawn(run(e.clone(), out.clone(), base));
    until("connected", || e.snapshot().extras.get("riff") == Some(&json!("connected"))).await;
    assert!(!e.snapshot().bridge_connected, "paused, it leaves room for others");
    *answer.lock().unwrap() = state("ytmusic", "One", "Band", "aaaaaaaaaaa", true);
    until("song one", || e.snapshot().track.is_some_and(|t| t.title == "One") && e.snapshot().is_playing).await;
    assert_eq!(out.source(), Some(Source::Riff));
    let p = e.snapshot().position_ms;
    assert!((61_500..=63_500).contains(&p), "{p}");
    *answer.lock().unwrap() = state("soundcloud", "Two", "Other", "x", true);
    until("song two", || e.snapshot().track.is_some_and(|t| t.title == "Two")).await;
    assert_eq!(e.snapshot().track.unwrap().link, "https://soundcloud.com/a/b");
    c.set("preferences", "riff", "false");
    until("let go", || !e.snapshot().bridge_connected && !e.snapshot().is_playing).await;
    assert_eq!(e.snapshot().extras.get("riff"), Some(&json!("off")));
}

#[tokio::test]
async fn whoever_started_last_is_followed() {
    let answer = Arc::new(Mutex::new(state("ytmusic", "Riffs", "Band", "aaaaaaaaaaa", true)));
    let base = fake(answer.clone()).await;
    let (e, _c) = with_config(true);
    let out = Outbox::default();
    tokio::spawn(run(e.clone(), out.clone(), base));
    until("riff", || e.snapshot().track.is_some_and(|t| t.title == "Riffs")).await;
    // Spotify starts: it takes over ...
    let (tx, mut asked) = mpsc::unbounded_channel();
    let (spotify, _) = Lease::take(&out, &e, 1, tx, Source::Spotify);
    let position = |on: bool| json!({"type": "position", "position_ms": 0, "duration_ms": 1000, "is_playing": on});
    spotify.feed(&position(false));
    spotify.feed(&position(true));
    assert_eq!(asked.recv().await.unwrap()["type"], "request_state");
    spotify.feed(&json!({"type": "track_change", "track_uri": "spotify:track:a", "artist": "A", "title": "Spotifys", "duration_ms": 1000}));
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert_eq!(e.snapshot().track.unwrap().title, "Spotifys", "Riff keeps playing, and is not listened to");
    // ... and when it stops, Riff is asked for its song again.
    spotify.feed(&position(false));
    until("riff again", || e.snapshot().track.is_some_and(|t| t.title == "Riffs")).await;
}

/// `cargo test --lib live_riff -- --ignored --nocapture`, with Riff playing:
/// what .github/workflows/players.yml does.
#[tokio::test]
#[ignore = "needs Riff"]
async fn live_riff() {
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut seen = vec![];
    for _ in 0..4 {
        let v = ask(&http, BASE).await.expect("Riff answers");
        let n = read(&v, crate::state::now_ms()).expect("Riff has a song");
        println!("{n:?}");
        assert!(n.playing);
        seen.push((Instant::now(), n.position_ms));
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
    for w in seen.windows(2) {
        let (real, said) = ((w[1].0 - w[0].0).as_millis() as i64, w[1].1 - w[0].1);
        assert!((real - said).abs() < 400, "moved {said} ms in {real} ms");
    }
}
