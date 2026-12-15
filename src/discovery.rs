use crate::federation::{self, Db, Signed};
use crate::library::Res;
use crate::netcharts::norm;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const LIMIT: i64 = 40;

fn on(db: &Connection, key: &str) -> bool { crate::users::setting(db, key).map(|v| v == "on").unwrap_or(false) }
fn like(q: &str) -> String { format!("%{}%", q.chars().take(80).collect::<String>().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")) }
const SHARED: &str = "EXISTS(SELECT 1 FROM files f WHERE f.recording_id=r.id AND f.owner_id IS NULL)";
fn streamable(db: &Connection, id: i64) -> bool {
    on(db, "fed_share_audio") && db.query_row("SELECT path FROM files WHERE id=? AND owner_id IS NULL", [id], |r| r.get::<_, String>(0))
        .map(|p| !p.starts_with("remote:") && !p.starts_with("http")).unwrap_or(false)
}
pub fn audio_ok(db: &Connection, id: i64) -> bool { streamable(db, id) }

fn lead(a: &str) -> String { let l = a.to_lowercase(); let cut = [",", ";", " feat", " ft.", " & "].iter().filter_map(|m| l.find(m)).min().unwrap_or(a.len()); a[..cut].trim().to_string() }

pub fn serve(db: &Connection, body: &[u8]) -> (u16, Value) {
    if !on(db, "fed_share_catalog") { return (403, json!({ "error": "This server does not share its collection" })) }
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let q = b["q"].as_str().unwrap_or("").trim().to_string();
    let r = (|| -> Res<Value> {
        match b["kind"].as_str().unwrap_or("") {
            "artists" => {
                let mut st = db.prepare(&format!("SELECT r.artist, COUNT(DISTINCT r.album), COUNT(*) FROM recordings r WHERE {SHARED} AND r.artist<>'' AND r.artist LIKE ?1 ESCAPE '\\' GROUP BY r.artist ORDER BY COUNT(*) DESC LIMIT 200"))?;
                let mut merged: BTreeMap<String, (String, i64, i64)> = BTreeMap::new();
                for row in st.query_map([like(&q)], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))? {
                    let (a, albums, tracks) = row?;
                    let l = lead(&a); let e = merged.entry(norm(&l)).or_insert((l, 0, 0)); e.1 += albums; e.2 += tracks;
                }
                let mut v: Vec<_> = merged.into_values().collect(); v.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0))); v.truncate(LIMIT as usize);
                Ok(json!({ "results": v.iter().map(|(n, a, t)| json!({ "name": n, "albums": a, "tracks": t })).collect::<Vec<_>>() }))
            }
            "albums" => {
                let mut st = db.prepare(&format!("SELECT r.album, r.artist, COUNT(*), MIN(r.release_date), MIN(r.genre) FROM recordings r WHERE {SHARED} AND r.album<>'' AND (r.album LIKE ?1 ESCAPE '\\' OR r.artist LIKE ?1 ESCAPE '\\') GROUP BY r.album, r.artist ORDER BY COUNT(*) DESC, r.album LIMIT ?2"))?;
                let rows = st.query_map(params![like(&q), LIMIT], |r| Ok(json!({ "album": r.get::<_, String>(0)?, "artist": r.get::<_, String>(1)?, "tracks": r.get::<_, i64>(2)?,
                    "year": r.get::<_, String>(3)?.chars().take(4).collect::<String>(), "genre": r.get::<_, Option<String>>(4)?.unwrap_or_default() })))?;
                Ok(json!({ "results": rows.collect::<Result<Vec<_>, _>>()? }))
            }
            "album" => {
                let (album, artist) = (b["album"].as_str().unwrap_or(""), b["artist"].as_str().unwrap_or(""));
                let mut st = db.prepare(&format!("SELECT (SELECT f.id FROM files f WHERE f.recording_id=r.id AND f.owner_id IS NULL ORDER BY f.id LIMIT 1), r.title, r.artist, \
                    COALESCE((SELECT MIN(f.track_number) FROM files f WHERE f.recording_id=r.id),0), COALESCE((SELECT MIN(f.disc_number) FROM files f WHERE f.recording_id=r.id),0), COALESCE(r.duration,0), COALESCE((SELECT f.format FROM files f WHERE f.recording_id=r.id AND f.owner_id IS NULL ORDER BY f.id LIMIT 1),'') \
                    FROM recordings r WHERE {SHARED} AND r.album=?1 AND r.artist=?2 ORDER BY 5, 4, r.title LIMIT 200"))?;
                let rows: Vec<(i64, String, String, i64, i64, f64, String)> = st.query_map(params![album, artist], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect::<Result<_, _>>()?;
                Ok(json!({ "tracks": rows.iter().map(|t| json!({ "id": if streamable(db, t.0) { json!(t.0) } else { Value::Null }, "title": t.1, "artist": t.2, "track": t.3, "disc": t.4, "seconds": t.5, "format": t.6 })).collect::<Vec<_>>() }))
            }
            "playlists" => {
                let mut st = db.prepare("SELECT p.id, p.name, IFNULL(p.description,''), (SELECT COUNT(*) FROM entries e WHERE e.playlist_id=p.id AND e.recording_id IS NOT NULL), IFNULL(p.updated,0) FROM playlists p \
                    WHERE p.is_public=1 AND p.smart_rules IS NULL AND p.name LIKE ?1 ESCAPE '\\' ORDER BY p.updated DESC LIMIT ?2")?;
                let rows = st.query_map(params![like(&q), LIMIT], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?, "tracks": r.get::<_, i64>(3)?, "updated": r.get::<_, i64>(4)? })))?;
                Ok(json!({ "results": rows.collect::<Result<Vec<_>, _>>()? }))
            }
            "playlist" => {
                let id = b["id"].as_i64().unwrap_or(-1);
                let public: i64 = db.query_row("SELECT COUNT(*) FROM playlists WHERE id=? AND is_public=1 AND smart_rules IS NULL", [id], |r| r.get(0))?;
                if public == 0 { return Err("Not found".into()) }
                let mut st = db.prepare("SELECT (SELECT f.id FROM files f WHERE f.recording_id=r.id AND f.owner_id IS NULL ORDER BY f.id LIMIT 1), r.title, r.artist, r.album, COALESCE(r.duration,0), COALESCE((SELECT f.format FROM files f WHERE f.recording_id=r.id AND f.owner_id IS NULL ORDER BY f.id LIMIT 1),'') FROM entries e JOIN recordings r ON r.id=e.recording_id WHERE e.playlist_id=? ORDER BY e.id LIMIT 500")?;
                let rows: Vec<(Option<i64>, String, String, String, f64, String)> = st.query_map([id], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get::<_, Option<String>>(2)?.unwrap_or_default(), r.get::<_, Option<String>>(3)?.unwrap_or_default(), r.get(4)?, r.get(5)?)))?.collect::<Result<_, _>>()?;
                Ok(json!({ "tracks": rows.iter().map(|t| json!({ "id": t.0.filter(|i| streamable(db, *i)), "title": t.1, "artist": t.2, "album": t.3, "seconds": t.4, "format": t.5 })).collect::<Vec<_>>() }))
            }
            "lyrics" => crate::meta::shared_lyrics(db, b["id"].as_i64().unwrap_or(0)),
            "tracks" => {
                if q.chars().count() < 2 { return Ok(json!({ "results": [] })) }
                let mut st = db.prepare(&format!("SELECT (SELECT f.id FROM files f WHERE f.recording_id=r.id AND f.owner_id IS NULL ORDER BY f.id LIMIT 1), r.title, r.artist, COALESCE(r.album,''), COALESCE(r.duration,0), COALESCE((SELECT f.format FROM files f WHERE f.recording_id=r.id AND f.owner_id IS NULL ORDER BY f.id LIMIT 1),'') FROM recordings r WHERE {SHARED} AND r.title IS NOT NULL AND (r.title LIKE ?1 ESCAPE '\\' OR r.artist LIKE ?1 ESCAPE '\\') ORDER BY COALESCE(r.plays,0) DESC, r.title LIMIT ?2"))?;
                let rows: Vec<(i64, String, String, String, f64, String)> = st.query_map(params![like(&q), LIMIT], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?.unwrap_or_default(), r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<Result<_, _>>()?;
                Ok(json!({ "results": rows.iter().map(|t| json!({ "id": if streamable(db, t.0) { json!(t.0) } else { Value::Null }, "title": t.1, "artist": t.2, "album": t.3, "seconds": t.4, "format": t.5 })).collect::<Vec<_>>() }))
            }
            _ => Err("Unknown question".into()),
        }
    })();
    match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e.to_string() })) }
}

pub fn search(db: &Db, kind: &str, q: &str) -> Res<Value> {
    let (node, peers) = {
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        if !federation::enabled(&c) { return Err("Federation is off on this server".into()) }
        let n = federation::node(&c)?;
        let mut st = c.prepare("SELECT node_id,url,name FROM federation_peers WHERE status='trusted' ORDER BY name COLLATE NOCASE")?;
        let peers: Vec<(String, String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        (n, peers)
    };
    if !["artists", "albums", "playlists", "tracks", "lyrics"].contains(&kind) { return Err("Unknown kind".into()) }
    let body = json!({ "kind": kind, "q": q.chars().take(80).collect::<String>() });
    let out: Vec<Value> = std::thread::scope(|sc| {
        let hs: Vec<_> = peers.iter().map(|(id, url, name)| { let (node, body) = (&node, &body); sc.spawn(move || {
            match federation::send(node, url, id, "/federation/v1/catalog", body) {
                Ok(mut v) => {
                    if let Some(rs) = v["results"].as_array_mut() { for r in rs { if let Some(fid) = r["id"].as_i64() { r["src"] = json!(format!("/fedaudio/{id}/{fid}")) } } }
                    json!({ "node_id": id, "name": name, "results": v["results"] })
                }
                Err(e) => json!({ "node_id": id, "name": name, "error": e.to_string() }),
            } }) }).collect();
        hs.into_iter().map(|h| h.join().unwrap_or(json!({}))).collect()
    });
    Ok(json!({ "kind": kind, "q": q, "servers": out }))
}

pub fn connected(db: &Db) -> Vec<String> {
    let c = db.lock().unwrap_or_else(|e| e.into_inner());
    if !federation::enabled(&c) { return Vec::new() }
    c.prepare("SELECT node_id FROM federation_peers WHERE status='trusted'").and_then(|mut s| s.query_map([], |r| r.get(0))?.collect()).unwrap_or_default()
}

pub fn detail(db: &Db, node_id: &str, body: Value) -> Res<Value> {
    let (node, url) = {
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        if !federation::enabled(&c) { return Err("Federation is off on this server".into()) }
        let n = federation::node(&c)?;
        let url: String = c.query_row("SELECT url FROM federation_peers WHERE node_id=? AND status='trusted'", [node_id], |r| r.get(0)).map_err(|_| "That server is not connected")?;
        (n, url)
    };
    let mut v = federation::send(&node, &url, node_id, "/federation/v1/catalog", &body)?;
    if let Some(ts) = v["tracks"].as_array_mut() { for t in ts { if let Some(id) = t["id"].as_i64() { t["src"] = json!(format!("/fedaudio/{node_id}/{id}")) } } }
    Ok(v)
}

pub fn relay(db: &Db, node_id: &str, file: i64, range: Option<&str>) -> Res<ureq::Response> {
    let (node, url) = {
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        if !federation::enabled(&c) { return Err("Federation is off on this server".into()) }
        let n = federation::node(&c)?;
        let url: String = c.query_row("SELECT url FROM federation_peers WHERE node_id=? AND status='trusted'", [node_id], |r| r.get(0)).map_err(|_| "That server is not connected")?;
        (n, url)
    };
    federation::get_signed(&node, &url, node_id, &format!("/federation/v1/audio/{file}"), range)
}

pub fn authorize_get(db: &Connection, r: &Signed) -> Result<(), (u16, Value)> { federation::incoming_get(db, r) }
