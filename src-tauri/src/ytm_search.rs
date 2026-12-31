//! The YouTube Music song behind a title and artist, for players that only show
//! those through the media controls (LiMusic, and Aeri without its remote):
//! its video id and its cover, as YouTube Music has them.
//!
//! Windows hands the cover out as a picture, not an address Discord could load,
//! and Apple's search (cover.rs) knows few anime and J-pop songs. The video id
//! also links the song to YouTube Music on the status, as with Pear Desktop.
//!
//! A search with no account, from YouTube Music's own web client. Only a result
//! with the same title, and the same artist when both name one, counts: a wrong
//! cover is worse than none.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::lyrics::{bare_title, same_artists};
use serde_json::{json, Value};
use std::time::Duration;

pub const URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const CLIENT_VERSION: &str = "1.20260213.01.00";
/// Songs only, then videos (uploads that never got a song page).
const SONGS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D";
const VIDEOS: &str = "EgWKAQIQAWoKEAkQChAFEAMQBA%3D%3D";

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// A large cover Discord can load.
    pub art: String,
}

fn key(title: &str) -> String {
    bare_title(title).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Every object under `name`, anywhere in `v`.
fn find_all<'a>(v: &'a Value, name: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if k == name {
                    out.push(x);
                }
                find_all(x, name, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| find_all(x, name, out)),
        _ => {}
    }
}

/// The large version of a thumbnail: covers on googleusercontent.com take their
/// size in the address, a video's frame comes from i.ytimg.com.
pub fn big_cover(url: &str, video_id: &str) -> String {
    if url.contains("googleusercontent.com") {
        if let Some(i) = url.rfind("=w") {
            return format!("{}=w544-h544-l90-rj", &url[..i]);
        }
        return url.to_string();
    }
    format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg")
}

/// One row of results.
fn row(r: &Value) -> Option<Found> {
    let video_id = r["playlistItemData"]["videoId"].as_str()?.to_string();
    let runs = |i: usize| r["flexColumns"][i]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"].as_array().cloned().unwrap_or_default();
    let title: String = runs(0).iter().filter_map(|x| x["text"].as_str()).collect();
    let page = |x: &Value| x["navigationEndpoint"]["browseEndpoint"]["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]["pageType"].as_str().unwrap_or("").to_string();
    let second = runs(1);
    // "Artist, Artist & Artist • Album • 3:41": what stands before the first dot.
    let mut artist = String::new();
    for x in &second {
        let t = x["text"].as_str().unwrap_or("");
        if t.trim() == "•" {
            break;
        }
        artist.push_str(t);
    }
    if matches!(artist.trim(), "Song" | "Video") {
        // An unfiltered search starts with the kind: the artists come after.
        artist = second.iter().filter(|x| page(x) == "MUSIC_PAGE_TYPE_ARTIST").filter_map(|x| x["text"].as_str()).collect::<Vec<_>>().join(", ");
    }
    let album = second.iter().chain(runs(2).iter()).find(|x| page(x) == "MUSIC_PAGE_TYPE_ALBUM").and_then(|x| x["text"].as_str()).unwrap_or("").to_string();
    let thumbs = r["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"].as_array()?;
    let art = big_cover(thumbs.last()?["url"].as_str()?, &video_id);
    (!title.is_empty()).then(|| Found { video_id, title, artist: artist.trim().to_string(), album, art })
}

/// The result that is this song, if any.
pub fn pick(response: &Value, artist: &str, title: &str) -> Option<Found> {
    let want = key(title);
    if want.is_empty() {
        return None;
    }
    let mut rows = vec![];
    find_all(response, "musicResponsiveListItemRenderer", &mut rows);
    let rows: Vec<Found> = rows.into_iter().filter_map(row).filter(|f| key(&f.title) == want).collect();
    let same = |f: &Found| artist.is_empty() || f.artist.is_empty() || same_artists(&f.artist, artist) || same_artists(artist, &f.artist);
    rows.into_iter().find(same)
}

async fn search(http: &reqwest::Client, url: &str, query: &str, filter: &str) -> Option<Value> {
    let body = json!({"context": {"client": {"clientName": "WEB_REMIX", "clientVersion": CLIENT_VERSION, "hl": "en"}}, "query": query, "params": filter});
    let r = http
        .post(url)
        .header("x-youtube-client-name", "67")
        .header("x-youtube-client-version", CLIENT_VERSION)
        .header("origin", "https://music.youtube.com")
        .header("referer", "https://music.youtube.com/")
        .json(&body)
        .timeout(Duration::from_secs(3))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    r.json().await.ok()
}

/// Look the song up: the songs first, then the videos.
pub async fn find(http: &reqwest::Client, url: &str, artist: &str, title: &str) -> Option<Found> {
    if title.trim().is_empty() {
        return None;
    }
    let query = format!("{title} {artist}");
    for filter in [SONGS, VIDEOS] {
        if let Some(f) = search(http, url, query.trim(), filter).await.and_then(|v| pick(&v, artist, title)) {
            return Some(f);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, title: &str, artist: &str, album: &str, thumb: &str) -> Value {
        let artist_run = json!({"text": artist, "navigationEndpoint": {"browseEndpoint": {"browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}});
        let album_run = json!({"text": album, "navigationEndpoint": {"browseEndpoint": {"browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ALBUM"}}}}});
        json!({"musicResponsiveListItemRenderer": {
            "playlistItemData": {"videoId": id},
            "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": format!("{thumb}=w60-h60-l90-rj")}, {"url": format!("{thumb}=w120-h120-l90-rj")}]}}},
            "flexColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": title}]}}},
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [artist_run, {"text": " • "}, album_run, {"text": " • "}, {"text": "3:41"}]}}}
            ]}})
    }

    fn response(rows: Vec<Value>) -> Value {
        json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [{"musicShelfRenderer": {"contents": rows}}]}}}}]}}})
    }

    const TITLE: &str = "祓魔師強奏曲 第三楽章: U & Cloud - Exorcist Kyousoukyoku 3rd-Mov.: U & Cloud";

    #[test]
    fn the_same_song_gives_its_id_and_a_big_cover() {
        let r = response(vec![
            song("other111111", "祓魔師強奏曲 第一楽章", "Hiroyuki Sawano", "X", "https://lh3.googleusercontent.com/a"),
            song("right222222", TITLE, "Hiroyuki Sawano", "Blue Exorcist OST", "https://lh3.googleusercontent.com/b"),
        ]);
        let f = pick(&r, "Hiroyuki Sawano", TITLE).expect("found");
        assert_eq!(f.video_id, "right222222");
        assert_eq!(f.art, "https://lh3.googleusercontent.com/b=w544-h544-l90-rj");
        assert_eq!((f.artist.as_str(), f.album.as_str()), ("Hiroyuki Sawano", "Blue Exorcist OST"));
    }

    #[test]
    fn another_artist_or_title_is_not_taken() {
        let r = response(vec![song("x1111111111", "Money", "Someone", "A", "https://lh3.googleusercontent.com/a")]);
        assert_eq!(pick(&r, "Pink Floyd", "Money"), None);
        assert_eq!(pick(&r, "Someone", "Honey"), None);
        assert_eq!(pick(&r, "Someone", "Money (Official Video)").unwrap().video_id, "x1111111111");
        assert_eq!(pick(&json!({}), "Someone", "Money"), None);
    }

    #[test]
    fn a_real_video_search_answer_is_read() {
        let r: Value = serde_json::from_str(include_str!("ytm_search_fixture.json")).unwrap();
        let f = pick(&r, "Anderson .Paak", "Hell Nah").expect("found");
        assert_eq!(f.video_id, "rlv4R4oU1Tg");
        assert_eq!(f.artist, "Anderson .Paak, Mez & J. Cole");
        assert_eq!(f.art, "https://i.ytimg.com/vi/rlv4R4oU1Tg/hqdefault.jpg");
    }

    /// `cargo test --lib live_ytm -- --ignored`
    #[tokio::test]
    #[ignore = "network"]
    async fn live_ytm() {
        let f = find(&crate::lrclib::client(), URL, "Hiroyuki Sawano", TITLE).await.expect("found");
        println!("{f:?}");
    }
}
