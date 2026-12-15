use crate::library::Res;
use crate::users;
use lofty::{prelude::*, probe::Probe, tag::ItemKey};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{env, path::{Path, PathBuf}, time::Duration};

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).user_agent("Tessera/0.4").build()
}

pub fn local_files_for_user(db: &Connection, recording: i64, user_id: i64) -> Res<Vec<PathBuf>> {
    let list: Vec<String> = db.prepare("SELECT path FROM files WHERE recording_id=? AND (owner_id IS NULL OR owner_id=?) \
        AND path NOT LIKE 'http%' AND path NOT LIKE 'remote:%'")?
        .query_map(params![recording,user_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(list.into_iter().map(PathBuf::from).collect())
}

pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'G', b'I', b'F', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

pub fn art(files: &[PathBuf]) -> Option<(&'static str, Vec<u8>)> {
    for path in files {
        if let Ok(f) = Probe::open(path).and_then(|p| p.read()) {
            for tag in f.tags() {
                if let Some(p) = tag.pictures().first() {
                    if let Some(kind) = image_type(p.data()) { return Some((kind, p.data().to_vec())) }
                }
            }
        }
    }
    for dir in files.iter().filter_map(|p| p.parent()) {
        for name in ["cover.jpg", "Cover.jpg", "folder.jpg", "Folder.jpg", "front.jpg", "cover.png", "folder.png"] {
            if let Ok(bytes) = std::fs::read(dir.join(name)) {
                if let Some(kind) = image_type(&bytes) { return Some((kind, bytes)) }
            }
        }
    }
    None
}

fn timed(text: &str) -> bool {
    text.lines().any(|l| l.starts_with('[') && l[1..].starts_with(|c: char| c.is_ascii_digit()))
}

fn local_lyrics(files: &[PathBuf]) -> Option<String> {
    for path in files {
        if let Ok(text) = std::fs::read_to_string(Path::new(path).with_extension("lrc")) { return Some(text) }
    }
    files.iter().find_map(|path| {
        let f = Probe::open(path).ok()?.read().ok()?;
        f.tags().iter().find_map(|t| t.get_string(ItemKey::Lyrics).map(String::from))
    })
}

pub fn shared_lyrics(db: &Connection, file: i64) -> Res<Value> {
    let rec: i64 = db.query_row("SELECT recording_id FROM files WHERE id=? AND owner_id IS NULL", [file], |r| r.get(0)).map_err(|_| "Song not found")?;
    let text = local_lyrics(&local_files_for_user(db, rec, 0)?).unwrap_or_default();
    Ok(if timed(&text) { json!({ "synced": text, "plain": "" }) } else { json!({ "synced": "", "plain": text }) })
}

pub fn lyrics(db_path: &Path, id: i64, user_id: i64) -> Res<Value> {
    let db = crate::library::open(db_path)?;
    let shape = |synced: String, plain: String| json!({ "synced": synced, "plain": plain });
    if !crate::library::recording_accessible(&db,id,user_id)? { return Err("Song not found".into()) }
    if let Some(text) = local_lyrics(&local_files_for_user(&db, id,user_id)?) {
        return Ok(if timed(&text) { shape(text, String::new()) } else { shape(String::new(), text) });
    }
    if !users::enabled(&db, "LRCLIB")? { return Ok(shape(String::new(), String::new())) }
    if let Some(v) = db.query_row("SELECT synced,plain FROM lyrics WHERE recording_id=?", [id],
        |r| Ok((r.get(0)?, r.get(1)?))).optional()? { return Ok(shape(v.0, v.1)) }
    let (title, artist, duration): (String, String, f64) = db.query_row(
        "SELECT title,artist,duration FROM recordings WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let root = env::var("CRATE_LRCLIB_URL").unwrap_or_else(|_| "https://lrclib.net".into());
    let request = agent().get(&format!("{root}/api/get")).query("track_name", &title).query("artist_name", &artist)
        .query("duration", &format!("{}", duration.round()));
    let found: Value = match request.call() {
        Ok(r) => r.into_json()?,
        Err(ureq::Error::Status(404, _)) => json!({}),
        Err(e) => return Err(e.into()),
    };
    let field = |k: &str| found[k].as_str().unwrap_or("").to_string();
    let (synced, plain) = (field("syncedLyrics"), field("plainLyrics"));
    db.execute("INSERT OR REPLACE INTO lyrics VALUES(?,?,?)", params![id, synced, plain])?;
    Ok(shape(synced, plain))
}

pub fn transcript(db_path: &Path, episode: i64) -> Res<Value> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Vec<(i64, Value)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Some(hit) = cache.lock().ok().and_then(|c| c.iter().find(|(id, _)| *id == episode).map(|(_, v)| v.clone())) { return Ok(hit) }
    let (url, kind): (String, String) = crate::library::open(db_path)?
        .query_row("SELECT IFNULL(transcript,''),IFNULL(transcript_type,'') FROM episodes WHERE id=?", [episode], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let body = if url.starts_with("http") { crate::remote_text(&url, 3_000_000) } else { None };
    let Some(body) = body else { return Ok(json!({ "cues": [], "plain": "" })) };
    let (cues, words) = crate::podcasts::transcript_cues(&body, &kind);
    let out = json!({
        "cues": cues.iter().map(|c| json!({ "t": c.t, "who": c.who, "text": c.text })).collect::<Vec<_>>(),
        "plain": words });
    if let Ok(mut c) = cache.lock() { if c.len() >= 12 { c.remove(0); } c.push((episode, out.clone())); }
    Ok(out)
}

fn itunes() -> String {
    crate::extras::base("CRATE_ITUNES_URL", "https://itunes.apple.com")
}

fn shows(data: &Value) -> Vec<Value> {
    data["results"].as_array().into_iter().flatten().filter(|r| r["feedUrl"].is_string())
        .map(|r| json!({ "id": r["collectionId"], "name": r["collectionName"], "by": r["artistName"], "url": r["feedUrl"],
            "image": r["artworkUrl600"].as_str().or(r["artworkUrl100"].as_str()).unwrap_or("") })).collect()
}

pub fn podcast_search(term: &str) -> Res<Value> {
    let term = term.trim();
    if term.is_empty() { return Err("Enter a show name, topic, or host to search".into()) }
    let data: Value = agent().get(&format!("{}/search", itunes())).query("media", "podcast")
        .query("entity", "podcast").query("limit", "30").query("term", term).call()?.into_json()?;
    Ok(json!({ "shows": shows(&data) }))
}

pub fn top_podcasts(country: &str) -> Res<Value> {
    if country.len() != 2 || !country.chars().all(|c| c.is_ascii_lowercase()) { return Err("Pick a country".into()) }
    let root = crate::extras::base("CRATE_CHARTS_URL", "https://rss.marketingtools.apple.com");
    let chart: Value = agent().get(&format!("{root}/api/v2/{country}/podcasts/top/25/podcasts.json")).call()?.into_json()?;
    let ids: Vec<&str> = chart["feed"]["results"].as_array().ok_or("No chart for that country")?
        .iter().filter_map(|r| r["id"].as_str()).collect();
    let found: Value = agent().get(&format!("{}/lookup", itunes())).query("id", &ids.join(",")).query("entity", "podcast").call()?.into_json()?;
    let mut list = shows(&found);
    list.sort_by_key(|s| ids.iter().position(|id| s["id"].as_i64().is_some_and(|n| n.to_string() == *id)).unwrap_or(usize::MAX));
    Ok(json!({ "shows": list }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn podcast_search_rejects_blank_terms() {
        assert!(podcast_search("  \n ").is_err());
    }
}
