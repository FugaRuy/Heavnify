//! A cover for a song whose player hands out none that Discord could load
//! (Windows' media controls): looked up in Apple's public iTunes search.

use crate::lyrics::{bare_title, clean_title, same_artists};
use serde_json::Value;
use std::time::Duration;

pub const URL: &str = "https://itunes.apple.com/search";

fn key(title: &str) -> String {
    bare_title(&clean_title(title)).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The cover of the result that is this song. A search always finds
/// something; a wrong cover is worse than none.
pub fn pick(results: &Value, artist: &str, title: &str) -> Option<String> {
    let want = key(title);
    let r = results["results"].as_array()?.iter().find(|r| {
        let found = r["artistName"].as_str().unwrap_or("");
        !want.is_empty() && key(r["trackName"].as_str().unwrap_or("")) == want && (same_artists(found, artist) || same_artists(artist, found))
    })?;
    let url = r["artworkUrl100"].as_str().filter(|u| u.starts_with("https://"))?;
    Some(url.replace("100x100bb", "600x600bb"))
}

pub async fn find(http: &reqwest::Client, base: &str, artist: &str, title: &str) -> Option<String> {
    let lead = artist.split(", ").next().unwrap_or("");
    if lead.is_empty() || title.is_empty() {
        return None;
    }
    let term = format!("{lead} {}", bare_title(&clean_title(title)));
    let ask = http.get(base).query(&[("term", term.as_str()), ("entity", "song"), ("limit", "10")]).timeout(Duration::from_secs(2)).send();
    // Sent as text/javascript, so it is read as text first.
    let body = ask.await.ok()?.error_for_status().ok()?.text().await.ok()?;
    pick(&serde_json::from_str(&body).ok()?, artist, title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_same_song_counts() {
        let r = json!({"results": [
            {"artistName": "Someone", "trackName": "Money", "artworkUrl100": "https://a/100x100bb.jpg"},
            {"artistName": "Queen", "trackName": "Bohemian Rhapsody (Remastered 2011)", "artworkUrl100": "https://b/100x100bb.jpg"},
        ]});
        assert_eq!(pick(&r, "Queen", "Bohemian Rhapsody").as_deref(), Some("https://b/600x600bb.jpg"));
        assert_eq!(pick(&r, "Queen, Guest", "bohemian rhapsody").as_deref(), Some("https://b/600x600bb.jpg"));
        assert_eq!(pick(&r, "Chris Travis", "Money"), None);
        assert_eq!(pick(&r, "", ""), None);
        assert_eq!(pick(&json!({}), "Queen", "x"), None);
    }

    /// `cargo test --lib live_cover -- --ignored`
    #[tokio::test]
    #[ignore = "network"]
    async fn live_cover() {
        let url = find(&crate::lrclib::client(), URL, "Queen", "Bohemian Rhapsody").await.expect("a cover");
        let r = crate::lrclib::client().get(&url).send().await.unwrap();
        assert!(r.status().is_success() && r.headers()["content-type"].to_str().unwrap().starts_with("image/"), "{url}");
    }
}
