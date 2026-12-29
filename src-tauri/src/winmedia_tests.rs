use super::*;
use std::time::Duration;

fn raw(app: &str) -> Raw {
    Raw { app: app.into(), title: "Song".into(), artist: "A, B".into(), album: "Album".into(), playing: true, duration_ms: 200_000, ..Default::default() }
}

#[test]
fn players_are_known_by_their_windows_names() {
    for (app, key, name) in [
        ("Spotify.exe", "spotify", "Spotify"),
        ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "spotify", "Spotify"),
        ("spotifast.exe", "spotifast", "Spotifast"),
        ("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", "appleinc.applemusicwin", "Apple Music"),
        (r"C:\Apps\foo_bar.exe", "foo_bar", "Foo_bar"),
        ("com.squirrel.TIDAL.TIDAL", "com.squirrel.tidal.tidal", "TIDAL"),
    ] {
        assert_eq!((app_key(app).as_str(), app_name(app).as_str()), (key, name));
    }
    assert!(allowed("Spotify.exe", Mode::Spotify) && allowed("spotifast.exe", Mode::Spotify));
    assert!(!allowed("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", Mode::Spotify) && allowed("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", Mode::Any));
    assert!(!allowed("MSEdge", Mode::Any) && !allowed("308046B0AF4A39CB", Mode::Any) && !allowed("Spotify.exe", Mode::Off));
}

#[test]
fn what_is_not_a_song_is_left_out() {
    assert!(uri(&raw("Spotify.exe")).starts_with("media:spotify:"));
    assert!(clean(raw("Spotify.exe")).is_some());
    assert!(clean(Raw { title: " ".into(), ..raw("x.exe") }).is_none());
    assert!(clean(Raw { title: "Advertisement".into(), album: "".into(), ..raw("Spotify.exe") }).is_none());
    assert!(clean(Raw { artist: "".into(), ..raw("Spotify.exe") }).is_none());
    let apple = clean(Raw { artist: "Queen — A Night at the Opera".into(), album: "".into(), ..raw("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App") }).unwrap();
    assert_eq!((apple.artist.as_str(), apple.album.as_str()), ("Queen", "A Night at the Opera"));
}

#[test]
fn the_playing_player_is_followed() {
    let paused = |a: &str| Raw { playing: false, ..raw(a) };
    assert_eq!(pick(&[raw("vlc.exe"), raw("Spotify.exe")], None), Some(1));
    assert_eq!(pick(&[raw("vlc.exe"), raw("Spotify.exe")], Some("vlc.exe")), Some(0));
    assert_eq!(pick(&[raw("vlc.exe"), paused("Spotify.exe")], Some("Spotify.exe")), Some(0));
    assert_eq!(pick(&[], None), None);
}

struct Sim {
    c: Clock,
    t0: Instant,
}
const T: i64 = 1_800_000_000_000;
impl Sim {
    fn new() -> Self {
        let t0 = Instant::now();
        Sim { c: Clock::new(t0), t0 }
    }
    /// At `ms`: `song`, with a position reported at `at`.
    fn read(&mut self, ms: u64, song: &str, playing: bool, pos: i64, at: Option<i64>) -> i64 {
        let r = Raw { playing, position_ms: pos, updated_ms: at.map_or(0, |a| T + a), ..raw("p") };
        self.c.read(song, &r, self.t0 + Duration::from_millis(ms), T + ms as i64)
    }
}

#[test]
fn a_report_counts_on_from_when_it_was_made() {
    let mut s = Sim::new();
    // Opened in the middle of a song: reported 3 s ago at 60 s.
    assert_eq!(s.read(3000, "a", true, 60_000, Some(0)), 63_000);
    assert_eq!(s.read(4000, "a", true, 60_000, Some(0)), 64_000);
    // A hair off is no reason to jump, a seek is.
    assert_eq!(s.read(5000, "a", true, 65_080, Some(5000)), 65_000);
    assert_eq!(s.read(6000, "a", true, 10_000, Some(6000)), 10_000);
    // Paused it stands still, however old the report gets.
    assert_eq!(s.read(8000, "a", false, 10_000, Some(6000)), 12_000);
    assert_eq!(s.read(60_000, "a", false, 10_000, Some(6000)), 12_000);
    assert_eq!(s.read(61_000, "a", true, 10_000, Some(6000)), 12_000);
    assert_eq!(s.read(62_000, "a", true, 10_000, Some(6000)), 13_000);
}

#[test]
fn the_last_songs_position_is_not_the_new_ones() {
    let mut s = Sim::new();
    s.read(0, "a", true, 150_000, Some(0));
    // The title changes first ...
    assert_eq!(s.read(1000, "b", true, 150_000, Some(0)), 0);
    assert_eq!(s.read(1500, "b", true, 150_000, Some(0)), 500);
    // ... then the position.
    assert_eq!(s.read(2000, "b", true, 200, Some(1200)), 1000);
}

#[test]
fn a_player_without_positions_is_timed_by_us() {
    let mut s = Sim::new();
    assert_eq!(s.read(0, "a", true, 0, None), 0);
    assert_eq!(s.read(5000, "a", true, 0, None), 5000);
    s.read(5000, "a", false, 0, None);
    assert_eq!(s.read(9000, "a", false, 0, None), 5000);
    assert_eq!(s.read(400_000, "a", true, 0, None), 5000);
    assert_eq!(s.read(900_000, "a", true, 0, None), 200_000, "never past the end");
}

/// A real player on a real Windows: published here with the same controls a
/// player uses, read back through `sys`.
#[cfg(windows)]
#[test]
fn windows_hands_a_song_over() {
    use super::sys::{act, manager, read, Do};
    use windows::core::HSTRING;
    use windows::Foundation::{TimeSpan, TypedEventHandler};
    use windows::Media::Playback::MediaPlayer;
    use windows::Media::{MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControlsButton as Button, SystemMediaTransportControlsTimelineProperties};
    let m = manager().expect("Windows shares its media controls");
    let player = MediaPlayer::new().unwrap();
    player.CommandManager().unwrap().SetIsEnabled(false).unwrap();
    let c = player.SystemMediaTransportControls().unwrap();
    for set in [c.SetIsEnabled(true), c.SetIsPlayEnabled(true), c.SetIsPauseEnabled(true), c.SetIsNextEnabled(true)] {
        set.unwrap();
    }
    let (tx, pressed) = std::sync::mpsc::channel();
    c.ButtonPressed(&TypedEventHandler::new(move |_, e: windows::core::Ref<windows::Media::SystemMediaTransportControlsButtonPressedEventArgs>| {
        let _ = tx.send(e.as_ref().map(|e| e.Button().unwrap()));
        Ok(())
    }))
    .unwrap();
    let d = c.DisplayUpdater().unwrap();
    d.SetType(MediaPlaybackType::Music).unwrap();
    let p = d.MusicProperties().unwrap();
    p.SetTitle(&HSTRING::from("Statusify Test Söng")).unwrap();
    p.SetArtist(&HSTRING::from("One, Two")).unwrap();
    p.SetAlbumTitle(&HSTRING::from("Album")).unwrap();
    d.Update().unwrap();
    c.SetPlaybackStatus(MediaPlaybackStatus::Playing).unwrap();
    let span = |ms: i64| TimeSpan { Duration: ms * 10_000 };
    let line = SystemMediaTransportControlsTimelineProperties::new().unwrap();
    line.SetStartTime(span(0)).unwrap();
    line.SetMinSeekTime(span(0)).unwrap();
    line.SetEndTime(span(200_000)).unwrap();
    line.SetMaxSeekTime(span(200_000)).unwrap();
    line.SetPosition(span(60_000)).unwrap();
    c.UpdateTimelineProperties(&line).unwrap();
    let published = Instant::now();

    let mine = || read(&m).unwrap().into_iter().find(|r| r.title == "Statusify Test Söng" && r.duration_ms > 0 && r.playing);
    let r = (0..100).find_map(|_| mine().or_else(|| { std::thread::sleep(Duration::from_millis(100)); None })).expect("the song shows up");
    println!("read back: {r:?}");
    assert_eq!((r.artist.as_str(), r.album.as_str(), r.duration_ms, r.position_ms), ("One, Two", "Album", 200_000, 60_000));
    std::thread::sleep(Duration::from_millis(1500));
    let r = mine().unwrap();
    let now = Clock::new(Instant::now()).read("x", &r, Instant::now(), crate::state::now_ms());
    let want = 60_000 + published.elapsed().as_millis() as i64;
    println!("position {now} ms, should be {want} ms");
    assert!((now - want).abs() < 300);

    assert!(act(&m, &r.app, Do::Pause).unwrap());
    assert_eq!(pressed.recv_timeout(Duration::from_secs(5)).unwrap(), Some(Button::Pause));
    assert!(act(&m, &r.app, Do::Next).unwrap());
    assert_eq!(pressed.recv_timeout(Duration::from_secs(5)).unwrap(), Some(Button::Next));
}
