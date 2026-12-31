use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
/// A frame the way Aeri 0.5 sends it.
fn snap(id: &str, playing: bool, pos: u64) -> Value {
    json!({"id": id, "index": 0, "title": "Save Your Tears", "artist": "The Weeknd", "album": "After Hours",
           "cover_url": "https://lh3.googleusercontent.com/x", "playing": playing, "liked": false, "disliked": false,
           "repeat": "off", "shuffle": false, "volume": 0.8, "position": pos, "duration": 215, "up_next": []})
}
fn kinds(v: &[Value]) -> Vec<&str> {
    v.iter().filter_map(|m| m["type"].as_str()).collect()
}

#[test]
fn a_playing_song_is_passed_on_once_it_moves_with_its_video_id() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    assert!(!kinds(&s.on_frame(&snap("a", true, 0), t0)).contains(&"track_change"));
    let out = s.on_frame(&snap("a", true, 1), t0 + ms(1000));
    let track = out.iter().find(|m| m["type"] == "track_change").expect("the song is passed on");
    assert_eq!(track["track_uri"], "ytmusic:track:a");
    assert_eq!((&track["album"], &track["duration_ms"]), (&json!("After Hours"), &json!(215000)));
    assert!(out.iter().any(|m| m["type"] == "lyrics" && m["mode"] == "none"), "lyrics come from LRCLIB");
}

#[test]
fn a_paused_song_shows_at_once() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    let out = s.on_frame(&snap("a", false, 42), t0);
    assert!(kinds(&out).contains(&"track_change"));
    assert_eq!(s.t.position(t0 + ms(5000)) as i64, 42_000, "paused: the clock stands");
}

#[test]
fn whole_seconds_keep_the_clock_close() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    s.on_frame(&snap("a", true, 0), t0);
    for n in 1..=10 {
        s.on_frame(&snap("a", true, n), t0 + ms(n * 1000 + 20));
    }
    let p = s.t.position(t0 + ms(10_500));
    assert!((10_400.0..10_600.0).contains(&p), "{p}");
}

#[test]
fn a_seek_moves_the_clock() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    s.on_frame(&snap("a", true, 0), t0);
    s.on_frame(&snap("a", true, 1), t0 + ms(1000));
    s.on_frame(&snap("a", true, 120), t0 + ms(1500));
    let p = s.t.position(t0 + ms(1500));
    assert!((120_000.0..121_000.0).contains(&p), "{p}");
}

#[test]
fn likes_and_volume_are_passed_on() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    s.on_frame(&snap("a", false, 3), t0);
    let mut v = snap("a", false, 3);
    v["liked"] = json!(true);
    v["volume"] = json!(0.5);
    let out = s.on_frame(&v, t0 + ms(100));
    let state = out.iter().find(|m| m["type"] == "player_state").expect("player_state");
    assert_eq!((&state["liked"], &state["volume"]), (&json!(true), &json!(0.5)));
}

#[test]
fn a_command_reply_is_not_a_state() {
    let t0 = Instant::now();
    let mut s = State::new(t0);
    assert!(s.on_frame(&json!({"playlists": [], "error": null}), t0).is_empty());
}

#[tokio::test]
async fn commands_are_aeris() {
    let e = Engine::new(None, |_| {});
    let t0 = Instant::now();
    let mut s = State::new(t0);
    s.on_frame(&snap("a", true, 0), t0);
    s.on_frame(&snap("a", true, 1), t0 + ms(1000));
    assert_eq!(s.command(&json!({"type": "seek", "position_ms": 42500}), &e), Some(json!({"cmd": "seek", "value": 42.5})));
    assert_eq!(s.command(&json!({"type": "player", "action": "prev"}), &e), Some(json!({"cmd": "prev"})));
    assert_eq!(s.command(&json!({"type": "player", "action": "play"}), &e), None, "already playing");
    assert_eq!(s.command(&json!({"type": "player", "action": "pause"}), &e), Some(json!({"cmd": "toggle"})));
    assert_eq!(s.command(&json!({"type": "volume", "value": 0.25}), &e), Some(json!({"cmd": "set_volume", "value": 0.25})));
}

#[tokio::test]
async fn settings_name_aeri_when_it_is_the_one_connected() {
    let e = Engine::new(None, |_| {});
    let b = Board::new(e.clone());
    b.set(App::Pear, "searching", "");
    b.set(App::Ytmd, "searching", "");
    b.set(App::Aeri, "connected", "");
    assert_eq!(e.snapshot().extras["ytmusic"], json!({"status": "connected", "app": "aeri", "code": ""}));
}

fn with_config() -> (Arc<Engine>, Arc<crate::config::Config>) {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("statusify-aeri-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let c = Arc::new(crate::config::Config::open(&dir));
    c.set("preferences", "ytmusic", "true");
    c.set("preferences", "lrclib_fallback", "false");
    let e = Engine::new(None, |_| {});
    e.set_config(c.clone());
    (e, c)
}

async fn until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..200 {
        if f() {
            return;
        }
        tokio::time::sleep(ms(50)).await;
    }
    panic!("never: {what}");
}

/// An Aeri remote that sends a playing song, ticks on, and notes what it is told.
#[tokio::test]
async fn aeri_is_followed_and_takes_commands() {
    use futures_util::SinkExt;
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = l.local_addr().unwrap().to_string();
    let heard = Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
    let h = heard.clone();
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            let h = h.clone();
            tokio::spawn(async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(s).await else { return };
                let mut n = 30;
                let _ = ws.send(Message::text(snap("vid12345678", true, n).to_string())).await;
                let mut tick = tokio::time::interval(ms(1000));
                loop {
                    tokio::select! {
                        _ = tick.tick() => {
                            n += 1;
                            if ws.send(Message::text(snap("vid12345678", true, n).to_string())).await.is_err() { return }
                        }
                        m = ws.next() => {
                            let Some(Ok(Message::Text(t))) = m else { return };
                            h.lock().unwrap().push(serde_json::from_str(&t).unwrap());
                        }
                    }
                }
            });
        }
    });
    let (e, c) = with_config();
    let out = Outbox::default();
    let board = Board::new(e.clone());
    tokio::spawn(run(e.clone(), out.clone(), base, board));
    until("song", || e.snapshot().track.is_some_and(|t| t.uri == "ytmusic:track:vid12345678") && e.snapshot().is_playing).await;
    assert_eq!(e.snapshot().extras["ytmusic"]["app"], "aeri");
    assert_eq!(out.source(), Some(Source::YtMusic));
    let p = e.snapshot().position_ms;
    assert!((30_000..=34_000).contains(&p), "{p}");
    out.send(json!({"type": "player", "action": "next"}));
    until("next sent", || heard.lock().unwrap().contains(&json!({"cmd": "next"}))).await;
    c.set("preferences", "ytmusic", "false");
    until("let go", || !e.snapshot().bridge_connected).await;
    assert_eq!(e.snapshot().extras["ytmusic"]["status"], "off");
}
