use crate::library::{self as lib, Res};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS genre_aliases(from_key TEXT PRIMARY KEY, to_name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS genre_merges(
  id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, to_name TEXT NOT NULL, from_names TEXT NOT NULL,
  changes TEXT NOT NULL, aliases TEXT NOT NULL DEFAULT '[]', undone INTEGER NOT NULL DEFAULT 0);
";

const SAME: [(&str, &str); 33] = [
    ("hiphop", "Hip-Hop"), ("rap", "Hip-Hop"), ("hiphoprap", "Hip-Hop"), ("rapandhiphop", "Hip-Hop"),
    ("rnb", "R&B"), ("randb", "R&B"), ("rhythmandblues", "R&B"), ("rhythmnblues", "R&B"),
    ("electronica", "Electronic"), ("electronicmusic", "Electronic"),
    ("drumandbass", "Drum & Bass"), ("dnb", "Drum & Bass"), ("drumnbass", "Drum & Bass"),
    ("altrock", "Alternative Rock"), ("alternativerock", "Alternative Rock"), ("alt", "Alternative"),
    ("rockandroll", "Rock & Roll"), ("rocknroll", "Rock & Roll"),
    ("soundtrack", "Soundtrack"), ("ost", "Soundtrack"), ("filmscore", "Soundtrack"),
    ("worldmusic", "World"), ("world", "World"), ("popmusic", "Pop"), ("rockmusic", "Rock"),
    ("countrymusic", "Country"), ("folkmusic", "Folk"), ("jazzmusic", "Jazz"), ("classicalmusic", "Classical"),
    ("heavymetal", "Metal"), ("lofi", "Lo-Fi"), ("synthpop", "Synth-Pop"), ("triphop", "Trip-Hop"),
];

pub fn key(s: &str) -> String {
    let flat: String = s.nfkd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase().replace('&', "and");
    flat.chars().filter(|c| c.is_alphanumeric()).collect()
}
fn same_as(k: &str) -> Option<&'static str> { SAME.iter().find(|(a, _)| *a == k).map(|(_, b)| *b) }
fn tokens(genre: &str) -> Vec<String> {
    genre.split([';', '/', ',']).map(str::trim).filter(|g| !g.is_empty()).map(String::from).collect()
}

fn ignored(db: &Connection) -> Vec<String> {
    serde_json::from_str(&crate::ops::get(db, "genre_ignored")).unwrap_or_default()
}

pub fn report(db: &Connection) -> Res<Value> {
    let mut counts: HashMap<String, i64> = HashMap::new();
    for r in lib::rows(db, "SELECT genre FROM recordings WHERE trim(genre)!=''")? {
        let mut seen = Vec::new();
        for t in tokens(r["genre"].as_str().unwrap_or("")) { if !seen.contains(&t) { *counts.entry(t.clone()).or_default() += 1; seen.push(t) } }
    }
    let skip = ignored(db);
    let mut groups: HashMap<String, Vec<(String, i64)>> = HashMap::new();
    for (name, n) in &counts {
        let k = key(name);
        if k.is_empty() { continue }
        let id = same_as(&k).map_or(k, |c| key(c));
        groups.entry(id).or_default().push((name.clone(), *n));
    }
    let mut out = Vec::new();
    for (id, mut v) in groups {
        if skip.contains(&id) { continue }
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let named = same_as(&id).or_else(|| SAME.iter().map(|(_, c)| *c).find(|c| key(c) == id));
        let suggested = named.map(String::from).unwrap_or_else(|| v[0].0.clone());
        let spellings: std::collections::HashSet<&str> = v.iter().map(|x| x.0.as_str()).collect();
        if spellings.len() < 2 && v[0].0 == suggested { continue }
        let kinds = v.iter().map(|x| key(&x.0)).collect::<std::collections::HashSet<_>>().len();
        out.push(json!({"id": id, "name": suggested, "reason": if kinds > 1 { "synonym" } else { "spelling" },
            "songs": v.iter().map(|x| x.1).sum::<i64>(),
            "variants": v.iter().map(|(n, c)| json!({"name": n, "songs": c})).collect::<Vec<_>>()}));
    }
    out.sort_by(|a, b| b["songs"].as_i64().cmp(&a["songs"].as_i64()).then(a["name"].as_str().cmp(&b["name"].as_str())));
    let history = lib::rows(db, "SELECT id,at,to_name,from_names,changes,undone FROM genre_merges ORDER BY id DESC LIMIT 15")?.into_iter().map(|r| {
        let n = r["changes"].as_str().and_then(|s| serde_json::from_str::<Vec<Value>>(s).ok()).map_or(0, |v| v.len());
        json!({"id": r["id"], "at": r["at"], "to": r["to_name"], "from": serde_json::from_str::<Value>(r["from_names"].as_str().unwrap_or("[]")).unwrap_or(json!([])), "songs": n, "undone": r["undone"]})
    }).collect::<Vec<_>>();
    Ok(json!({"groups": out, "genres": counts.len(), "dismissed": skip.len(), "history": history}))
}

fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }

pub fn tidy(db: &Connection, genre: &str) -> String {
    let toks = tokens(genre);
    let mut changed = false;
    let mut out: Vec<String> = Vec::new();
    for t in &toks {
        let k = key(t);
        let to: Option<String> = db.query_row("SELECT to_name FROM genre_aliases WHERE from_key=?", [&k], |r| r.get(0)).optional().ok().flatten();
        let name = match to { Some(n) if n != *t => { changed = true; n } _ => t.clone() };
        if !out.iter().any(|o| key(o) == key(&name)) { out.push(name) } else { changed = true }
    }
    if changed { out.join("; ") } else { genre.to_string() }
}

pub fn merge(db: &Connection, to: &str, from: &[String]) -> Res<Value> {
    let to: String = to.trim().chars().take(60).collect();
    if to.is_empty() { return Err("Give the merged genre a name".into()) }
    if from.is_empty() { return Err("Pick at least one genre to merge".into()) }
    let mut keys: Vec<String> = from.iter().map(|f| key(f)).filter(|k| !k.is_empty()).collect();
    keys.push(key(&to));
    keys.sort(); keys.dedup();
    let tx = db.unchecked_transaction()?;
    let mut changes: Vec<Value> = Vec::new();
    for r in lib::rows(&tx, "SELECT id,genre FROM recordings WHERE trim(genre)!=''")? {
        let (id, old) = (r["id"].as_i64().unwrap_or(0), r["genre"].as_str().unwrap_or("").to_string());
        let toks = tokens(&old);
        if !toks.iter().any(|t| keys.contains(&key(t))) { continue }
        let mut out: Vec<String> = Vec::new();
        for t in toks { let name = if keys.contains(&key(&t)) { to.clone() } else { t }; if !out.iter().any(|o| key(o) == key(&name)) { out.push(name) } }
        let new = if out.len() == 1 { out.remove(0) } else { out.join("; ") };
        if new != old { tx.execute("UPDATE recordings SET genre=?1 WHERE id=?2", params![new, id])?; changes.push(json!([id, old, new])) }
    }
    let mut made = Vec::new();
    for k in &keys {
        let had: Option<String> = tx.query_row("SELECT to_name FROM genre_aliases WHERE from_key=?", [k], |r| r.get(0)).optional()?;
        if had.as_deref() != Some(&to) { tx.execute("INSERT OR REPLACE INTO genre_aliases(from_key,to_name) VALUES(?,?)", params![k, to])?; made.push(json!([k, had])) }
    }
    tx.execute("INSERT INTO genre_merges(at,to_name,from_names,changes,aliases) VALUES(?,?,?,?,?)",
        params![now(), to, json!(from).to_string(), Value::Array(changes.clone()).to_string(), Value::Array(made).to_string()])?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    Ok(json!({"id": id, "changed": changes.len()}))
}

pub fn undo(db: &Connection, id: i64) -> Res<Value> {
    let (changes, aliases, undone): (String, String, i64) = db.query_row("SELECT changes,aliases,undone FROM genre_merges WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?.ok_or("That merge was not found")?;
    if undone != 0 { return Err("That merge was already undone".into()) }
    let tx = db.unchecked_transaction()?;
    let mut restored = 0;
    for c in serde_json::from_str::<Vec<Value>>(&changes)? {
        let (rec, old, new) = (c[0].as_i64().unwrap_or(0), c[1].as_str().unwrap_or(""), c[2].as_str().unwrap_or(""));
        restored += tx.execute("UPDATE recordings SET genre=?1 WHERE id=?2 AND genre=?3", params![old, rec, new])?;
    }
    for a in serde_json::from_str::<Vec<Value>>(&aliases)? {
        let k = a[0].as_str().unwrap_or("");
        match a[1].as_str() { Some(prev) => { tx.execute("UPDATE genre_aliases SET to_name=? WHERE from_key=?", params![prev, k])?; } None => { tx.execute("DELETE FROM genre_aliases WHERE from_key=?", [k])?; } }
    }
    tx.execute("UPDATE genre_merges SET undone=1 WHERE id=?", [id])?;
    tx.commit()?;
    Ok(json!({"restored": restored}))
}

pub fn ignore(db: &Connection, id: &str) -> Res<()> {
    let mut list = ignored(db);
    if !list.iter().any(|x| x == id) { list.push(id.chars().take(80).collect()) }
    crate::ops::put(db, "genre_ignored", &json!(list).to_string())
}
pub fn unignore_all(db: &Connection) -> Res<()> { crate::ops::put(db, "genre_ignored", "[]") }

#[cfg(test)]
mod tests {
    use super::*;
    fn db() -> (Connection, std::path::PathBuf) {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("tessera-genres-{}-{}.db", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        let _ = std::fs::remove_file(&p);
        (lib::open(&p).unwrap(), p)
    }

    #[test]
    fn spellings_and_synonyms_are_grouped_and_merging_can_be_undone() {
        let (db, p) = db();
        for (i, g) in ["Hip-Hop", "Hip Hop", "hiphop", "Rap", "R&B", "RnB", "Rock; Hip Hop", "Jazz", "Pop"].iter().enumerate() {
            db.execute("INSERT INTO recordings(id,title,artist,genre) VALUES(?,?,?,?)", params![i as i64 + 1, format!("t{i}"), "a", g]).unwrap();
        }
        let r = report(&db).unwrap();
        let groups = r["groups"].as_array().unwrap();
        let names: Vec<&str> = groups.iter().map(|g| g["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"Hip-Hop") && names.contains(&"R&B"), "{names:?}");
        assert!(!names.contains(&"Jazz") && !names.contains(&"Pop"));
        let hip = groups.iter().find(|g| g["name"] == "Hip-Hop").unwrap();
        assert_eq!(hip["variants"].as_array().unwrap().len(), 4);
        let from: Vec<String> = hip["variants"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_string()).collect();
        let done = merge(&db, "Hip-Hop", &from).unwrap();
        let g: String = db.query_row("SELECT genre FROM recordings WHERE id=7", [], |r| r.get(0)).unwrap();
        assert_eq!(g, "Rock; Hip-Hop");
        assert!(done["changed"].as_i64().unwrap() >= 4);
        assert_eq!(tidy(&db, "hip hop"), "Hip-Hop");
        assert_eq!(tidy(&db, "Jazz"), "Jazz");
        assert!(report(&db).unwrap()["groups"].as_array().unwrap().iter().all(|g| g["name"] != "Hip-Hop"));
        undo(&db, done["id"].as_i64().unwrap()).unwrap();
        let g: String = db.query_row("SELECT genre FROM recordings WHERE id=3", [], |r| r.get(0)).unwrap();
        assert_eq!(g, "hiphop");
        assert_eq!(tidy(&db, "hip hop"), "hip hop");
        assert!(undo(&db, done["id"].as_i64().unwrap()).is_err());
        ignore(&db, "randb").unwrap();
        assert!(report(&db).unwrap()["groups"].as_array().unwrap().iter().all(|g| g["name"] != "R&B"));
        let _ = std::fs::remove_file(p);
    }
}
