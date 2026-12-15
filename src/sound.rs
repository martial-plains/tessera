use crate::library::Res;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::atomic::{AtomicBool, AtomicI64, Ordering}};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS song_sound(recording_id INTEGER PRIMARY KEY, tempo REAL, key TEXT NOT NULL DEFAULT '', energy TEXT NOT NULL DEFAULT '',
  mood TEXT NOT NULL DEFAULT '', by TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL DEFAULT 0, failed INTEGER NOT NULL DEFAULT 0);";

static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static DONE_NOW: AtomicI64 = AtomicI64::new(0);

fn clean(s: &Value, max: usize) -> String {
    s.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

pub fn tidy(v: &Value) -> Option<(Option<f64>, String, String, String)> {
    let tempo = v["tempo"].as_f64().filter(|t| (30.0..=300.0).contains(t)).map(|t| (t * 10.0).round() / 10.0);
    let key = clean(&v["key"], 14);
    let energy = match &v["energy"] {
        Value::Number(n) => match n.as_f64().unwrap_or(-1.0) { x if (0.0..0.34).contains(&x) => "Low", x if (0.34..0.67).contains(&x) => "Medium", x if (0.67..=1.0).contains(&x) => "High", _ => "" }.to_string(),
        other => match clean(other, 10).to_lowercase().as_str() { "low" => "Low", "medium" | "mid" => "Medium", "high" => "High", _ => "" }.to_string(),
    };
    let mood = clean(&v["mood"], 20);
    if tempo.is_none() && key.is_empty() && energy.is_empty() && mood.is_empty() { None } else { Some((tempo, key, energy, mood)) }
}

pub fn get(db: &Connection, id: i64) -> Res<Value> {
    let row = db.query_row("SELECT tempo,key,energy,mood,by,at FROM song_sound WHERE recording_id=? AND failed=0", [id],
        |r| Ok((r.get::<_, Option<f64>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?))).optional()?;
    Ok(match row {
        Some((tempo, key, energy, mood, by, at)) => json!({ "found": true, "tempo": tempo, "key": key, "energy": energy, "mood": mood, "by": crate::addons::name_of(&by), "at": at }),
        None => json!({ "found": false }),
    })
}

fn auto_on(db: &Connection) -> bool { db.query_row("SELECT 1 FROM providers WHERE kind='analysis' AND name='auto'", [], |_| Ok(())).is_ok() }

pub fn set_auto(db: &Connection, on: bool) -> Res<()> {
    if on { db.execute("INSERT OR REPLACE INTO providers(kind,name,config) VALUES('analysis','auto','')", [])?; }
    else { db.execute("DELETE FROM providers WHERE kind='analysis' AND name='auto'", [])?; }
    Ok(())
}

pub fn status(db: &Connection) -> Res<Value> {
    let total: i64 = db.query_row("SELECT COUNT(DISTINCT recording_id) FROM files WHERE recording_id IS NOT NULL AND path NOT LIKE 'http%'", [], |r| r.get(0))?;
    let done: i64 = db.query_row("SELECT COUNT(*) FROM song_sound WHERE failed=0", [], |r| r.get(0))?;
    let failed: i64 = db.query_row("SELECT COUNT(*) FROM song_sound WHERE failed=1", [], |r| r.get(0))?;
    let analyser = crate::addons::analyser(db);
    Ok(json!({ "analyser": analyser.as_ref().map(|a| a.1.clone()), "total": total, "done": done, "failed": failed,
               "running": RUNNING.load(Ordering::Relaxed), "auto": auto_on(db) }))
}

fn waiting(db: &Connection, limit: i64) -> Vec<(i64, String, String, String)> {
    let Ok(mut stmt) = db.prepare("SELECT r.id, MIN(f.path), r.title, r.artist FROM recordings r JOIN files f ON f.recording_id=r.id
        WHERE f.path NOT LIKE 'http%' AND NOT EXISTS(SELECT 1 FROM song_sound s WHERE s.recording_id=r.id) GROUP BY r.id ORDER BY r.plays DESC, r.id LIMIT ?") else { return Vec::new() };
    stmt.query_map([limit], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?.unwrap_or_default(), r.get::<_, Option<String>>(3)?.unwrap_or_default())))
        .map(|rows| rows.flatten().collect()).unwrap_or_default()
}

pub fn start(db_path: PathBuf, again: bool) -> Res<()> {
    let db = crate::library::open(&db_path)?;
    if crate::addons::analyser(&db).is_none() { return Err("Turn on an add-on that analyses songs first".into()) }
    if RUNNING.swap(true, Ordering::SeqCst) { return Ok(()) }
    STOP.store(false, Ordering::SeqCst);
    if again { db.execute("DELETE FROM song_sound WHERE failed=1", [])?; }
    std::thread::spawn(move || {
        let _ = work(&db_path);
        RUNNING.store(false, Ordering::SeqCst);
    });
    Ok(())
}

pub fn stop() { STOP.store(true, Ordering::SeqCst) }

fn work(db_path: &Path) -> Res<()> {
    loop {
        let db = crate::library::open(db_path)?;
        let Some((id, name)) = crate::addons::analyser(&db) else { return Ok(()) };
        let batch = waiting(&db, 20);
        if batch.is_empty() { return Ok(()) }
        for (rec, path, title, artist) in batch {
            if STOP.load(Ordering::Relaxed) { return Ok(()) }
            let answer = if Path::new(&path).is_file() { crate::addons::analyze(&db, &id, &json!({ "path": path, "title": title, "artist": artist })).ok() } else { None };
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            match answer.as_ref().and_then(tidy) {
                Some((tempo, key, energy, mood)) => { db.execute("INSERT OR REPLACE INTO song_sound(recording_id,tempo,key,energy,mood,by,at,failed) VALUES(?,?,?,?,?,?,?,0)", params![rec, tempo, key, energy, mood, id, now])?; }
                None => { db.execute("INSERT OR REPLACE INTO song_sound(recording_id,by,at,failed) VALUES(?,?,?,1)", params![rec, id, now])?; }
            }
            DONE_NOW.fetch_add(1, Ordering::Relaxed);
        }
        let _ = name;
    }
}

pub fn tick(db_path: &Path) {
    let Ok(db) = crate::library::open(db_path) else { return };
    if auto_on(&db) && !RUNNING.load(Ordering::Relaxed) && crate::addons::analyser(&db).is_some() && !waiting(&db, 1).is_empty() { let _ = start(db_path.to_path_buf(), false); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers_are_tidied() {
        assert_eq!(tidy(&json!({"tempo":124.04,"key":"A minor","energy":0.8,"mood":"Warm"})), Some((Some(124.0), "A minor".into(), "High".into(), "Warm".into())));
        assert_eq!(tidy(&json!({"tempo":900,"energy":"loud"})), None);
        assert_eq!(tidy(&json!({"energy":"MID"})).unwrap().2, "Medium");
    }
}
