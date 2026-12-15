use crate::library::{self as lib, Res};
use rusqlite::Connection;
use serde_json::{json, Value};

pub fn enabled(db: &Connection) -> bool { db.query_row("SELECT 1 FROM providers WHERE kind='plugin' AND name='MCP server'", [], |_| Ok(())).is_ok() }
pub fn set(db: &Connection, on: bool) -> Res<()> {
    if on { db.execute("INSERT OR REPLACE INTO providers(kind,name,config) VALUES('plugin','MCP server','')", [])?; }
    else { db.execute("DELETE FROM providers WHERE kind='plugin' AND name='MCP server'", [])?; }
    Ok(())
}

fn tools() -> Value {
    json!([
      { "name": "search_songs", "description": "Find songs in this Tessera library by title, artist or album.",
        "inputSchema": { "type": "object", "properties": { "query": { "type": "string" }, "limit": { "type": "integer", "minimum": 1, "maximum": 25 } }, "required": ["query"] } },
      { "name": "get_song", "description": "Details of one song by id, including tempo, key, energy and mood when they have been analysed.",
        "inputSchema": { "type": "object", "properties": { "id": { "type": "integer" } }, "required": ["id"] } },
      { "name": "recent_plays", "description": "What this profile played most recently.",
        "inputSchema": { "type": "object", "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 50 } } } }
    ])
}

fn song_row(db: &Connection, id: i64) -> Res<Value> {
    let (title, artist, album, genre, dur): (Option<String>, Option<String>, Option<String>, Option<String>, Option<f64>) =
        db.query_row("SELECT title,artist,album,genre,duration FROM recordings WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
    Ok(json!({ "id": id, "title": title, "artist": artist, "album": album, "genre": genre, "seconds": dur.map(|d| d.round()) }))
}

fn call(db: &Connection, user: i64, name: &str, a: &Value) -> Res<Value> {
    match name {
        "search_songs" => {
            let q: String = a["query"].as_str().unwrap_or("").trim().chars().take(80).collect();
            if q.is_empty() { return Err("Give something to search for".into()) }
            let limit = a["limit"].as_i64().unwrap_or(10).clamp(1, 25) as usize;
            let like = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
            let mut stmt = db.prepare("SELECT id FROM recordings WHERE title LIKE ?1 ESCAPE '\\' OR artist LIKE ?1 ESCAPE '\\' OR album LIKE ?1 ESCAPE '\\' ORDER BY plays DESC, id LIMIT 200")?;
            let ids: Vec<i64> = stmt.query_map([like], |r| r.get(0))?.flatten().collect();
            let mut out = Vec::new();
            for id in ids { if out.len() >= limit { break } if lib::recording_accessible(db, id, user)? { out.push(song_row(db, id)?) } }
            Ok(json!({ "songs": out }))
        }
        "get_song" => {
            let id = a["id"].as_i64().ok_or("Give the song's id")?;
            if !lib::recording_accessible(db, id, user)? { return Err("No such song".into()) }
            let mut row = song_row(db, id)?;
            let sound = crate::sound::get(db, id)?;
            if sound["found"] == true { row["sound"] = sound }
            Ok(row)
        }
        "recent_plays" => {
            let limit = a["limit"].as_i64().unwrap_or(10).clamp(1, 50);
            let mut stmt = db.prepare("SELECT recording_id,at FROM play_log WHERE user_id=? ORDER BY at DESC LIMIT ?")?;
            let rows: Vec<(i64, i64)> = stmt.query_map([user, limit], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
            let mut out = Vec::new();
            for (id, at) in rows { if let Ok(mut s) = song_row(db, id) { s["played_at"] = json!(at); out.push(s) } }
            Ok(json!({ "plays": out }))
        }
        _ => Err("Unknown tool".into()),
    }
}

pub fn handle(db: &Connection, user: i64, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg["method"].as_str().unwrap_or("");
    let reply = |r: Value| id.clone().map(|id| json!({ "jsonrpc": "2.0", "id": id, "result": r }));
    let fail = |code: i64, text: &str| id.clone().map(|id| json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": text } }));
    if id.is_none() { return None }
    match method {
        "initialize" => reply(json!({ "protocolVersion": "2025-03-26", "capabilities": { "tools": {} }, "serverInfo": { "name": "tessera", "version": "1" } })),
        "ping" => reply(json!({})),
        "tools/list" => reply(json!({ "tools": tools() })),
        "tools/call" => {
            let name = msg["params"]["name"].as_str().unwrap_or("");
            match call(db, user, name, &msg["params"]["arguments"]) {
                Ok(v) => reply(json!({ "content": [{ "type": "text", "text": v.to_string() }], "isError": false })),
                Err(e) => reply(json!({ "content": [{ "type": "text", "text": e.to_string() }], "isError": true })),
            }
        }
        _ => fail(-32601, "Method not found"),
    }
}
