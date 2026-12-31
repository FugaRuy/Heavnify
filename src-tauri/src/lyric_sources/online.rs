//! The lyric sources on the internet. Each asks one service for our song and
//! gives back its lyrics: timed where the service has them, else plain text.
//! `Ok(None)`: the service answered and has nothing; `Err`: it did not answer.
//!
//! Most of these are not public APIs but what the services' own apps and web
//! pages use. They change now and then: a source that breaks is skipped, and the
//! next one in the list is asked.

use super::{parse, Query};
use crate::lyrics::{Line, Lyrics};
use serde_json::{json, Value};
use std::time::Duration;

pub struct Ctx {
    /// A client with a browser's User-Agent; sources that want to know who asks
    /// get `ua` on top.
    pub http: reqwest::Client,
    /// Who we are, for services that ask apps to name themselves.
    pub ua: String,
    /// Stable for this install (LiriQo wants one).
    pub client_id: String,
    pub lrclib_url: String,
    pub lrclib_backoff: Duration,
}

pub type Answer = Result<Option<Lyrics>, String>;

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36";
const T: Duration = Duration::from_secs(8);

pub fn client() -> reqwest::Client {
    reqwest::Client::builder().user_agent(BROWSER_UA).timeout(Duration::from_secs(10)).build().expect("http client")
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn json_of(rb: reqwest::RequestBuilder) -> Result<Option<Value>, String> {
    let r = rb.timeout(T).send().await.map_err(err)?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let r = r.error_for_status().map_err(err)?;
    let text = r.text().await.map_err(err)?;
    serde_json::from_str(&text).map(Some).map_err(|e| format!("bad JSON: {e}"))
}

async fn text_of(rb: reqwest::RequestBuilder) -> Result<Option<String>, String> {
    let r = rb.timeout(T).send().await.map_err(err)?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    Ok(Some(r.error_for_status().map_err(err)?.text().await.map_err(err)?))
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

/// The duration a query asks with, in whole seconds, when known.
fn dur(q: &Query) -> Option<String> {
    q.secs().map(|s| (s.round() as i64).to_string())
}

// ── LRCLIB ────────────────────────────────────────────────────────────

pub async fn lrclib(c: &Ctx, q: &Query) -> Answer {
    match crate::lrclib::fetch_with_backoff(&c.http_lrclib(), &c.lrclib_url, &q.artist, &q.title, q.duration_ms, c.lrclib_backoff).await {
        Ok(l) => Ok(Some(l)),
        Err(crate::lrclib::Error::NoMatch) => Ok(None),
        Err(crate::lrclib::Error::Failed(e)) => Err(e),
    }
}

impl Ctx {
    fn http_lrclib(&self) -> reqwest::Client {
        crate::lrclib::client()
    }
}

// ── LiMusic's own lyrics service (by video) ────────────────────────────

pub async fn limusic_service(c: &Ctx, q: &Query) -> Answer {
    let Some(id) = q.video_id.as_deref() else { return Ok(None) };
    let mut query = vec![("title", q.title.clone()), ("artist", q.artist.clone())];
    query.extend(dur(q).map(|d| ("duration", d)));
    let Some(v) = json_of(c.http.get(format!("https://lyrics.limusic.app/v1/lyrics/{id}")).query(&query).header("User-Agent", &c.ua)).await? else { return Ok(None) };
    let lines: Vec<Line> = v["lines"].as_array().into_iter().flatten().filter_map(|l| Some(Line { start_ms: l["time_ms"].as_i64()?, words: s(&l["text"]) })).collect();
    Ok(parse::synced("Limusic Lyrics", lines))
}

// ── Unison (Better Lyrics' community lyrics) ──────────────────────────

pub async fn unison(c: &Ctx, q: &Query) -> Answer {
    let ask = |query: Vec<(&'static str, String)>| json_of(c.http.get("https://unison.betterlyrics.org/lyrics").query(&query).header("User-Agent", &c.ua));
    let mut v = None;
    if let Some(id) = &q.video_id {
        v = ask(vec![("v", id.clone())]).await?;
    }
    if v.is_none() {
        let mut query = vec![("song", parse::search_title(&q.title)), ("artist", q.artist.clone())];
        query.extend(dur(q).map(|d| ("duration", d)));
        v = ask(query).await?;
    }
    let Some(v) = v else { return Ok(None) };
    let (text, format) = (s(&v["data"]["lyrics"]), s(&v["data"]["format"]));
    Ok(if format == "plain" { parse::plain("Unison", &text) } else { parse::any("Unison", &text) })
}

// ── Better Lyrics' own API ────────────────────────────────────────────

pub async fn better_lyrics(c: &Ctx, q: &Query) -> Answer {
    let mut query = vec![("s", parse::search_title(&q.title)), ("a", q.artist.clone())];
    if !q.album.is_empty() {
        query.push(("al", q.album.clone()));
    }
    query.extend(dur(q).map(|d| ("d", d)));
    let Some(v) = json_of(c.http.get("https://lyrics-api.boidu.dev/getLyrics").query(&query)).await? else { return Ok(None) };
    let ttml = s(&v["ttml"]);
    Ok(if ttml.is_empty() { None } else { parse::any("Better Lyrics", &ttml) })
}

// ── LyricsPlus (YouLy+'s servers) ─────────────────────────────────────

const LYRICSPLUS: [&str; 6] = [
    "https://lyricsplus.binimum.org",
    "https://lyricsplus.prjktla.my.id",
    "https://lyricsplus.atomix.one",
    "https://lyrics-plus-backend.vercel.app",
    "https://lyricsplus-seven.vercel.app",
    "https://lyricsplus.prjktla.workers.dev",
];

pub async fn lyricsplus(c: &Ctx, q: &Query) -> Answer {
    let mut query = vec![("title", parse::search_title(&q.title)), ("artist", q.artist.clone())];
    if !q.album.is_empty() {
        query.push(("album", q.album.clone()));
    }
    query.extend(dur(q).map(|d| ("duration", d)));
    let mut last = String::from("no server answered");
    for server in LYRICSPLUS {
        match json_of(c.http.get(format!("{server}/v2/lyrics/get")).query(&query).timeout(Duration::from_secs(5))).await {
            Ok(Some(v)) => return Ok(lyricsplus_answer(&v, q)),
            Ok(None) => return Ok(None),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// KPoe JSON {type, metadata.totalDuration, lyrics: [{time, duration, text}]}, or LRCLIB-like fields.
pub fn lyricsplus_answer(v: &Value, q: &Query) -> Option<Lyrics> {
    if let Some(theirs) = v["metadata"]["totalDuration"].as_str().and_then(parse::clock_ms).or_else(|| num(&v["duration"]).map(|d| (d * 1000.0) as i64)) {
        if q.secs().is_some_and(|ours| (ours - theirs as f64 / 1000.0).abs() > parse::LENGTH_TOLERANCE_S) {
            return None;
        }
    }
    if let Some(lrc) = v["syncedLyrics"].as_str().filter(|t| !t.trim().is_empty()) {
        return parse::any("LyricsPlus", lrc);
    }
    let lines: Vec<Line> = v["lyrics"].as_array().into_iter().flatten().filter_map(|l| Some(Line { start_ms: num(&l["time"])? as i64, words: s(&l["text"]) })).collect();
    parse::synced("LyricsPlus", lines).or_else(|| v["plainLyrics"].as_str().and_then(|t| parse::plain("LyricsPlus", t)))
}

// ── Lrc.Red ───────────────────────────────────────────────────────────

pub async fn lrc_red(c: &Ctx, q: &Query) -> Answer {
    // Its catalogue is filed by release: only the length tells which one is ours.
    if q.secs().is_none() {
        return Ok(None);
    }
    for term in [format!("{} {}", parse::search_title(&q.title), q.artist), parse::search_title(&q.title)] {
        let Some(v) = json_of(c.http.get("https://lrc.red/search.json").query(&[("q", term.as_str())]).header("User-Agent", &c.ua)).await? else { continue };
        let hits = v["hits"].as_array().cloned().unwrap_or_default();
        let hit = hits
            .iter()
            .filter(|h| h["isrc"].as_str().is_some())
            .filter_map(|h| {
                let d = (num(&h["duration"])? - q.secs()?).abs();
                (d <= parse::LENGTH_TOLERANCE_S).then_some((d, h))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, h)) = hit {
            let isrc = s(&h["isrc"]);
            let Some(lrc) = text_of(c.http.get(format!("https://lrc.red/s/{isrc}.lrc")).header("User-Agent", &c.ua)).await? else { return Ok(None) };
            return Ok(parse::any("Lrc.Red", &lrc));
        }
    }
    Ok(None)
}

// ── YouTube Music's own lyrics ────────────────────────────────────────

const YTM: &str = "https://music.youtube.com/youtubei/v1";

pub async fn youtube_music(c: &Ctx, q: &Query) -> Answer {
    let id = match &q.video_id {
        Some(id) => id.clone(),
        None => match crate::ytm_search::find(&c.http, crate::ytm_search::URL, &q.artist, &q.title).await {
            Some(f) => f.video_id,
            None => return Ok(None),
        },
    };
    let web = json!({"client": {"clientName": "WEB_REMIX", "clientVersion": "1.20260213.01.00", "hl": "en"}});
    let Some(next) = json_of(c.http.post(format!("{YTM}/next?prettyPrint=false")).header("origin", "https://music.youtube.com").json(&json!({"context": web, "videoId": id}))).await? else { return Ok(None) };
    let Some(browse) = lyrics_browse_id(&next) else { return Ok(None) };
    // Only the phone app gets the times.
    let ios = json!({"client": {"clientName": "IOS_MUSIC", "clientVersion": "7.01.05", "deviceMake": "Apple", "deviceModel": "iPhone16,2", "osName": "iOS", "osVersion": "18.2.22C152", "hl": "en"}});
    let timed = json_of(
        c.http
            .post(format!("{YTM}/browse?prettyPrint=false"))
            .header("User-Agent", "com.google.ios.youtubemusic/7.01.05 (iPhone16,2; U; CPU iOS 18_2 like Mac OS X;)")
            .header("x-youtube-client-name", "26")
            .header("x-youtube-client-version", "7.01.05")
            .json(&json!({"context": ios, "browseId": browse})),
    )
    .await
    .ok()
    .flatten();
    if let Some(l) = timed.as_ref().and_then(|v| parse::synced("YouTube Music", ytm_timed(v))) {
        return Ok(Some(l));
    }
    let Some(page) = json_of(c.http.post(format!("{YTM}/browse?prettyPrint=false")).header("origin", "https://music.youtube.com").json(&json!({"context": web, "browseId": browse}))).await? else { return Ok(None) };
    let mut shelves = vec![];
    find_all(&page, "musicDescriptionShelfRenderer", &mut shelves);
    let text: String = shelves.first().and_then(|d| d["description"]["runs"].as_array()).into_iter().flatten().filter_map(|r| r["text"].as_str()).collect();
    Ok(parse::plain("YouTube Music", &text))
}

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

/// The lyrics tab of a `next` answer.
pub fn lyrics_browse_id(next: &Value) -> Option<String> {
    let mut eps = vec![];
    find_all(next, "browseEndpoint", &mut eps);
    eps.into_iter()
        .find(|e| e["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]["pageType"] == "MUSIC_PAGE_TYPE_TRACK_LYRICS")
        .and_then(|e| e["browseId"].as_str().map(str::to_string))
}

/// `timedLyricsData: [{lyricLine, cueRange: {startTimeMilliseconds}}]`.
pub fn ytm_timed(v: &Value) -> Vec<Line> {
    let mut data = vec![];
    find_all(v, "timedLyricsData", &mut data);
    data.into_iter()
        .flat_map(|d| d.as_array().cloned().unwrap_or_default())
        .filter_map(|e| Some(Line { start_ms: num(&e["cueRange"]["startTimeMilliseconds"])? as i64, words: s(&e["lyricLine"]) }))
        .collect()
}

// ── NetEase Cloud Music ───────────────────────────────────────────────

pub async fn netease(c: &Ctx, q: &Query) -> Answer {
    let term = format!("{} {}", parse::search_title(&q.title), q.artist);
    let Some(v) = json_of(c.http.post("https://music.163.com/api/search/get").header("Referer", "https://music.163.com/").form(&[("s", term.as_str()), ("type", "1"), ("limit", "10"), ("offset", "0")])).await? else { return Ok(None) };
    let songs = v["result"]["songs"].as_array().cloned().unwrap_or_default();
    let hit = parse::best(q, songs.iter(), |s| {
        let artists: Vec<String> = s["artists"].as_array().into_iter().flatten().map(|a| self::s(&a["name"])).collect();
        (self::s(&s["name"]), artists.join(", "), num(&s["duration"]).map(|d| d / 1000.0))
    });
    let Some(id) = hit.and_then(|h| h["id"].as_u64()) else { return Ok(None) };
    let Some(l) = json_of(c.http.get(format!("https://music.163.com/api/song/lyric?id={id}&lv=1&kv=1&tv=-1")).header("Referer", "https://music.163.com/")).await? else { return Ok(None) };
    Ok(l["lrc"]["lyric"].as_str().and_then(|t| parse::any("NetEase", &netease_clean(t))))
}

/// NetEase puts credits as JSON lines ({"t":0,"c":[...]}) before the lyrics.
fn netease_clean(t: &str) -> String {
    t.lines().filter(|l| !l.trim_start().starts_with('{')).collect::<Vec<_>>().join("\n")
}

// ── QQ Music ──────────────────────────────────────────────────────────

pub async fn qq_music(c: &Ctx, q: &Query) -> Answer {
    let qq = |url: String| c.http.get(url).header("Referer", "https://y.qq.com/");
    let term = format!("{} {}", parse::search_title(&q.title), q.artist);
    let Some(found) = json_of(qq("https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg".into()).query(&[("format", "json"), ("key", term.as_str())])).await? else { return Ok(None) };
    let mids: Vec<String> = found["data"]["song"]["itemlist"].as_array().into_iter().flatten().filter_map(|s| s["mid"].as_str().map(str::to_string)).collect();
    if mids.is_empty() {
        return Ok(None);
    }
    let Some(detail) = json_of(qq(format!("https://c.y.qq.com/v8/fcg-bin/fcg_play_single_song.fcg?format=json&songmid={}", mids.join(",")))).await? else { return Ok(None) };
    let songs = detail["data"].as_array().cloned().unwrap_or_default();
    let hit = parse::best(q, songs.iter(), |s| {
        let singers: Vec<String> = s["singer"].as_array().into_iter().flatten().map(|a| self::s(&a["name"])).collect();
        (self::s(&s["name"]), singers.join(", "), num(&s["interval"]))
    });
    let Some(mid) = hit.and_then(|h| h["mid"].as_str()) else { return Ok(None) };
    let Some(l) = json_of(qq(format!("https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid={mid}&format=json&nobase64=1"))).await? else { return Ok(None) };
    let raw = s(&l["lyric"]);
    let text = maybe_base64(&raw);
    Ok(parse::any("QQ Music", &entities_numeric(&text)))
}

fn maybe_base64(raw: &str) -> String {
    use base64::Engine;
    if raw.contains('[') {
        return raw.to_string();
    }
    base64::engine::general_purpose::STANDARD.decode(raw.trim()).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_else(|| raw.to_string())
}

/// QQ escapes text as "&#58;" and the like.
fn entities_numeric(t: &str) -> String {
    static N: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"&#(\d+);").unwrap());
    let t = N.replace_all(t, |c: &regex::Captures| c[1].parse::<u32>().ok().and_then(char::from_u32).map(String::from).unwrap_or_default());
    parse::entities(&t)
}

// ── KuGou ─────────────────────────────────────────────────────────────

pub async fn kugou(c: &Ctx, q: &Query) -> Answer {
    let term = format!("{} {}", parse::search_title(&q.title), q.artist);
    let Some(v) = json_of(c.http.get("https://songsearch.kugou.com/song_search_v2").query(&[("keyword", term.as_str()), ("page", "1"), ("pagesize", "10")])).await? else { return Ok(None) };
    let songs = v["data"]["lists"].as_array().cloned().unwrap_or_default();
    let hit = parse::best(q, songs.iter(), |s| (strip_tags(&self::s(&s["SongName"])), strip_tags(&self::s(&s["SingerName"])), num(&s["Duration"])));
    let Some(hash) = hit.and_then(|h| h["FileHash"].as_str()) else { return Ok(None) };
    let Some(k) = json_of(c.http.get("https://krcs.kugou.com/search").query(&[("ver", "1"), ("man", "yes"), ("client", "mobi"), ("hash", hash)])).await? else { return Ok(None) };
    let (Some(id), Some(key)) = (k["candidates"][0]["id"].as_str().map(str::to_string).or_else(|| k["candidates"][0]["id"].as_u64().map(|n| n.to_string())), k["candidates"][0]["accesskey"].as_str()) else { return Ok(None) };
    let Some(d) = json_of(c.http.get("https://lyrics.kugou.com/download").query(&[("ver", "1"), ("client", "pc"), ("id", id.as_str()), ("accesskey", key), ("fmt", "lrc")])).await? else { return Ok(None) };
    use base64::Engine;
    let text = base64::engine::general_purpose::STANDARD.decode(s(&d["content"])).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
    Ok(parse::any("KuGou", &text))
}

fn strip_tags(t: &str) -> String {
    static TAG: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"<[^>]+>").unwrap());
    TAG.replace_all(t, "").to_string()
}

// ── Musixmatch (its desktop app's API) ────────────────────────────────

const MXM: &str = "https://apic-desktop.musixmatch.com/ws/1.1";

pub async fn musixmatch(c: &Ctx, q: &Query) -> Answer {
    let cookie = "AWSELB=unknown; x-mxm-user-id=undefined; x-mxm-token-guid=undefined; mxm-encrypted-token=";
    let get = |path: &str, query: Vec<(&str, String)>| c.http.get(format!("{MXM}/{path}")).query(&query).header("Cookie", cookie).header("Accept", "application/json");
    let Some(t) = json_of(get("token.get", vec![("app_id", "web-desktop-app-v1.0".into())])).await? else { return Ok(None) };
    let Some(token) = t["message"]["body"]["user_token"].as_str().filter(|t| !t.is_empty() && !t.starts_with("UpgradeOnly")) else {
        return Err(format!("no token (status {})", t["message"]["header"]["status_code"]));
    };
    let base = |mut v: Vec<(&'static str, String)>| {
        v.push(("app_id", "web-desktop-app-v1.0".into()));
        v.push(("usertoken", token.to_string()));
        v
    };
    let term = format!("{} {}", parse::search_title(&q.title), q.artist);
    let Some(found) = json_of(get("track.search", base(vec![("q", term), ("page_size", "10".into()), ("page", "1".into()), ("f_has_lyrics", "1".into()), ("s_track_rating", "desc".into())]))).await? else { return Ok(None) };
    let tracks = found["message"]["body"]["track_list"].as_array().cloned().unwrap_or_default();
    let hit = parse::best(q, tracks.iter(), |t| (s(&t["track"]["track_name"]), s(&t["track"]["artist_name"]), num(&t["track"]["track_length"])));
    let Some(id) = hit.and_then(|h| h["track"]["track_id"].as_u64()) else { return Ok(None) };
    let Some(sub) = json_of(get("track.subtitle.get", base(vec![("track_id", id.to_string()), ("subtitle_format", "mxm".into())]))).await? else { return Ok(None) };
    if let Some(body) = sub["message"]["body"]["subtitle"]["subtitle_body"].as_str() {
        if let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(body) {
            let lines: Vec<Line> = rows.iter().filter_map(|r| Some(Line { start_ms: (num(&r["time"]["total"])? * 1000.0) as i64, words: s(&r["text"]) })).collect();
            if let Some(l) = parse::synced("Musixmatch", lines) {
                return Ok(Some(l));
            }
        }
    }
    let Some(plain) = json_of(get("track.lyrics.get", base(vec![("track_id", id.to_string())]))).await? else { return Ok(None) };
    let text = s(&plain["message"]["body"]["lyrics"]["lyrics_body"]);
    // Without an account the text stops part way with a notice: not worth showing.
    Ok(parse::plain("Musixmatch", text.split("*******").next().unwrap_or("")))
}

// ── Apple Music (through Paxsenix) ────────────────────────────────────

pub async fn apple_music(c: &Ctx, q: &Query) -> Answer {
    let term = format!("{} {}", parse::search_title(&q.title), q.artist);
    let Some(v) = json_of(c.http.get("https://itunes.apple.com/search").query(&[("term", term.as_str()), ("media", "music"), ("entity", "song"), ("limit", "10")])).await? else { return Ok(None) };
    let results = v["results"].as_array().cloned().unwrap_or_default();
    let Some(id) = parse::best(q, results.iter(), |r| (s(&r["trackName"]), s(&r["artistName"]), num(&r["trackTimeMillis"]).map(|m| m / 1000.0))).and_then(|r| r["trackId"].as_u64()) else { return Ok(None) };
    let Some(l) = json_of(c.http.get("https://lyrics.paxsenix.org/apple-music/lyrics").query(&[("id", id.to_string())])).await? else { return Ok(None) };
    if let Some(t) = l["ttmlContent"].as_str().filter(|t| !t.is_empty()) {
        if let Some(x) = parse::any("Apple Music", t) {
            return Ok(Some(x));
        }
    }
    for k in ["elrc", "elrcMultiPerson"] {
        if let Some(x) = l[k].as_str().and_then(|t| parse::any("Apple Music", t)) {
            return Ok(Some(x));
        }
    }
    let rows = l["content"].as_array().cloned().unwrap_or_default();
    let lines: Vec<Line> = rows
        .iter()
        .filter(|r| r["background"].as_bool() != Some(true))
        .filter_map(|r| {
            let words: String = r["text"].as_array()?.iter().map(|w| s(&w["text"])).collect();
            Some(Line { start_ms: num(&r["timestamp"])? as i64, words })
        })
        .collect();
    if l["type"] != "None" {
        if let Some(x) = parse::synced("Apple Music", lines) {
            return Ok(Some(x));
        }
    }
    Ok(l["plain"].as_str().and_then(|t| parse::plain("Apple Music", t)))
}

// ── BiniLyrics ────────────────────────────────────────────────────────

pub async fn binilyrics(c: &Ctx, q: &Query) -> Answer {
    let term = format!("{} {}", parse::search_title(&q.title), q.artist);
    let Some(v) = json_of(c.http.get("https://lyrics-api.binimum.org/getLyrics").query(&[("q", term.as_str())])).await? else { return Ok(None) };
    let results = v["results"].as_array().cloned().unwrap_or_default();
    let Some(hit) = parse::best(q, results.iter(), |r| (s(&r["track_name"]), s(&r["artist_name"]), num(&r["duration"]))) else { return Ok(None) };
    let url = s(&hit["lyricsUrl"]);
    if url.is_empty() {
        return Ok(None);
    }
    let url = if url.starts_with("http") { url } else { format!("https://lyrics-storage.binimum.org/{}", url.trim_start_matches('/')) };
    let Some(doc) = text_of(c.http.get(url)).await? else { return Ok(None) };
    Ok(parse::any("BiniLyrics", &doc))
}

// ── Letras.mus.br (synced where it has a video) ───────────────────────

pub async fn letras(c: &Ctx, q: &Query) -> Answer {
    let safe: String = format!("{} {}", parse::search_title(&q.title), q.artist).chars().map(|ch| if "+-!(){}[]^\"~*?:\\/".contains(ch) { ' ' } else { ch }).collect();
    let Some(raw) = text_of(c.http.get("https://solr.sscdn.co/letras/m1/").query(&[("q", safe.trim()), ("wt", "json"), ("callback", "LetrasSug")])).await? else { return Ok(None) };
    let body = raw.trim();
    let json = body.split_once('(').map(|(_, r)| r.trim_end().trim_end_matches(';').trim_end_matches(')')).unwrap_or(body);
    let v: Value = serde_json::from_str(json).map_err(|e| format!("bad JSON: {e}"))?;
    let docs: Vec<Value> = v["response"]["docs"].as_array().cloned().unwrap_or_default().into_iter().filter(|d| s(&d["t"]) == "2").collect();
    let Some(doc) = parse::best(q, docs.iter(), |d| (s(&d["txt"]), s(&d["art"]), None)) else { return Ok(None) };
    let page = format!("https://www.letras.mus.br/{}/{}/", s(&doc["dns"]), s(&doc["url"]));
    let Some(html) = text_of(c.http.get(&page).header("Accept-Language", "pt-BR,pt;q=0.9,en;q=0.8")).await? else { return Ok(None) };
    static OMQ: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)_omq\.push\(\['ui/lyric',\s*(\{.*?\})\s*,").unwrap());
    let Some(omq) = OMQ.captures(&html).and_then(|m| serde_json::from_str::<Value>(&m[1]).ok()) else { return Ok(None) };
    let (id, yt) = (s(&omq["ID"]), s(&omq["YoutubeID"]));
    if id.is_empty() || yt.is_empty() {
        return Ok(None);
    }
    let Some(sub) = json_of(c.http.get(format!("https://www.letras.mus.br/api/v2/subtitle/{id}/{yt}/")).header("Referer", &page).header("X-Requested-With", "XMLHttpRequest")).await? else { return Ok(None) };
    let Some(inner) = sub["Original"]["Subtitle"].as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()) else { return Ok(None) };
    let rows = inner.as_array().cloned().or_else(|| inner["subtitle"].as_array().cloned()).unwrap_or_default();
    let lines: Vec<Line> = rows.iter().filter_map(|r| Some(Line { start_ms: (num(&r[1])? * 1000.0) as i64, words: s(&r[0]) })).collect();
    Ok(parse::synced("Letras", lines))
}

// ── LiriQo (Kuwo, Migu, PetitLyrics, Apple Music, Musixmatch and more) ─

pub async fn liriqo(c: &Ctx, q: &Query) -> Answer {
    let mut query = vec![];
    match &q.video_id {
        Some(id) => query.push(("v", id.clone())),
        None => {
            query.push(("title", parse::search_title(&q.title)));
            query.push(("artist", q.artist.clone()));
            query.extend(dur(q).map(|d| ("duration", d)));
        }
    }
    let rb = c.http.get("https://api.liriqo-alfarrizi.my.id/v1/lyrics").query(&query).header("User-Agent", &c.ua).header("X-Client-ID", &c.client_id).timeout(Duration::from_secs(20));
    let r = rb.send().await.map_err(err)?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let v: Value = r.error_for_status().map_err(err)?.json().await.map_err(err)?;
    Ok(liriqo_answer(&v, q))
}

pub fn liriqo_answer(v: &Value, q: &Query) -> Option<Lyrics> {
    let theirs = num(&v["metadata"]["duration"]);
    if let (Some(a), Some(b)) = (theirs, q.secs()) {
        if (a - b).abs() > parse::LENGTH_TOLERANCE_S {
            return None;
        }
    }
    let mut tracks: Vec<&Value> = v["primary"].is_object().then_some(&v["primary"]).into_iter().collect();
    tracks.extend(v["tracks"].as_array().into_iter().flatten());
    let name = |t: &Value| {
        let up = s(&t["upstreamProvider"]);
        if up.is_empty() { format!("LiriQo ({})", s(&t["provider"])) } else { format!("LiriQo ({up})") }
    };
    for t in &tracks {
        let lines: Vec<Line> = t["timed"].as_array().into_iter().flatten().filter_map(|l| Some(Line { start_ms: num(&l["start"])? as i64, words: s(&l["text"]) })).collect();
        if let Some(l) = parse::synced(&name(t), lines) {
            return Some(l);
        }
    }
    tracks.iter().find_map(|t| t["plain"].as_str().and_then(|p| parse::plain(&name(t), p)))
}

// ── Megalobiz (LRC files people made) ─────────────────────────────────

pub async fn megalobiz(c: &Ctx, q: &Query) -> Answer {
    let term = format!("{} {}", parse::search_title(&q.title), q.artist);
    let Some(html) = text_of(c.http.get("https://www.megalobiz.com/search/all").query(&[("qry", term.as_str()), ("searchButton.x", "0"), ("searchButton.y", "0")])).await? else { return Ok(None) };
    static LINK: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r#"(?s)<a[^>]*href="(/lrc/maker/[^"]+)"[^>]*>(.*?)</a>"#).unwrap());
    let links: Vec<(String, String)> = LINK.captures_iter(&html).map(|c| (c[1].to_string(), parse::entities(&strip_tags(&c[2])))).collect();
    // Shown as "Title by Artist".
    let hit = parse::best(q, links.into_iter(), |(_, text)| {
        let (t, a) = text.rsplit_once(" by ").unwrap_or((text, ""));
        (t.trim().to_string(), a.trim().to_string(), None)
    });
    let Some((href, _)) = hit else { return Ok(None) };
    let id = href.rsplit('.').next().unwrap_or("");
    let Some(page) = text_of(c.http.get(format!("https://www.megalobiz.com{href}"))).await? else { return Ok(None) };
    let re = regex::Regex::new(&format!(r#"(?s)<div[^>]*id="lrc_{}_details"[^>]*>(.*?)</div>"#, regex::escape(id))).map_err(err)?;
    let Some(m) = re.captures(&page) else { return Ok(None) };
    let text = parse::entities(&m[1].replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n"));
    Ok(parse::synced("Megalobiz", parse::lrc(&strip_tags(&text))))
}

// ── Plain text only ───────────────────────────────────────────────────

pub async fn genius(c: &Ctx, q: &Query) -> Answer {
    let term = format!("{} {}", parse::search_title(&q.title), q.artist);
    let Some(v) = json_of(c.http.get("https://genius.com/api/search/multi").query(&[("per_page", "5"), ("q", term.as_str())])).await? else { return Ok(None) };
    let mut songs = vec![];
    for sec in v["response"]["sections"].as_array().into_iter().flatten() {
        for h in sec["hits"].as_array().into_iter().flatten().filter(|h| h["type"] == "song") {
            songs.push(h["result"].clone());
        }
    }
    let Some(song) = parse::best(q, songs.iter(), |r| (s(&r["title"]), s(&r["primary_artist"]["name"]), None)) else { return Ok(None) };
    let Some(html) = text_of(c.http.get(s(&song["url"]))).await? else { return Ok(None) };
    Ok(parse::plain("Genius", &genius_text(&html)))
}

/// The text of a Genius page's lyric containers.
pub fn genius_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find("data-lyrics-container=\"true\"") {
        let after = &rest[i..];
        let Some(open_end) = after.find('>') else { break };
        let body = &after[open_end + 1..];
        // The container's own </div>: count nested divs.
        let (mut depth, mut end, mut pos) = (1, body.len(), 0);
        while pos < body.len() {
            let next_open = body[pos..].find("<div").map(|x| x + pos);
            let next_close = body[pos..].find("</div>").map(|x| x + pos);
            match (next_open, next_close) {
                (Some(o), Some(cl)) if o < cl => {
                    depth += 1;
                    pos = o + 4;
                }
                (_, Some(cl)) => {
                    depth -= 1;
                    pos = cl + 6;
                    if depth == 0 {
                        end = cl;
                        break;
                    }
                }
                _ => break,
            }
        }
        let chunk = body[..end].replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n");
        // Genius puts headers ("[Verse 1]") and annotations' buttons inside.
        let text = parse::entities(&strip_tags(&chunk));
        for line in text.lines() {
            let l = line.trim();
            if !(l.starts_with('[') && l.ends_with(']')) {
                out.push_str(l);
                out.push('\n');
            }
        }
        rest = &body[end.min(body.len())..];
    }
    out
}

pub async fn lyrics_ovh(c: &Ctx, q: &Query) -> Answer {
    let artist = crate::lyrics::first_artist(&q.artist);
    let url = format!("https://api.lyrics.ovh/v1/{}/{}", urlencode(&artist), urlencode(&parse::search_title(&q.title)));
    let Some(v) = json_of(c.http.get(url)).await? else { return Ok(None) };
    Ok(v["lyrics"].as_str().and_then(|t| parse::plain("lyrics.ovh", t)))
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q() -> Query {
        Query { title: "Dynamite".into(), artist: "BTS".into(), album: String::new(), duration_ms: 199_000, video_id: None }
    }

    #[test]
    fn liriqo_answers_are_read() {
        let v = json!({"metadata": {"duration": 199}, "primary": {"provider": "netease", "upstreamProvider": "NetEase Cloud Music",
            "timed": [{"id": 0, "text": "Cos ah ah", "start": 1000, "end": 3000}, {"id": 1, "text": "I'm in the stars tonight", "start": 4000, "end": 6000}]}, "tracks": []});
        let l = liriqo_answer(&v, &q()).unwrap();
        assert_eq!((l.mode.as_str(), l.source.as_str(), l.synced[1].start_ms), ("synced", "LiriQo (NetEase Cloud Music)", 4000));
        assert!(liriqo_answer(&json!({"metadata": {"duration": 150}, "primary": v["primary"].clone()}), &q()).is_none(), "another cut");
    }

    #[test]
    fn lyricsplus_answers_are_read() {
        let v = json!({"type": "Line", "metadata": {"totalDuration": "3:19.000"}, "lyrics": [{"time": 1200, "duration": 900, "text": "a"}, {"time": 2500, "duration": 900, "text": "b"}]});
        assert_eq!(lyricsplus_answer(&v, &q()).unwrap().synced[0].start_ms, 1200);
    }

    #[test]
    fn youtube_timed_lyrics_are_read() {
        let v = json!({"contents": {"lyricsData": {"timedLyricsData": [
            {"lyricLine": "First", "cueRange": {"startTimeMilliseconds": "1200"}}, {"lyricLine": "Second", "cueRange": {"startTimeMilliseconds": "3400"}}, {"lyricLine": "Source: Musixmatch"}]}}});
        assert_eq!(ytm_timed(&v).len(), 2);
        let next = json!({"tabs": [{"endpoint": {"browseEndpoint": {"browseId": "MPLYt_x", "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_TRACK_LYRICS"}}}}}]});
        assert_eq!(lyrics_browse_id(&next).as_deref(), Some("MPLYt_x"));
    }

    #[test]
    fn genius_pages_lose_their_section_names() {
        let html = r#"<div data-lyrics-container="true" class="x">[Verse 1]<br/>Line <i>one</i><br/><div class="ann">Line two</div></div><div>other</div>"#;
        assert_eq!(genius_text(html), "Line one\nLine two\n");
    }

    #[test]
    fn netease_credits_are_dropped() {
        let t = "{\"t\":0,\"c\":[{\"tx\":\"作词\"}]}\n[00:01.00]a\n[00:02.00]b";
        assert_eq!(parse::any("N", &netease_clean(t)).unwrap().synced.len(), 2);
    }
}
