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

/// A stable id for a song that has none of its own. `kind` is the reader.
pub fn song_id(kind: &str, player: &str, artist: &str, title: &str, album: &str) -> String {
    use sha1::{Digest, Sha1};
    let digest = Sha1::digest(format!("{}\n{}\n{}", artist.to_lowercase(), title.to_lowercase(), album.to_lowercase()).as_bytes());
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("{kind}:{player}:{hex}")
}
