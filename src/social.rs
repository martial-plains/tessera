use crate::discovery;
use crate::federation::{self, Db};
use crate::library::Res;
use crate::netcharts::song_id;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const MAX_FOLLOWERS: i64 = 2000;
const MAX_FOLLOWING: i64 = 200;

fn pref(db: &Connection, user: i64, key: &str) -> String {
    db.query_row("SELECT value FROM user_prefs WHERE user_id=? AND key=?", params![user, key], |r| r.get(0)).unwrap_or_default()
}
fn set_pref(db: &Connection, user: i64, key: &str, value: &str) -> Res<()> {
    db.execute("INSERT INTO user_prefs(user_id,key,value) VALUES(?,?,?) ON CONFLICT(user_id,key) DO UPDATE SET value=excluded.value", params![user, key, value])?; Ok(())
}
fn authority(url: &str) -> String { url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("").to_lowercase() }
fn user_by_name(db: &Connection, name: &str) -> Option<i64> {
    db.query_row("SELECT id FROM users WHERE name=?", [name], |r| r.get(0)).ok().filter(|id| pref(db, *id, "fed_profile") == "on")
}

pub fn serve(db: &Connection, from_node: &str, body: &[u8]) -> (u16, Value) {
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let none = (404, json!({ "error": "No such person here" }));
    let Some(uid) = b["user"].as_str().and_then(|n| user_by_name(db, n)) else { return none };
    let name: String = db.query_row("SELECT name FROM users WHERE id=?", [uid], |r| r.get(0)).unwrap_or_default();
    match b["kind"].as_str().unwrap_or("") {
        "profile" => {
            let mut st = match db.prepare("SELECT p.id, p.name, IFNULL(p.description,''), (SELECT COUNT(*) FROM entries e WHERE e.playlist_id=p.id AND e.recording_id IS NOT NULL), IFNULL(p.updated,0) FROM playlists p WHERE p.user_id=? AND p.is_public=1 AND p.smart_rules IS NULL ORDER BY p.updated DESC LIMIT 50") { Ok(s) => s, Err(_) => return none };
            let lists: Vec<Value> = st.query_map([uid], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?, "tracks": r.get::<_, i64>(3)?, "updated": r.get::<_, i64>(4)? })))
                .map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default();
            let followers: i64 = db.query_row("SELECT COUNT(*) FROM fed_followers WHERE user_id=?", [uid], |r| r.get(0)).unwrap_or(0);
            (200, json!({ "name": name, "bio": pref(db, uid, "fed_bio"), "playlists": lists, "followers": followers }))
        }
        "playlist" => {
            let id = b["id"].as_i64().unwrap_or(-1);
            let ok: i64 = db.query_row("SELECT COUNT(*) FROM playlists WHERE id=? AND user_id=? AND is_public=1 AND smart_rules IS NULL", params![id, uid], |r| r.get(0)).unwrap_or(0);
            if ok == 0 { return none }
            let Ok(mut st) = db.prepare("SELECT (SELECT f.id FROM files f WHERE f.recording_id=r.id AND f.owner_id IS NULL ORDER BY f.id LIMIT 1), IFNULL(r.title,''), IFNULL(r.artist,''), IFNULL(r.album,''), IFNULL(r.isrc,''), COALESCE(r.duration,0), COALESCE((SELECT f.format FROM files f WHERE f.recording_id=r.id AND f.owner_id IS NULL ORDER BY f.id LIMIT 1),'') FROM entries e JOIN recordings r ON r.id=e.recording_id WHERE e.playlist_id=? ORDER BY e.id LIMIT 500") else { return none };
            let rows: Vec<(Option<i64>, String, String, String, String, f64, String)> = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).map(|x| x.filter_map(Result::ok).collect()).unwrap_or_default();
            let pname: String = db.query_row("SELECT name FROM playlists WHERE id=?", [id], |r| r.get(0)).unwrap_or_default();
            (200, json!({ "name": pname, "tracks": rows.iter().map(|t| json!({ "id": t.0.filter(|i| discovery::audio_ok(db, *i)), "title": t.1, "artist": t.2, "album": t.3, "isrc": t.4, "seconds": t.5, "format": t.6 })).collect::<Vec<_>>() }))
        }
        "follow" | "unfollow" => {
            let who: String = b["from"].as_str().unwrap_or("").trim().chars().take(60).collect();
            if who.is_empty() { return (400, json!({ "error": "Missing name" })) }
            if b["kind"] == "unfollow" { let _ = db.execute("DELETE FROM fed_followers WHERE user_id=? AND node_id=? AND name=?", params![uid, from_node, who]); return (200, json!({})) }
            let n: i64 = db.query_row("SELECT COUNT(*) FROM fed_followers WHERE user_id=?", [uid], |r| r.get(0)).unwrap_or(0);
            if n >= MAX_FOLLOWERS { return (429, json!({ "error": "Too many followers" })) }
            let _ = db.execute("INSERT OR IGNORE INTO fed_followers(user_id,node_id,name,added) VALUES(?,?,?,strftime('%s','now'))", params![uid, from_node, who]);
            (200, json!({})) }
        _ => (400, json!({ "error": "Unknown question" })),
    }
}

pub fn me(db: &Connection, user: i64, set: &Value) -> Res<Value> {
    if let Some(on) = set["on"].as_bool() { set_pref(db, user, "fed_profile", if on { "on" } else { "off" })?; }
    if let Some(bio) = set["bio"].as_str() { set_pref(db, user, "fed_bio", &bio.trim().chars().take(300).collect::<String>())?; }
    let node = federation::node(db)?;
    let name: String = db.query_row("SELECT name FROM users WHERE id=?", [user], |r| r.get(0))?;
    let handle = if node.url.is_empty() { Value::Null } else { json!(format!("{name}@{}", authority(&node.url))) };
    let mut st = db.prepare("SELECT f.name, COALESCE(p.name, f.node_id), f.added FROM fed_followers f LEFT JOIN federation_peers p ON p.node_id=f.node_id WHERE f.user_id=? ORDER BY f.added DESC LIMIT 200")?;
    let followers: Vec<Value> = st.query_map([user], |r| Ok(json!({ "name": r.get::<_, String>(0)?, "server": r.get::<_, String>(1)?, "added": r.get::<_, i64>(2)? })))?.collect::<Result<_, _>>()?;
    Ok(json!({ "enabled": federation::enabled(db), "on": pref(db, user, "fed_profile") == "on", "bio": pref(db, user, "fed_bio"), "handle": handle, "followers": followers }))
}

fn peer_for_host(db: &Connection, host: &str) -> Res<(String, String)> {
    let mut st = db.prepare("SELECT node_id,url FROM federation_peers WHERE status='trusted'")?;
    let rows: Vec<(String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    rows.into_iter().find(|(_, u)| authority(u) == host.to_lowercase()).ok_or_else(|| format!("Your server is not connected to {host}").into())
}
fn ask(db: &Db, node_id: &str, body: Value) -> Res<Value> {
    let (node, url) = {
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        if !federation::enabled(&c) { return Err("Federation is off on this server".into()) }
        let n = federation::node(&c)?;
        let url: String = c.query_row("SELECT url FROM federation_peers WHERE node_id=? AND status='trusted'", [node_id], |r| r.get(0)).map_err(|_| "That server is not connected")?;
        (n, url)
    };
    federation::send(&node, &url, node_id, "/federation/v1/social", &body).map_err(|e| {
        let m = e.to_string();
        if m.contains("404") && m.contains("No such person") { "There is no one by that name there, or they have not turned on their profile".into() } else { m.into() }
    })
}

pub fn find(db: &Db, user: i64, handle: &str) -> Res<Value> {
    let h = handle.trim().trim_start_matches('@');
    let (name, host) = h.rsplit_once('@').ok_or("Write it like name@server.example.org")?;
    if name.is_empty() || host.is_empty() { return Err("Write it like name@server.example.org".into()) }
    let (node_id, server, following) = {
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        let (node_id, url) = peer_for_host(&c, host)?;
        let server: String = c.query_row("SELECT name FROM federation_peers WHERE node_id=?", [&node_id], |r| r.get(0)).unwrap_or_default();
        let following: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM fed_follows WHERE user_id=? AND node_id=? AND name=?)", params![user, node_id, name], |r| r.get(0)).unwrap_or(false);
        let _ = url; (node_id, server, following)
    };
    let mut p = ask(db, &node_id, json!({ "kind": "profile", "user": name }))?;
    p["node_id"] = json!(node_id); p["server"] = json!(server); p["following"] = json!(following); p["handle"] = json!(format!("{}@{}", p["name"].as_str().unwrap_or(name), host));
    Ok(p)
}

pub fn follow(db: &Db, user: i64, node_id: &str, name: &str, on: bool) -> Res<Value> {
    let from = { let c = db.lock().unwrap_or_else(|e| e.into_inner()); c.query_row("SELECT name FROM users WHERE id=?", [user], |r| r.get::<_, String>(0))? };
    if on {
        let n: i64 = db.lock().unwrap_or_else(|e| e.into_inner()).query_row("SELECT COUNT(*) FROM fed_follows WHERE user_id=?", [user], |r| r.get(0))?;
        if n >= MAX_FOLLOWING { return Err("That is the most people you can follow".into()) }
    }
    ask(db, node_id, json!({ "kind": if on { "follow" } else { "unfollow" }, "user": name, "from": from }))?;
    let c = db.lock().unwrap_or_else(|e| e.into_inner());
    if on { c.execute("INSERT OR IGNORE INTO fed_follows(user_id,node_id,name,added) VALUES(?,?,?,strftime('%s','now'))", params![user, node_id, name])?; }
    else { c.execute("DELETE FROM fed_follows WHERE user_id=? AND node_id=? AND name=?", params![user, node_id, name])?; }
    Ok(json!({ "following": on }))
}

pub fn following(db: &Db, user: i64) -> Res<Value> {
    let rows: Vec<(String, String, String)> = {
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        if !federation::enabled(&c) { return Err("Federation is off on this server".into()) }
        let mut st = c.prepare("SELECT f.node_id, f.name, COALESCE(p.name,'') FROM fed_follows f LEFT JOIN federation_peers p ON p.node_id=f.node_id AND p.status='trusted' WHERE f.user_id=? ORDER BY f.added DESC")?;
        st.query_map([user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?
    };
    let out: Vec<Value> = std::thread::scope(|sc| {
        let hs: Vec<_> = rows.iter().map(|(node, name, server)| sc.spawn(move || match ask(db, node, json!({ "kind": "profile", "user": name })) {
            Ok(mut p) => { p["node_id"] = json!(node); p["server"] = json!(server); p }
            Err(e) => json!({ "node_id": node, "name": name, "server": server, "error": e.to_string() }),
        })).collect();
        hs.into_iter().map(|h| h.join().unwrap_or(json!({}))).collect()
    });
    Ok(json!({ "people": out }))
}

pub fn playlist(db: &Db, node_id: &str, name: &str, id: i64) -> Res<Value> {
    let mut v = ask(db, node_id, json!({ "kind": "playlist", "user": name, "id": id }))?;
    if let Some(ts) = v["tracks"].as_array_mut() { for t in ts { if let Some(i) = t["id"].as_i64() { t["src"] = json!(format!("/fedaudio/{node_id}/{i}")) } } }
    Ok(v)
}

pub fn copy(db: &Db, user: i64, node_id: &str, name: &str, id: i64) -> Res<Value> {
    let v = ask(db, node_id, json!({ "kind": "playlist", "user": name, "id": id }))?;
    let tracks = v["tracks"].as_array().cloned().unwrap_or_default();
    let c = db.lock().unwrap_or_else(|e| e.into_inner());
    let mut have: HashMap<String, i64> = HashMap::new();
    let mut st = c.prepare("SELECT r.id, COALESCE(r.title,''), COALESCE(r.artist,''), COALESCE(r.isrc,'') FROM recordings r WHERE EXISTS(SELECT 1 FROM files f WHERE f.recording_id=r.id AND (f.owner_id IS NULL OR f.owner_id=?1)) ORDER BY r.id DESC")?;
    for row in st.query_map([user], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))? {
        let (rid, t, a, i) = row?; have.insert(song_id(&i, &a, &t), rid);
    }
    let mut seen = HashSet::new();
    let mut found: Vec<i64> = Vec::new();
    for t in &tracks {
        let key = song_id(t["isrc"].as_str().unwrap_or(""), t["artist"].as_str().unwrap_or(""), t["title"].as_str().unwrap_or(""));
        if let Some(rid) = have.get(&key) { if seen.insert(*rid) { found.push(*rid) } }
    }
    if found.is_empty() { return Err("This server has none of those songs yet".into()) }
    let host = peer_host(&c, node_id);
    let title: String = format!("{} (from {name}@{host})", v["name"].as_str().unwrap_or("Playlist")).chars().take(120).collect();
    c.execute("INSERT INTO playlists(name,user_id,description,updated) VALUES(?,?,?,strftime('%s','now'))", params![title, user, format!("Copied from {name}@{host}")])?;
    let pid = c.last_insert_rowid();
    for rid in &found { c.execute("INSERT INTO entries(playlist_id,recording_id) VALUES(?,?)", [pid, *rid])?; }
    Ok(json!({ "id": pid, "name": title, "added": found.len(), "total": tracks.len() }))
}
fn peer_host(db: &Connection, node_id: &str) -> String {
    db.query_row("SELECT url FROM federation_peers WHERE node_id=?", [node_id], |r| r.get::<_, String>(0)).map(|u| authority(&u)).unwrap_or_default()
}

pub fn forget_user(db: &Connection, user: i64) {
    for t in ["fed_follows", "fed_followers"] { let _ = db.execute(&format!("DELETE FROM {t} WHERE user_id=?"), [user]); }
    let _ = db.execute("DELETE FROM user_prefs WHERE user_id=?", [user]);
}
