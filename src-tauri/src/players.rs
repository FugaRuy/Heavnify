//! What the readers of other players have in common: mpris.rs (Linux) and
//! winmedia.rs (Windows). Both stand in for the Spicetify bridge while it is
//! not connected.
//!
//! Config: `[preferences] mpris` = `spotify` (default: Spotify clients only),
//! `any` (any music player; browsers are left out) or `off`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Spotify,
    Any,
}

/// May the player called `key` be followed?
pub fn wanted(key: &str, mode: Mode, not_music: &[&str], ytmusic: bool) -> bool {
    if ytmusic && is_ytmusic_app(key) {
        return true;
    }
    match mode {
        Mode::Off => false,
        Mode::Spotify => is_spotify(key),
        Mode::Any => !not_music.iter().any(|n| key.starts_with(n)),
    }
}

pub fn mode_from(raw: Option<&str>) -> Mode {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("off" | "false" | "0" | "no") => Mode::Off,
        Some("any" | "all") => Mode::Any,
        _ => Mode::Spotify,
    }
}

/// A Spotify client, by the short lowercase name of the player.
pub fn is_spotify(key: &str) -> bool {
    ["spotify", "spotifast", "librespot"].iter().any(|n| key.starts_with(n)) || ["ncspot", "psst", "spotube"].contains(&key)
}

/// A YouTube Music app read through the system's media controls while
/// "Use YouTube Music" is on, whatever "Without Spicetify" says: LiMusic,
/// which has no other way in, and Aeri while its Stream Deck remote is off.
/// Windows calls them limusic-native and ytm-rs, Linux limusic and ytm_rs.
pub fn is_ytmusic_app(key: &str) -> bool {
    key.contains("limusic") || ["ytm-rs", "ytm_rs", "aeri"].iter().any(|n| key.starts_with(n))
}

/// The name of such an app for the page (Windows: Linux asks the app).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn ytmusic_app_name(key: &str) -> Option<&'static str> {
    if key.contains("limusic") {
        Some("LiMusic")
    } else if is_ytmusic_app(key) {
        Some("Aeri")
    } else {
        None
    }
}

/// Is "Use YouTube Music" on?
pub fn ytmusic_on(config: &crate::config::Config) -> bool {
    config.get_bool("preferences", "ytmusic", false)
}

/// A stable id for a song that has none of its own. `kind` is the reader.
pub fn song_id(kind: &str, player: &str, artist: &str, title: &str, album: &str) -> String {
    use sha1::{Digest, Sha1};
    let digest = Sha1::digest(format!("{}\n{}\n{}", artist.to_lowercase(), title.to_lowercase(), album.to_lowercase()).as_bytes());
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("{kind}:{player}:{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limusic_and_aeri_follow_the_youtube_music_switch() {
        for key in ["limusic-native", "limusic", "com.limusic.native", "ytm-rs", "ytm_rs"] {
            assert!(wanted(key, Mode::Spotify, &[], true), "{key}");
            assert!(wanted(key, Mode::Off, &[], true), "{key}");
            assert!(!wanted(key, Mode::Spotify, &[], false), "{key}");
        }
        assert!(!wanted("vlc", Mode::Spotify, &[], true));
        assert!(wanted("spotify", Mode::Spotify, &[], true));
        assert_eq!(ytmusic_app_name("limusic-native"), Some("LiMusic"));
        assert_eq!(ytmusic_app_name("ytm-rs"), Some("Aeri"));
        assert_eq!(ytmusic_app_name("vlc"), None);
    }
}
