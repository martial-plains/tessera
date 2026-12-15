use crate::{library as lib, library::Res};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{env, path::Path, time::Duration};

const NAME: &str = "Apple Music";

fn host() -> String {
    match env::var("CRATE_META_URL") { Ok(root) => format!("{root}/api.music.apple.com"), Err(_) => "https://api.music.apple.com".into() }
}

fn agent() -> ureq::Agent { ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent("Tessera/0.4").build() }

pub fn token(db: &Connection) -> Option<String> {
    db.query_row("SELECT config FROM providers WHERE kind='player' AND name=?", [NAME], |r| r.get::<_, Option<String>>(0)).optional().ok().flatten().flatten()
        .map(|s| crate::secrets::reveal(&s)).filter(|t| !t.is_empty())
}

pub fn save(db: &Connection, token: &str) -> Res<()> {
    let token = token.trim();
    if token.split('.').count() != 3 || token.len() > 4000 || !token.chars().all(|c| c.is_ascii_alphanumeric() || "-_.=".contains(c)) {
        return Err("That does not look like a developer token. It has three parts joined by dots".into())
    }
    match agent().get(&format!("{}/v1/test", host())).set("Authorization", &format!("Bearer {token}")).call() {
        Ok(_) => {}
        Err(ureq::Error::Status(401 | 403, _)) => return Err("Apple did not accept that token. Check the key, the team and that it has not expired".into()),
        Err(ureq::Error::Status(code, _)) => return Err(format!("Apple answered {code}").into()),
        Err(_) => return Err("Could not reach Apple Music".into()),
    }
    db.execute("INSERT OR REPLACE INTO providers(kind,name,config) VALUES('player',?,?)", params![NAME, crate::secrets::seal(token)?])?;
    db.execute("DELETE FROM apple_ids", [])?;
    Ok(())
}

pub fn remove(db: &Connection) -> Res<()> {
    db.execute("DELETE FROM providers WHERE kind='player' AND name=?", [NAME])?;
    db.execute("DELETE FROM apple_ids", [])?;
    Ok(())
}

pub fn info(db: &Connection) -> Value {
    match token(db) { Some(t) => json!({ "configured": true, "token": t }), None => json!({ "configured": false, "token": "" }) }
}

fn norm(s: &str) -> String { s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() }

pub fn matched(path: &Path, recording: i64, storefront: &str) -> Res<Value> {
    let sf = storefront.to_string();
    if sf.len() != 2 || !sf.chars().all(|c| c.is_ascii_lowercase()) { return Err("Missing storefront".into()) }
    let db = lib::open(path)?;
    let Some(token) = token(&db) else { return Ok(json!({ "id": null })) };
    let cached: Option<String> = db.query_row("SELECT apple_id FROM apple_ids WHERE recording_id=? AND storefront=? AND \
        tried > strftime('%s','now') - CASE WHEN apple_id='' THEN 86400 ELSE 604800 END", params![recording, sf], |r| r.get(0)).optional()?;
    if let Some(id) = cached { return Ok(json!({ "id": if id.is_empty() { Value::Null } else { json!(id) } })) }
    let (title, artist, isrc): (String, String, String) = db.query_row("SELECT title, artist, IFNULL(isrc,'') FROM recordings WHERE id=?", [recording], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    drop(db);
    let auth = format!("Bearer {token}");
    let ask = |url: String, q: &[(&str, &str)]| -> Value { let mut r = agent().get(&url).set("Authorization", &auth); for (k, v) in q { r = r.query(k, v) } r.call().ok().and_then(|r| r.into_json().ok()).unwrap_or_default() };
    let mut found: Option<String> = None;
    if !isrc.is_empty() {
        let v = ask(format!("{}/v1/catalog/{sf}/songs", host()), &[("filter[isrc]", &isrc)]);
        found = v["data"][0]["id"].as_str().map(String::from);
    }
    if found.is_none() {
        let term = format!("{artist} {title}");
        let v = ask(format!("{}/v1/catalog/{sf}/search", host()), &[("term", &term), ("types", "songs"), ("limit", "8")]);
        found = v["results"]["songs"]["data"].as_array().into_iter().flatten()
            .find(|s| norm(s["attributes"]["name"].as_str().unwrap_or("")) == norm(&title) && norm(s["attributes"]["artistName"].as_str().unwrap_or("")) == norm(&artist))
            .and_then(|s| s["id"].as_str().map(String::from));
    }
    lib::open(path)?.execute("INSERT OR REPLACE INTO apple_ids VALUES(?,?,?,strftime('%s','now'))", params![recording, sf, found.clone().unwrap_or_default()])?;
    Ok(json!({ "id": found }))
}
