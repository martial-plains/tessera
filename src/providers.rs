use crate::library::{self as lib, Res};
use lofty::{prelude::*, probe::Probe, tag::ItemKey};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{collections::HashSet, env, io::{Cursor, Read}, path::{Path, PathBuf},
    sync::{mpsc, LazyLock, Mutex, OnceLock}, thread, time::{Duration, Instant}};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS art_cache(key TEXT PRIMARY KEY, kind TEXT, bytes BLOB, tried INTEGER);
CREATE TABLE IF NOT EXISTS artist_facts(name TEXT PRIMARY KEY, data TEXT, tried INTEGER);
CREATE TABLE IF NOT EXISTS lb_picks(user_id INTEGER PRIMARY KEY, data TEXT, tried INTEGER);
CREATE TABLE IF NOT EXISTS apple_ids(recording_id INTEGER, storefront TEXT, apple_id TEXT, tried INTEGER, PRIMARY KEY(recording_id, storefront));
CREATE TABLE IF NOT EXISTS artist_more(name TEXT PRIMARY KEY, data TEXT, tried INTEGER);
CREATE TABLE IF NOT EXISTS song_about(key TEXT PRIMARY KEY, text TEXT, tried INTEGER);
CREATE TABLE IF NOT EXISTS artist_info(name TEXT PRIMARY KEY, bio TEXT, source TEXT, tried INTEGER);
CREATE TABLE IF NOT EXISTS remotes(id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT, url TEXT, user TEXT, secret TEXT);
-- What an admin calls each folder, server or item.
CREATE TABLE IF NOT EXISTS names(source TEXT PRIMARY KEY, name TEXT, type TEXT);
";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(20))
        .user_agent("Tessera/0.5 (self-hosted music library)").build()
}

fn service(host: &str) -> String {
    match env::var("CRATE_META_URL") { Ok(root) => format!("{root}/{host}"), Err(_) => format!("https://{host}") }
}

fn get_json(host: &str, path: &str, query: &[(&str, &str)]) -> Res<Value> { get_json_with(host, path, query, &[]) }

fn get_json_with(host: &str, path: &str, query: &[(&str, &str)], headers: &[(&str, &str)]) -> Res<Value> {
    let mut r = agent().get(&format!("{}{path}", service(host)));
    for (k, v) in headers { r = r.set(k, v) }
    for (k, v) in query { r = r.query(k, v) }
    Ok(r.call()?.into_json()?)
}

fn musicbrainz(path: &str, query: &str) -> Res<Value> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = *last { thread::sleep(Duration::from_millis(1100).saturating_sub(t.elapsed())) }
        *last = Some(Instant::now());
    }
    get_json("musicbrainz.org", path, &[("query", query), ("fmt", "json"), ("limit", "3")])
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', " ").replace('"', " "))
}

fn key_for(db: &Connection, name: &str) -> Option<String> {
    db.query_row("SELECT IFNULL(config,'') FROM providers WHERE name=?", [name], |r| r.get::<_, String>(0)).optional().ok().flatten()
        .map(|saved| crate::secrets::reveal(&saved))
}

fn same(a: &str, b: &str) -> bool {
    let n = |s: &str| lib::song_key("", s);
    n(a) == n(b)
}

fn image(url: &str) -> Option<(&'static str, Vec<u8>)> {
    if !url.starts_with("http") { return None }
    let url = match env::var("CRATE_META_URL") {
        Ok(root) => format!("{root}/{}", url.split_once("://")?.1),
        Err(_) => url.to_string(),
    };
    let mut bytes = Vec::new();
    agent().get(&url).call().ok()?.into_reader().take(8_000_000).read_to_end(&mut bytes).ok()?;
    crate::meta::image_type(&bytes).map(|kind| (kind, bytes))
}

fn artist_mbid(artist: &str) -> Option<String> {
    let v = musicbrainz("/ws/2/artist/", &format!("artist:{}", quoted(artist))).ok()?;
    v["artists"].as_array()?.iter().find(|a| same(a["name"].as_str().unwrap_or(""), artist))
        .and_then(|a| a["id"].as_str().map(String::from))
}

pub const SOURCES: [&str; 7] = ["Cover Art Archive", "iTunes artwork", "fanart.tv", "Deezer", "Wikipedia", "TheAudioDB", "Last.fm"];

pub fn order(db: &Connection) -> Vec<String> {
    let mut on: Vec<String> = SOURCES.iter().filter(|n| key_for(db, n).is_some()).map(|n| n.to_string()).collect();
    on.extend(crate::addons::metadata_ids(db).into_iter().map(|id| format!("addon:{id}")));
    let saved: Vec<String> = key_for_kind(db, "order", "metadata").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut out: Vec<String> = saved.into_iter().filter(|n| on.contains(n)).collect();
    out.dedup();
    for n in on { if !out.contains(&n) { out.push(n) } }
    out
}

fn key_for_kind(db: &Connection, kind: &str, name: &str) -> Option<String> {
    db.query_row("SELECT IFNULL(config,'') FROM providers WHERE kind=? AND name=?", [kind, name], |r| r.get::<_, String>(0)).optional().ok().flatten()
}

pub fn save_order(db: &Connection, names: &[String]) -> Res<()> {
    let known = order(db);
    let clean: Vec<&String> = names.iter().filter(|n| known.contains(n)).collect();
    db.execute("INSERT OR REPLACE INTO providers(kind,name,config) VALUES('order','metadata',?)", [serde_json::to_string(&clean)?])?;
    db.execute("DELETE FROM art_cache", [])?;
    db.execute("DELETE FROM artist_info", [])?;
    Ok(())
}

fn album_cover(db: &Connection, artist: &str, album: &str) -> Option<(&'static str, Vec<u8>)> {
    order(db).iter().find_map(|src| cover_from(db, src, artist, album))
}

fn cover_from(db: &Connection, src: &str, artist: &str, album: &str) -> Option<(&'static str, Vec<u8>)> {
    if let Some(id) = src.strip_prefix("addon:") {
        return crate::addons::lookup(db, id, "cover", &json!({ "artist": artist, "album": album })).and_then(|v| v["url"].as_str().and_then(image));
    }
    match src {
        "Cover Art Archive" => {
            let q = format!("release:{} AND artist:{}", quoted(album), quoted(artist));
            for r in musicbrainz("/ws/2/release/", &q).ok().and_then(|v| v["releases"].as_array().cloned()).unwrap_or_default() {
                if let Some(found) = r["id"].as_str().and_then(|id| image(&format!("https://coverartarchive.org/release/{id}/front-500"))) { return Some(found) }
            }
            None
        }
        "iTunes artwork" => {
            let term = format!("{artist} {album}");
            let v = get_json("itunes.apple.com", "/search", &[("entity", "album"), ("limit", "5"), ("term", &term)]).unwrap_or_default();
            let hit = v["results"].as_array().into_iter().flatten()
                .find(|r| same(r["artistName"].as_str().unwrap_or(""), artist) && same(r["collectionName"].as_str().unwrap_or(""), album));
            hit.and_then(|r| r["artworkUrl100"].as_str()).and_then(|u| image(&u.replace("100x100", "600x600")))
        }
        "Deezer" => {
            let q = format!("artist:{} album:{}", quoted(artist), quoted(album));
            let v = get_json("api.deezer.com", "/search/album", &[("q", &q), ("limit", "5")]).unwrap_or_default();
            let hit = v["data"].as_array().into_iter().flatten()
                .find(|r| same(r["title"].as_str().unwrap_or(""), album) && same(r["artist"]["name"].as_str().unwrap_or(""), artist));
            hit.and_then(|r| r["cover_xl"].as_str()).and_then(image)
        }
        "TheAudioDB" => {
            let key = key_for(db, "TheAudioDB")?;
            let key = if key.is_empty() { "123".to_string() } else { key }; // their free key
            let v = get_json("www.theaudiodb.com", &format!("/api/v1/json/{}/searchalbum.php", clean_key(&key)), &[("s", artist), ("a", album)]).unwrap_or_default();
            v["album"][0]["strAlbumThumb"].as_str().and_then(image)
        }
        "Last.fm" => {
            let key = key_for(db, "Last.fm").filter(|k| !k.is_empty())?;
            let v = get_json("ws.audioscrobbler.com", "/2.0/", &[("method", "album.getinfo"), ("api_key", &key), ("artist", artist), ("album", album), ("format", "json")]).unwrap_or_default();
            let url = v["album"]["image"].as_array().and_then(|a| a.iter().rev().find_map(|i| i["#text"].as_str().filter(|s| !s.is_empty())));
            url.and_then(image)
        }
        _ => None,
    }
}

fn wiki_page(name: &str) -> Option<Value> {
    let title: String = name.replace(' ', "_").bytes().map(|b| if b.is_ascii_alphanumeric() || b"_-.()".contains(&b) {
        (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    for page in [title.clone(), format!("{title}_(band)"), format!("{title}_(musician)")] {
        let v = get_json("en.wikipedia.org", &format!("/api/rest_v1/page/summary/{page}"), &[]).unwrap_or_default();
        let about = v["description"].as_str().unwrap_or("").to_lowercase();
        let musical = ["singer", "band", "musician", "rapper", "composer", "duo", "group", "dj", "producer", "artist", "orchestra"]
            .iter().any(|w| about.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w));
        if musical && v["type"] != "disambiguation" { return Some(v) }
    }
    None
}

fn deezer(kind: &str, query: &str, name: &str, field: &str, picture: &str) -> Option<(&'static str, Vec<u8>)> {
    let v = get_json("api.deezer.com", &format!("/search/{kind}"), &[("q", query), ("limit", "5")]).ok()?;
    let hit = v["data"].as_array()?.iter().find(|r| same(r[field].as_str().unwrap_or(""), name))?;
    hit[picture].as_str().and_then(image)
}

fn clean_key(key: &str) -> String {
    key.chars().filter(char::is_ascii_alphanumeric).collect()
}

fn artist_photo(db: &Connection, artist: &str) -> Option<(&'static str, Vec<u8>)> {
    order(db).iter().find_map(|src| photo_from(db, src, artist))
}

fn photo_from(db: &Connection, src: &str, artist: &str) -> Option<(&'static str, Vec<u8>)> {
    if let Some(id) = src.strip_prefix("addon:") {
        return crate::addons::lookup(db, id, "photo", &json!({ "artist": artist })).and_then(|v| v["url"].as_str().and_then(image));
    }
    match src {
        "fanart.tv" => {
            let key = key_for(db, "fanart.tv").filter(|k| !k.is_empty())?;
            let id = artist_mbid(artist)?;
            let v = get_json("webservice.fanart.tv", &format!("/v3/music/{id}"), &[("api_key", &key)]).unwrap_or_default();
            v["artistthumb"][0]["url"].as_str().and_then(image)
        }
        "Deezer" => deezer("artist", &quoted(artist), artist, "name", "picture_xl"),
        "Wikipedia" => {
            let page = wiki_page(artist)?;
            page["thumbnail"]["source"].as_str().or_else(|| page["originalimage"]["source"].as_str()).and_then(image)
        }
        "TheAudioDB" => {
            let key = key_for(db, "TheAudioDB")?;
            let key = if key.is_empty() { "123".to_string() } else { key };
            let v = get_json("www.theaudiodb.com", &format!("/api/v1/json/{}/search.php", clean_key(&key)), &[("s", artist)]).unwrap_or_default();
            v["artists"][0]["strArtistThumb"].as_str().and_then(image)
        }
        _ => None,
    }
}

enum Job { Album(String, String), Artist(String) }

pub fn album_key(artist: &str, album: &str) -> String { format!("al|{artist}|{album}") }
pub fn artist_key(artist: &str) -> String { format!("ar|{artist}") }

pub fn cached_art(db: &Connection, db_path: &Path, artist: &str, album: Option<&str>) -> Res<Option<(String, Vec<u8>)>> {
    let key = album.map_or_else(|| artist_key(artist), |a| album_key(artist, a));
    let row: Option<(String, Vec<u8>, bool)> = db.query_row(
        "SELECT kind, bytes, tried > strftime('%s','now') - 604800 FROM art_cache WHERE key=?", [&key],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
    match row {
        Some((kind, bytes, _)) if !kind.is_empty() => return Ok(Some((kind, bytes))),
        Some((_, _, true)) => return Ok(None),
        _ => {}
    }
    if artist.is_empty() || album == Some("") { return Ok(None) }
    queue(db_path, key, album.map_or_else(|| Job::Artist(artist.into()), |a| Job::Album(artist.into(), a.into())));
    Ok(None)
}

fn queue(db_path: &Path, key: String, job: Job) {
    static WAITING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    static WORKER: OnceLock<Mutex<mpsc::Sender<(String, Job)>>> = OnceLock::new();
    let waiting = || WAITING.lock().unwrap_or_else(|e| e.into_inner());
    if !waiting().insert(key.clone()) { return }
    let sender = WORKER.get_or_init(|| {
        let (send, receive) = mpsc::channel::<(String, Job)>();
        let path = db_path.to_path_buf();
        thread::spawn(move || for (key, job) in receive {
            let _ = std::panic::catch_unwind(|| -> Res<()> {
                let db = lib::open(&path)?;
                let found = match &job { Job::Album(a, b) => album_cover(&db, a, b), Job::Artist(a) => artist_photo(&db, a) };
                let any: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM providers WHERE name IN \
                    ('Cover Art Archive','iTunes artwork','TheAudioDB','Last.fm','fanart.tv','Deezer','Wikipedia')) OR EXISTS(SELECT 1 FROM providers WHERE kind='addon')", [], |r| r.get(0))?;
                if any {
                    let (kind, bytes) = found.unwrap_or(("", Vec::new()));
                    db.execute("INSERT OR REPLACE INTO art_cache VALUES(?,?,?,strftime('%s','now'))", params![key, kind, bytes])?;
                }
                Ok(())
            });
            waiting().remove(&key);
        });
        Mutex::new(send)
    });
    let _ = sender.lock().unwrap_or_else(|e| e.into_inner()).send((key, job));
}

pub fn artist_info(db_path: &Path, name: &str) -> Res<Value> {
    let db = lib::open(db_path)?;
    if let Some(v) = db.query_row("SELECT bio, source FROM artist_info WHERE name=? AND (bio!='' OR tried > strftime('%s','now') - 86400)",
        [name], |r| Ok(json!({ "bio": r.get::<_, String>(0)?, "source": r.get::<_, String>(1)? }))).optional()? { return Ok(v) }
    let mut found: Option<(String, String)> = None;
    let mut asked = false;
    for src in order(&db) {
        let text = if let Some(id) = src.strip_prefix("addon:") {
            if !crate::addons::provides(&db, id, "bio") { continue }
            asked = true;
            crate::addons::lookup(&db, id, "bio", &json!({ "artist": name })).and_then(|v| v["text"].as_str().map(String::from))
                .map(|t| (t, crate::addons::name_of(id)))
        } else {
            match src.as_str() {
                "Wikipedia" => { asked = true; wiki_page(name).and_then(|v| v["extract"].as_str().map(String::from)).map(|t| (t, src.clone())) }
                "TheAudioDB" => {
                    asked = true;
                    let key = key_for(&db, "TheAudioDB").unwrap_or_default();
                    let key = if key.is_empty() { "123".to_string() } else { key };
                    let v = get_json("www.theaudiodb.com", &format!("/api/v1/json/{}/search.php", clean_key(&key)), &[("s", name)]).unwrap_or_default();
                    v["artists"][0]["strBiographyEN"].as_str().filter(|s| !s.is_empty()).map(|s| (s.to_string(), src.clone()))
                }
                "Last.fm" => match key_for(&db, "Last.fm").filter(|k| !k.is_empty()) {
                    Some(key) => {
                        asked = true;
                        let v = get_json("ws.audioscrobbler.com", "/2.0/", &[("method", "artist.getinfo"), ("api_key", &key), ("artist", name), ("format", "json")]).unwrap_or_default();
                        v["artist"]["bio"]["summary"].as_str().map(|s| s.split("<a ").next().unwrap_or("").trim().to_string())
                            .filter(|s| !s.is_empty()).map(|s| (s, src.clone()))
                    }
                    None => None,
                },
                _ => None,
            }
        };
        if text.is_some() { found = text; break }
    }
    let (bio, source) = found.map_or((String::new(), String::new()), |(b, s)| (b.chars().take(900).collect(), s));
    if asked {
        db.execute("INSERT OR REPLACE INTO artist_info VALUES(?,?,?,strftime('%s','now'))", params![name, bio, source])?;
    }
    Ok(json!({ "bio": bio, "source": source }))
}

pub fn fill_genres(db_path: PathBuf) {
    thread::spawn(move || {
        let task_id = {
            let mut s = lib::status();
            if s.running { return }
            s.running = true;
            s.errors.clear();
            match crate::tasks::start(&db_path, "fill_genres", "Fill missing genres", "Starting genre lookup") {
                Ok(id) => Some(id),
                Err(e) => { eprintln!("Could not record genre lookup task: {e}"); None }
            }
        };
        let run = || -> Res<()> {
            let db = lib::open(&db_path)?;
            let artists: Vec<String> = db.prepare("SELECT DISTINCT artist FROM recordings WHERE genre='' AND artist!=''")?
                .query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
            for (i, artist) in artists.iter().enumerate() {
                if task_id.is_some_and(|id| crate::tasks::cancelled(&db_path, id)) { return Err("Cancelled by administrator".into()) }
                let message = format!("Looking up genres… {} of {} artists", i + 1, artists.len());
                lib::status().text = message.clone();
                if i % 10 == 0 { if let Some(id) = task_id { crate::tasks::update(&db_path, id, &message); } }
                let v = musicbrainz("/ws/2/artist/", &format!("artist:{}", quoted(artist))).unwrap_or_default();
                let top = v["artists"].as_array().into_iter().flatten()
                    .find(|a| same(a["name"].as_str().unwrap_or(""), artist))
                    .and_then(|a| a["tags"].as_array()).and_then(|t| t.iter().max_by_key(|t| t["count"].as_i64()))
                    .and_then(|t| t["name"].as_str());
                if let Some(genre) = top {
                    db.execute("UPDATE recordings SET genre=? WHERE artist=? AND genre=''", [genre, artist.as_str()])?;
                }
            }
            Ok(())
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run().map_err(|e| e.to_string())));
        let mut s = lib::status();
        s.running = false;
        let result = match result {
            Ok(result) => result,
            Err(_) => Err("Genre lookup stopped unexpectedly".to_string()),
        };
        if let Err(e) = &result { s.errors.push(e.clone()) }
        drop(s);
        if let Some(id) = task_id {
            let cancelled = result.as_ref().is_err_and(|e| e == "Cancelled by administrator");
            let message = if cancelled { "Cancelled by administrator".to_string() } else { result.as_ref().map(|_| "Genre lookup completed".to_string()).unwrap_or_else(Clone::clone) };
            let status = if cancelled { "cancelled" } else if result.is_ok() { "completed" } else { "failed" };
            crate::tasks::finish(&db_path, id, status, &message);
        }
    });
}

pub fn sveriges_radio() -> Res<Value> {
    let v = get_json("api.sr.se", "/api/v2/channels", &[("format", "json"), ("pagination", "false")])?;
    let stations: Vec<Value> = v["channels"].as_array().into_iter().flatten().filter_map(|c| {
        Some(json!({ "name": c["name"].as_str()?, "url": c["liveaudio"]["url"].as_str()?,
                     "detail": c["tagline"].as_str().unwrap_or("Sveriges Radio") }))
    }).collect();
    Ok(json!({ "stations": stations }))
}

pub fn tunein(term: &str) -> Res<Value> {
    let v = get_json("opml.radiotime.com", "/Search.ashx", &[("query", term), ("render", "json"), ("types", "station")])?;
    let stations: Vec<Value> = v["body"].as_array().into_iter().flatten().filter(|s| s["type"] == "audio").filter_map(|s| {
        Some(json!({ "name": s["text"].as_str()?, "url": s["URL"].as_str()?, "detail": s["subtext"].as_str().unwrap_or("TuneIn"), "tunein": true }))
    }).take(40).collect();
    Ok(json!({ "stations": stations }))
}

pub fn tunein_stream(url: &str) -> Res<String> {
    let host = url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("");
    if host != "opml.radiotime.com" { return Err("That is not a TuneIn station".into()) }
    let url = match env::var("CRATE_META_URL") { Ok(root) => format!("{root}/{}", url.split_once("://").unwrap().1), Err(_) => url.into() };
    let mut text = String::new();
    agent().get(&url).call()?.into_reader().take(20_000).read_to_string(&mut text)?;
    let first = text.lines().map(str::trim).find(|l| l.starts_with("http")).ok_or("That station has no stream")?;
    crate::radio::resolve(first)
}

pub struct Remote { pub kind: String, pub url: String, pub user: String, pub secret: String }

pub fn remote(db: &Connection, id: i64) -> Res<Remote> {
    Ok(db.query_row("SELECT kind,url,user,secret FROM remotes WHERE id=?", [id],
        |r| Ok(Remote { kind: r.get(0)?, url: r.get(1)?, user: r.get(2)?, secret: crate::secrets::reveal(&r.get::<_, String>(3)?) }))?)
}

fn origin(url: &str) -> &str {
    let start = url.find("://").map_or(0, |i| i + 3);
    &url[..url[start..].find('/').map_or(url.len(), |i| start + i)]
}

impl Remote {
    pub fn is_subsonic(&self) -> bool { self.kind == "Bandcamp" || self.kind == "Subsonic" }
    pub fn request(&self, method: &str, url: &str) -> ureq::Request {
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(60)).redirects(0).build();
        let r = agent.request(method, url);
        if self.kind == "Plex Media Server library" {
            r.set("X-Plex-Token", &self.secret).set("Accept", "application/json")
        } else if self.kind == "Jellyfin" {
            let token = if self.user.is_empty() { self.secret.clone() } else { jellyfin_token(self).unwrap_or_default() };
            r.set("X-Emby-Token", &token).set("Accept", "application/json")
        } else if self.user.is_empty() && self.secret.is_empty() {
            r
        } else {
            use base64::Engine;
            let login = base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", self.user, self.secret));
            r.set("Authorization", &format!("Basic {login}"))
        }
    }
}

pub fn test(r: &Remote) -> Res<()> {
    let answer = match r.kind.as_str() {
        "WebDAV" => r.request("PROPFIND", &r.url).set("Depth", "0").call(),
        "Bandcamp" | "Subsonic" => r.subsonic(&format!("{}/ping.view", r.url)).call(),
        "Jellyfin" => {
            if !r.user.is_empty() { JF_TOKENS.lock().unwrap_or_else(|e| e.into_inner()).clear(); jellyfin_token(r)?; }
            r.request("GET", &format!("{}/System/Info", r.url)).call()
        }
        _ => r.request("GET", &format!("{}/library/sections", r.url)).call(),
    };
    match answer {
        Ok(a) if r.is_subsonic() => {
            if a.into_json::<Value>()?["subsonic-response"]["status"] == "ok" { Ok(()) } else { Err("The user name or password was refused".into()) }
        }
        Ok(a) if a.status() < 300 => Ok(()),
        Ok(a) => Err(format!("The server answered with {}", a.status()).into()),
        Err(ureq::Error::Status(401 | 403, _)) => Err("The sign-in was refused".into()),
        Err(ureq::Error::Status(code, _)) => Err(format!("The server answered with error {code}").into()),
        Err(_) => Err("Could not reach that address".into()),
    }
}

pub fn same_server(a: &str, b: &str) -> bool { origin(a) == origin(b) }

fn plex_headers(r: ureq::Request, client: &str) -> ureq::Request {
    r.set("Accept", "application/json")
     .set("X-Plex-Product", "Tessera")
     .set("X-Plex-Client-Identifier", client)
     .set("X-Plex-Version", env!("CARGO_PKG_VERSION"))
     .set("X-Plex-Platform", std::env::consts::OS)
     .set("X-Plex-Device", "Tessera")
}

pub fn plex_pin_start() -> Res<Value> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| "Could not create a Plex sign-in id")?;
    let client: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let req = plex_headers(agent().post("https://plex.tv/api/v2/pins?strong=true"), &client);
    let v: Value = req.call().map_err(|e| format!("Could not contact Plex: {e}"))?.into_json()?;
    let id = v["id"].as_i64().ok_or("Plex did not return a sign-in id")?;
    let code = v["code"].as_str().ok_or("Plex did not return a sign-in code")?.to_string();
    let auth_url = format!(
        "https://app.plex.tv/auth#?clientID={client}&code={code}&context%5Bdevice%5D%5Bproduct%5D=Tessera&context%5Bdevice%5D%5Bplatform%5D=Web&context%5Bdevice%5D%5Bdevice%5D=Tessera"
    );
    Ok(json!({ "id": id, "code": code, "client": client, "url": auth_url }))
}

pub fn plex_pin_check(id: i64, code: &str, client: &str) -> Res<Value> {
    let req = plex_headers(agent().get(&format!("https://plex.tv/api/v2/pins/{id}")), client).query("code", code);
    let v: Value = req.call().map_err(|e| format!("Could not contact Plex: {e}"))?.into_json()?;
    let token = v["authToken"].as_str().unwrap_or("").trim().to_string();
    if token.is_empty() { return Ok(json!({ "done": false })); }
    let servers = plex_resources(&token, client).unwrap_or_default();
    Ok(json!({ "done": true, "token": token, "servers": servers }))
}

fn plex_resources(token: &str, client: &str) -> Res<Vec<Value>> {
    let req = plex_headers(agent().get("https://plex.tv/api/v2/resources"), client)
        .query("includeHttps", "1").query("includeRelay", "0").query("includeIPv6", "1")
        .set("X-Plex-Token", token);
    let list: Vec<Value> = req.call()?.into_json()?;
    let mut out = Vec::new();
    for item in list {
        let provides = item["provides"].as_str().unwrap_or("");
        if !provides.split(',').any(|p| p.trim() == "server") { continue; }
        let name = item["name"].as_str().unwrap_or("Plex server").to_string();
        let owned = item["owned"].as_bool().unwrap_or(false);
        let mut conns: Vec<Value> = Vec::new();
        if let Some(arr) = item["connections"].as_array() {
            for c in arr {
                let uri = c["uri"].as_str().unwrap_or("").to_string();
                if uri.is_empty() { continue; }
                let local = c["local"].as_bool().unwrap_or(false);
                let relay = c["relay"].as_bool().unwrap_or(false);
                if relay { continue; }
                conns.push(json!({ "uri": uri, "local": local }));
            }
        }
        // prefer local non-relay, then https, then others
        conns.sort_by_key(|c| (if c["local"].as_bool()==Some(true) { 0 } else { 1 }, if c["uri"].as_str().unwrap_or("").starts_with("https") { 0 } else { 1 }));
        if !conns.is_empty() {
            out.push(json!({ "name": name, "owned": owned, "connections": conns, "best": conns[0]["uri"].as_str().unwrap_or("") }));
        }
    }
    Ok(out)
}

pub fn bandcamp_address() -> String {
    format!("{}/api/subsonic", service("bandcamp.com"))
}

impl Remote {
    pub fn stream(&self, url: &str, range: Option<&str>) -> Res<ureq::Response> {
        let with_range = |r: ureq::Request| match range { Some(x) => r.set("Range", x), None => r };
        if self.kind == "Jellyfin" && !self.user.is_empty() {
            return match with_range(self.request("GET", url)).call() {
                Err(ureq::Error::Status(401, _)) => { JF_TOKENS.lock().unwrap_or_else(|e| e.into_inner()).clear(); Ok(with_range(self.request("GET", url)).call()?) }
                other => Ok(other?),
            };
        }
        if self.kind == "Add-on" {
            let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(60)).redirects(5).build();
            return Ok(with_range(agent.get(url)).call()?);
        }
        if !self.is_subsonic() { return Ok(with_range(self.request("GET", url)).call()?) }
        let first = with_range(self.subsonic(url)).call()?;
        if !(300..400).contains(&first.status()) { return Ok(first) }
        let next = first.header("Location").filter(|l| l.starts_with("http")).ok_or("The server gave no file address")?;
        Ok(with_range(ureq::AgentBuilder::new().timeout_read(Duration::from_secs(60)).build().get(next)).call()?)
    }

    pub fn subsonic(&self, url: &str) -> ureq::Request {
        use md5::{Digest, Md5};
        let mut bytes = [0u8; 8];
        let _ = getrandom::getrandom(&mut bytes);
        let salt: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let token: String = Md5::digest(format!("{}{salt}", self.secret)).iter().map(|b| format!("{b:02x}")).collect();
        self.request("GET", url).query("u", &self.user).query("t", &token).query("s", &salt)
            .query("v", "1.16.1").query("c", "Tessera").query("f", "json")
    }
}

fn subsonic_tracks(r: &Remote) -> Res<Vec<(String, lib::Track)>> {
    let get = |method: &str, query: &[(&str, &str)]| -> Res<Value> {
        let mut ask = r.subsonic(&format!("{}/{method}.view", r.url));
        for (k, v) in query { ask = ask.query(k, v) }
        let answer = ask.call().map_err(|_| "The server did not accept the request. Check the user name and password")?;
        let v: Value = answer.into_json().map_err(|_| "The server sent an empty answer")?;
        let body = v["subsonic-response"].clone();
        if body["status"] != "ok" { return Err(body["error"]["message"].as_str().unwrap_or("The server refused").into()) }
        Ok(body)
    };
    let (mut albums, mut offset) = (Vec::new(), 0);
    let mut seen = HashSet::new();
    while offset < 20_000 {
        let page = get("getAlbumList2", &[("type", "alphabeticalByName"), ("size", "500"), ("offset", &offset.to_string())])?;
        let list = page["albumList2"]["album"].as_array().cloned().unwrap_or_default();
        let before = albums.len();
        albums.extend(list.iter().filter_map(|a| a["id"].as_str().map(String::from)).filter(|id| seen.insert(id.clone())));
        if albums.len() == before { break }
        offset += list.len();
    }
    let mut out = Vec::new();
    for (i, id) in albums.iter().enumerate() {
        lib::status().text = format!("Reading {}… album {} of {}", r.kind, i + 1, albums.len());
        let album = get("getAlbum", &[("id", id)])?;
        for s in album["album"]["song"].as_array().into_iter().flatten() {
            let text = |k: &str| s[k].as_str().unwrap_or("").to_string();
            let Some(song) = s["id"].as_str() else { continue };
            let song: String = song.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
            out.push((format!("{}/stream.view?id={song}", r.url), lib::Track { release: String::new(), disc_title: String::new(),
                title: text("title"), artist: text("artist"), album: text("album"), genre: text("genre"),
                isrc: String::new(), mood: String::new(), duration: s["duration"].as_f64().unwrap_or(0.0),
                track_number: s["track_num"].as_u64().unwrap_or(0) as u32, disc_number: 0,
                format: text("suffix").to_uppercase(), lossless: false, bits: 0, rate: 0,
                bitrate: s["bitRate"].as_u64().unwrap_or(128) as u32 * 1000,
            }));
        }
    }
    Ok(out)
}

static JF_TOKENS: LazyLock<Mutex<std::collections::HashMap<String, (String, Instant)>>> = LazyLock::new(Default::default);

fn jellyfin_token(r: &Remote) -> Res<String> {
    let key = format!("{}|{}|{}", r.url, r.user, r.secret);
    if let Some((t, at)) = JF_TOKENS.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        if at.elapsed() < Duration::from_secs(1800) { return Ok(t.clone()) }
    }
    let answer: Value = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).redirects(0)
        .user_agent("Tessera/0.5 (self-hosted music library)").build()
        .post(&format!("{}/Users/AuthenticateByName", r.url))
        .set("X-Emby-Authorization", "MediaBrowser Client=\"Tessera\", Device=\"Tessera\", DeviceId=\"tessera-server\", Version=\"0.4\"")
        .set("Content-Type", "application/json")
        .send_json(json!({ "Username": r.user, "Pw": r.secret }))
        .map_err(|e| match e {
            ureq::Error::Status(401 | 403, _) => "Jellyfin refused the username or password".to_string(),
            ureq::Error::Status(code, _) => format!("Jellyfin answered with error {code}"),
            _ => format!("Could not reach Jellyfin at {}", r.url),
        })?
        .into_json().map_err(|_| "Jellyfin sent an unreadable sign-in response")?;
    let token = answer["AccessToken"].as_str().ok_or("Jellyfin signed in but returned no access token")?.to_string();
    JF_TOKENS.lock().unwrap_or_else(|e| e.into_inner()).insert(key, (token.clone(), Instant::now()));
    Ok(token)
}

fn jellyfin_tracks(r: &Remote) -> Res<Vec<(String, lib::Track)>> {
    JF_TOKENS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let (mut out, mut at) = (Vec::new(), 0usize);
    loop {
        let page: Value = r.request("GET", &format!("{}/Items", r.url))
            .query("IncludeItemTypes", "Audio").query("Recursive", "true").query("Fields", "Genres,MediaSources")
            .query("SortBy", "SortName").query("StartIndex", &at.to_string()).query("Limit", "500")
            .call().map_err(|_| "Jellyfin did not accept the request. Check the API key")?
            .into_json().map_err(|_| "Jellyfin sent an empty answer")?;
        let items = page["Items"].as_array().cloned().unwrap_or_default();
        if items.is_empty() { break }
        lib::status().text = format!("Reading Jellyfin… {} of {}", at + items.len(), page["TotalRecordCount"].as_u64().unwrap_or(0));
        for m in &items {
            let text = |v: &Value| v.as_str().unwrap_or("").to_string();
            let Some(id) = m["Id"].as_str().filter(|i| i.bytes().all(|b| b.is_ascii_alphanumeric())) else { continue };
            let media = &m["MediaSources"][0];
            let audio = media["MediaStreams"].as_array().into_iter().flatten().find(|x| x["Type"] == "Audio").cloned().unwrap_or(Value::Null);
            let codec = text(&audio["Codec"]).to_uppercase();
            let artist = Some(text(&m["Artists"][0])).filter(|s| !s.is_empty()).unwrap_or_else(|| text(&m["AlbumArtist"]));
            out.push((format!("{}/Audio/{id}/stream?static=true", r.url), lib::Track { release: String::new(), disc_title: String::new(),
                title: text(&m["Name"]), artist, album: text(&m["Album"]), genre: text(&m["Genres"][0]),
                isrc: String::new(), mood: String::new(), duration: m["RunTimeTicks"].as_f64().unwrap_or(0.0) / 1e7,
                track_number: m["IndexNumber"].as_u64().unwrap_or(0) as u32, disc_number: m["ParentIndexNumber"].as_u64().unwrap_or(0) as u32,
                lossless: ["FLAC", "ALAC", "PCM_S16LE", "PCM_S24LE", "WAVPACK"].contains(&codec.as_str()),
                format: match text(&media["Container"]).to_uppercase().as_str() { "" => codec.clone(), "MP4" | "M4A" => "M4A".into(), "OGG" => "OGG".into(), c => c.into() },
                bits: audio["BitDepth"].as_u64().unwrap_or(0).min(64) as u8, rate: audio["SampleRate"].as_u64().unwrap_or(0) as u32,
                bitrate: media["Bitrate"].as_u64().unwrap_or(0) as u32,
            }));
        }
        at += items.len();
        if at >= 200_000 { break }
    }
    Ok(out)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hex { Some(v) => { out.push(v); i += 3 } None => { out.push(b[i]); i += 1 } }
    }
    String::from_utf8_lossy(&out).into_owned()
}

const DAV_TYPES: &[&str] = &["mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "aif", "aiff"];

fn dav_list(r: &Remote) -> Res<Vec<(String, u64)>> {
    let (mut folders, mut seen, mut files) = (vec![r.url.clone()], HashSet::new(), Vec::new());
    while let Some(folder) = folders.pop() {
        if !seen.insert(folder.trim_end_matches('/').to_string()) || seen.len() > 5000 { continue }
        let response = r.request("PROPFIND", &folder).set("Depth", "1").call()?;
        let mut xml = String::new();
        response.into_reader().take(20_000_000).read_to_string(&mut xml)?;
        let doc = roxmltree::Document::parse(&xml).map_err(|_| "That address did not answer like a WebDAV folder")?;
        for item in doc.descendants().filter(|n| n.tag_name().name() == "response") {
            let find = |name: &str| item.descendants().find(|n| n.tag_name().name() == name);
            let Some(href) = find("href").and_then(|n| n.text()) else { continue };
            let full = if href.starts_with('/') { format!("{}{href}", origin(&r.url)) } else { href.to_string() };
            if origin(&full) != origin(&r.url) || !full.starts_with("http") { continue }
            if find("collection").is_some() { folders.push(full); continue }
            let ext = full.rsplit('.').next().unwrap_or("").to_lowercase();
            if DAV_TYPES.contains(&ext.as_str()) {
                files.push((full, find("getcontentlength").and_then(|n| n.text()?.parse().ok()).unwrap_or(0)));
            }
        }
    }
    Ok(files)
}

fn dav_track(r: &Remote, url: &str, size: u64) -> lib::Track {
    let decoded = percent_decode(url);
    let mut parts = decoded.rsplit('/');
    let name = parts.next().unwrap_or("");
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let (album, artist) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let title = stem.trim_start_matches(|c: char| c.is_ascii_digit() || " .-_".contains(c));
    let mut t = lib::Track { release: String::new(), disc_title: String::new(),
        title: if title.is_empty() { stem } else { title }.into(), artist: artist.into(), album: album.into(),
        genre: String::new(), isrc: String::new(), mood: String::new(), duration: 0.0, format: ext.to_uppercase(),
        track_number: 0, disc_number: 0,
        lossless: ["flac", "wav", "aif", "aiff"].contains(&ext.to_lowercase().as_str()), bits: 0, rate: 0, bitrate: 0,
    };
    let mut head = Vec::new();
    let got = r.request("GET", url).set("Range", "bytes=0-786431").call().ok()
        .and_then(|x| x.into_reader().take(786_432).read_to_end(&mut head).ok());
    if got.is_none() { return t }
    let whole = head.len() as u64 >= size;
    let Some(file) = Probe::new(Cursor::new(head)).guess_file_type().ok().and_then(|p| p.read().ok()) else { return t };
    if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
        let take = |key: ItemKey, into: &mut String| if let Some(v) = tag.get_string(key).filter(|v| !v.is_empty()) { *into = v.into() };
        take(ItemKey::TrackTitle, &mut t.title);
        take(ItemKey::TrackArtist, &mut t.artist);
        take(ItemKey::AlbumTitle, &mut t.album);
        take(ItemKey::Genre, &mut t.genre);
        take(ItemKey::Isrc, &mut t.isrc);
        t.track_number = tag.get_string(ItemKey::TrackNumber).and_then(|v| v.split('/').next()?.parse().ok()).unwrap_or(0);
        t.disc_number = tag.get_string(ItemKey::DiscNumber).and_then(|v| v.split('/').next()?.parse().ok()).unwrap_or(0);
    }
    let p = file.properties();
    if whole || t.format == "FLAC" { t.duration = p.duration().as_secs_f64() }
    t.bits = p.bit_depth().unwrap_or(0).into();
    t.rate = p.sample_rate().unwrap_or(0).into();
    t.bitrate = p.audio_bitrate().unwrap_or(0) * 1000;
    t
}

fn plex_tracks(r: &Remote) -> Res<Vec<(String, lib::Track)>> {
    let get = |path: &str| -> Res<Value> { Ok(r.request("GET", &format!("{}{path}", r.url)).call()?.into_json()?) };
    let sections = get("/library/sections")?;
    let mut out = Vec::new();
    for s in sections["MediaContainer"]["Directory"].as_array().into_iter().flatten().filter(|s| s["type"] == "artist") {
        let id = clean_key(s["key"].as_str().unwrap_or(""));
        let all = get(&format!("/library/sections/{id}/all?type=10"))?;
        for m in all["MediaContainer"]["Metadata"].as_array().into_iter().flatten() {
            let media = &m["Media"][0];
            let Some(key) = media["Part"][0]["key"].as_str().filter(|k| k.starts_with('/')) else { continue };
            let text = |v: &Value| v.as_str().unwrap_or("").to_string();
            let codec = text(&media["audioCodec"]).to_uppercase();
            let artist = Some(text(&m["originalTitle"])).filter(|s| !s.is_empty()).unwrap_or_else(|| text(&m["grandparentTitle"]));
            out.push((format!("{}{key}", r.url), lib::Track { release: String::new(), disc_title: String::new(),
                title: text(&m["title"]), artist, album: text(&m["parentTitle"]), genre: text(&m["Genre"][0]["tag"]),
                isrc: String::new(), mood: String::new(), duration: m["duration"].as_f64().unwrap_or(0.0) / 1000.0,
                track_number: m["index"].as_u64().unwrap_or(0) as u32, disc_number: m["parentIndex"].as_u64().unwrap_or(0) as u32,
                lossless: ["FLAC", "ALAC", "PCM"].contains(&codec.as_str()),
                format: match codec.as_str() { "AAC" => "M4A".into(), "VORBIS" => "OGG".into(), "PCM" => "WAV".into(), _ => codec },
                bits: 0, rate: 0, bitrate: media["bitrate"].as_u64().unwrap_or(0) as u32 * 1000,
            }));
        }
    }
    Ok(out)
}

fn sync_one(db: &Connection, id: i64) -> Res<()> {
    let r = remote(db, id)?;
    let folder = format!("remote:{id}");
    let known: HashSet<String> = db.prepare("SELECT path FROM files WHERE folder=?")?
        .query_map([&folder], |x| x.get(0))?.collect::<Result<_, _>>()?;
    let mut present = HashSet::new();
    let save = |url: &str, t: &lib::Track| -> Res<()> {
        let tx = db.unchecked_transaction()?;
        let wanted: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM remotes WHERE id=?)", [id], |x| x.get(0))?;
        if wanted { lib::insert(db, &format!("{folder}:{url}"), &folder, 0.0, t)? }
        tx.commit()?;
        Ok(())
    };
    if r.kind == "WebDAV" {
        let files = dav_list(&r)?;
        for (i, (url, size)) in files.iter().enumerate() {
            lib::status().text = format!("Reading WebDAV… {} of {}", i + 1, files.len());
            let path = format!("{folder}:{url}");
            if !known.contains(&path) { save(url, &dav_track(&r, url, *size))? }
            present.insert(path);
        }
    } else {
        lib::status().text = "Reading your library…".into();
        let tracks = match r.kind.as_str() {
            "Bandcamp" | "Subsonic" => subsonic_tracks(&r)?,
            "Jellyfin" => jellyfin_tracks(&r)?,
            "Add-on" => crate::addons::tracks(db, &r.url)?,
            _ => plex_tracks(&r)?,
        };
        for (url, t) in tracks {
            save(&url, &t)?;
            present.insert(format!("{folder}:{url}"));
        }
    }
    for gone in known.difference(&present) { db.execute("DELETE FROM files WHERE path=?", [gone])?; }
    lib::prune(db)?;
    Ok(())
}

pub fn sync(db_path: PathBuf) {
    thread::spawn(move || {
        loop {
            let mut s = lib::status();
            if !s.running {
                s.running = true;
                s.errors.clear();
                s.text = "Connecting…".into();
                break;
            }
            drop(s);
            thread::sleep(Duration::from_millis(500));
        }
        let run = || -> Res<Vec<String>> {
            let db = lib::open(&db_path)?;
            let all: Vec<(i64, String)> = db.prepare("SELECT id,url FROM remotes")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            Ok(all.iter().filter_map(|(id, url)| sync_one(&db, *id).err().map(|e| format!("{url}: {e}"))).collect())
        };
        let errors = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run().map_err(|e| e.to_string()))) {
            Ok(Ok(e)) => e,
            Ok(Err(e)) => vec![e],
            Err(_) => vec!["The source could not be read".into()],
        };
        let mut s = lib::status();
        s.errors = errors;
        s.running = false;
    });
}

pub const AMBIENT: [(&str, &str); 4] = [("white", "White noise"), ("brown", "Brown noise"), ("rain", "Rain"), ("waves", "Ocean waves")];

pub fn ambient(name: &str, seconds: usize) -> Option<Vec<u8>> {
    if !AMBIENT.iter().any(|(n, _)| *n == name) { return None }
    const RATE: u32 = 22_050;
    let samples = RATE as usize * seconds;
    let mut seed = 0x2545_f491_u32;
    let mut noise = move || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; (seed as f32 / u32::MAX as f32) * 2.0 - 1.0 };
    let (mut brown, mut soft, mut drop) = (0.0f32, 0.0f32, 0.0f32);
    let mut out = Vec::with_capacity(44 + samples * 2);
    let size = samples as u32 * 2;
    out.extend_from_slice(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 0x0001_0001, RATE, RATE * 2, 0x0010_0002] { out.extend(v.to_le_bytes()) }
    out.extend_from_slice(b"data");
    out.extend(size.to_le_bytes());
    for i in 0..samples {
        let white = noise();
        brown = (brown + white * 0.02) / 1.02;
        soft += (white - soft) * 0.25;
        let t = i as f32 / RATE as f32;
        let v = match name {
            "white" => white * 0.25,
            "brown" => brown * 3.0,
            "rain" => {
                if noise() > 0.9985 { drop = 0.6 }
                drop *= 0.985;
                (white - soft) * 0.22 + noise() * drop * 0.5
            }
            _ => brown * 3.0 * (0.15 + 0.85 * (std::f32::consts::PI * t / 10.0).sin().powi(2)) + soft * 0.04,
        };
        out.extend(((v.clamp(-1.0, 1.0) * 30_000.0) as i16).to_le_bytes());
    }
    Some(out)
}

pub fn artist_more(db_path: &Path, name: &str) -> Res<Value> {
    let db = lib::open(db_path)?;
    let cached: Option<String> = db.query_row("SELECT data FROM artist_more WHERE name=? AND tried > strftime('%s','now') - 604800", [name], |r| r.get(0)).optional()?;
    let data: Value = match cached.and_then(|s| serde_json::from_str(&s).ok()) {
        Some(v) => v,
        None => {
            let Some(key) = key_for(&db, "Last.fm").filter(|k| !k.is_empty()) else { return Ok(json!({ "similar": [], "tags": [], "source": "" })) };
            drop(db);
            let ask = |method: &str, extra: &str| get_json("ws.audioscrobbler.com", "/2.0/", &[("method", method), ("api_key", &key), ("artist", name),
                ("autocorrect", "1"), ("limit", extra), ("format", "json")]).unwrap_or_default();
            let sim = ask("artist.getsimilar", "12");
            let info = ask("artist.getinfo", "1");
            let names = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x["name"].as_str().map(String::from)).collect() };
            let one = |v: &Value| -> Vec<String> { if v.is_object() { names(&json!([v])) } else { names(v) } };
            let data = json!({ "similar": one(&sim["similarartists"]["artist"]), "tags": one(&info["artist"]["tags"]["tag"]).into_iter().take(6).collect::<Vec<_>>(), "source": "Last.fm" });
            let db = lib::open(db_path)?;
            if sim["similarartists"].is_object() {
                db.execute("INSERT OR REPLACE INTO artist_more VALUES(?,?,strftime('%s','now'))", params![name, data.to_string()])?;
            }
            data
        }
    };
    let db = lib::open(db_path)?;
    let similar: Vec<Value> = data["similar"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).map(|n| {
        let have: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM recordings WHERE artist=? COLLATE NOCASE)", [n], |r| r.get(0)).unwrap_or(false);
        json!({ "name": n, "have": have })
    }).collect();
    Ok(json!({ "similar": similar, "tags": data["tags"], "source": data["source"] }))
}

pub fn song_about(db_path: &Path, artist: &str, title: &str) -> Res<Value> {
    let db = lib::open(db_path)?;
    let Some(token) = key_for(&db, "Genius").filter(|k| !k.trim().is_empty()) else { return Ok(json!({ "text": "", "source": "" })) };
    let key = format!("{artist}|{title}");
    let cached: Option<String> = db.query_row("SELECT text FROM song_about WHERE key=? AND (text!='' OR tried > strftime('%s','now') - 86400)", [&key], |r| r.get(0)).optional()?;
    if let Some(text) = cached { return Ok(json!({ "text": text, "source": if text.is_empty() { "" } else { "Genius" } })) }
    drop(db);
    let auth = format!("Bearer {}", token.trim());
    let hdr = [("Authorization", auth.as_str())];
    let q = format!("{artist} {title}");
    let found = get_json_with("api.genius.com", "/search", &[("q", &q)], &hdr)?;
    let clean = |t: &str| t.split(['(', '[']).next().unwrap_or("").trim().to_string();
    let id = found["response"]["hits"].as_array().into_iter().flatten().map(|h| &h["result"])
        .find(|r| same(r["primary_artist"]["name"].as_str().unwrap_or(""), artist) && same(&clean(r["title"].as_str().unwrap_or("")), &clean(title)))
        .and_then(|r| r["id"].as_u64());
    let text = match id {
        Some(id) => {
            let v = get_json_with("api.genius.com", &format!("/songs/{id}"), &[("text_format", "plain")], &hdr)?;
            v["response"]["song"]["description"]["plain"].as_str().map(|s| s.trim().to_string()).filter(|s| s != "?").unwrap_or_default()
        }
        None => String::new(),
    };
    let text: String = text.chars().take(1200).collect();
    lib::open(db_path)?.execute("INSERT OR REPLACE INTO song_about VALUES(?,?,strftime('%s','now'))", params![key, text])?;
    Ok(json!({ "text": text, "source": if text.is_empty() { "" } else { "Genius" } }))
}

pub fn order_list(db: &Connection) -> Vec<Value> {
    order(db).into_iter().map(|n| {
        let (label, what): (String, Vec<&str>) = if let Some(id) = n.strip_prefix("addon:") {
            let m = crate::addons::manifest(id).ok();
            (crate::addons::name_of(id), m.map(|m| m.provides.iter().filter_map(|p| match p.as_str() { "cover" => Some("Covers"), "photo" => Some("Photos"), "bio" => Some("Bios"), _ => None }).collect()).unwrap_or_default())
        } else {
            let w = match n.as_str() { "Cover Art Archive" | "iTunes artwork" => vec!["Covers"], "fanart.tv" => vec!["Photos"], "Deezer" => vec!["Covers", "Photos"],
                "Wikipedia" => vec!["Photos", "Bios"], "Wikidata" => vec![], "TheAudioDB" => vec!["Covers", "Photos", "Bios"], "Last.fm" => vec!["Covers", "Bios"], _ => vec![] };
            (n.clone(), w)
        };
        json!({ "name": n, "label": label, "what": what, "addon": n.starts_with("addon:") })
    }).collect()
}

pub fn artist_facts(db_path: &Path, name: &str) -> Res<Value> {
    let db = lib::open(db_path)?;
    if key_for(&db, "Wikidata").is_none() { return Ok(json!({ "parts": [], "source": "" })) }
    let cached: Option<String> = db.query_row("SELECT data FROM artist_facts WHERE name=? AND tried > strftime('%s','now') - 2592000", [name], |r| r.get(0)).optional()?;
    if let Some(v) = cached.and_then(|s| serde_json::from_str::<Value>(&s).ok()) { return Ok(v) }
    drop(db);
    let api = |query: &[(&str, &str)]| get_json("www.wikidata.org", "/w/api.php", query);
    let found = api(&[("action", "wbsearchentities"), ("search", name), ("language", "en"), ("type", "item"), ("limit", "6"), ("format", "json")])?;
    let musical = |d: &str| { let d = d.to_lowercase(); ["singer", "band", "musician", "rapper", "composer", "duo", "group", "dj", "producer", "orchestra", "songwriter"]
        .iter().any(|w| d.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w)) };
    let id = found["search"].as_array().into_iter().flatten()
        .find(|r| same(r["label"].as_str().unwrap_or(""), name) && musical(r["description"].as_str().unwrap_or(""))).and_then(|r| r["id"].as_str().map(String::from));
    let mut parts: Vec<String> = Vec::new();
    if let Some(id) = id {
        let e = api(&[("action", "wbgetentities"), ("ids", &id), ("props", "claims"), ("format", "json")])?;
        let claims = &e["entities"][&id]["claims"];
        let item = |prop: &str| -> Vec<String> { claims[prop].as_array().into_iter().flatten().filter_map(|c| c["mainsnak"]["datavalue"]["value"]["id"].as_str().map(String::from)).collect() };
        let year = |prop: &str| -> Option<String> { claims[prop][0]["mainsnak"]["datavalue"]["value"]["time"].as_str().and_then(|t| t.get(1..5)).map(|y| y.trim_start_matches('0').to_string()).filter(|y| !y.is_empty()) };
        let kinds = item("P31");
        let kind = if kinds.iter().any(|k| k == "Q5") { Some("Solo artist") } else if kinds.iter().any(|k| ["Q215380", "Q2088357", "Q5741069"].contains(&k.as_str())) { Some("Band") } else { None };
        let country_id = item("P495").into_iter().chain(item("P27")).next();
        let country = country_id.and_then(|c| {
            let l = api(&[("action", "wbgetentities"), ("ids", &c), ("props", "labels"), ("languages", "en"), ("format", "json")]).ok()?;
            l["entities"][&c]["labels"]["en"]["value"].as_str().map(String::from)
        });
        if let Some(k) = kind { parts.push(k.into()) }
        if let Some(c) = country { parts.push(format!("from {c}")) }
        if let Some(y) = year("P2031").or_else(|| year("P571")) { parts.push(format!("active since {y}")) }
    }
    let data = json!({ "parts": parts, "source": if parts.is_empty() { "" } else { "Wikidata" } });
    lib::open(db_path)?.execute("INSERT OR REPLACE INTO artist_facts VALUES(?,?,strftime('%s','now'))", params![name, data.to_string()])?;
    Ok(data)
}
