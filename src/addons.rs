use crate::{library as lib, library::Res};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{io::Read, path::{Path, PathBuf}, process::{Command, Stdio}, sync::OnceLock, time::{Duration, Instant}};

static ROOT: OnceLock<PathBuf> = OnceLock::new();
const KIND: &str = "addon";
const LIMIT: u64 = 32 * 1024 * 1024;

pub fn init(data_root: &Path) {
    let dir = data_root.join("addons");
    let _ = std::fs::create_dir_all(&dir);
    let _ = ROOT.set(dir);
}

pub fn folder() -> PathBuf { ROOT.get().cloned().unwrap_or_else(|| PathBuf::from("addons")) }

pub struct Field { pub key: String, pub label: String, pub placeholder: String, pub secret: bool, pub required: bool }
pub struct Manifest { pub provides: Vec<String>, pub id: String, pub name: String, pub version: String, pub author: String, pub run: String, pub args: Vec<String>, pub fields: Vec<Field> }

fn valid_id(id: &str) -> bool { !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') }

pub fn manifest(id: &str) -> Res<Manifest> {
    if !valid_id(id) { return Err("The folder name may only use lower-case letters, numbers, - and _".into()) }
    let text = std::fs::read_to_string(folder().join(id).join("manifest.json")).map_err(|_| "This folder has no manifest.json")?;
    let v: Value = serde_json::from_str(&text).map_err(|_| "manifest.json is not valid JSON")?;
    let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    let run = s("run");
    if run.is_empty() { return Err("manifest.json needs a \"run\" entry naming the program".into()) }
    let bad = Path::new(&run).is_absolute() || Path::new(&run).components().any(|c| matches!(c, std::path::Component::ParentDir));
    if bad { return Err("The program must be inside the add-on's own folder".into()) }
    let mut fields = Vec::new();
    for f in v["settings"].as_array().into_iter().flatten() {
        let t = |k: &str| f[k].as_str().unwrap_or("").trim().to_string();
        let key = t("key");
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return Err("Every setting needs a key made of letters, numbers and _".into()) }
        fields.push(Field { label: Some(t("label")).filter(|l| !l.is_empty()).unwrap_or_else(|| key.clone()), key,
            placeholder: t("placeholder"), secret: f["secret"].as_bool().unwrap_or(false), required: f["required"].as_bool().unwrap_or(true) });
    }
    let mut provides: Vec<String> = v["provides"].as_array().into_iter().flatten().filter_map(|a| a.as_str())
        .filter(|a| ["songs", "cover", "photo", "bio", "analysis"].contains(a)).map(String::from).collect();
    if provides.is_empty() { provides.push("songs".into()) }
    let args = v["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from)).collect();
    Ok(Manifest { provides, id: id.into(), name: Some(s("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.into()),
        version: s("version"), author: s("author"), run, args, fields })
}

fn program(m: &Manifest) -> Res<PathBuf> {
    let dir = folder().join(&m.id).canonicalize().map_err(|_| "The add-on folder is gone")?;
    let p = dir.join(&m.run).canonicalize().map_err(|_| format!("Tessera cannot find {}", m.run))?;
    if !p.starts_with(&dir) || !p.is_file() { return Err("The program must be a file inside the add-on's own folder".into()) }
    Ok(p)
}

fn call(m: &Manifest, method: &str, params: &Value, settings: &Value) -> Res<Value> {
    let exe = program(m)?;
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut child = Command::new(&exe).args(&m.args).current_dir(&dir).env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        .map_err(|e| format!("Tessera could not start {}: {e}", m.run))?;
    let line = json!({ "method": method, "params": params, "settings": settings }).to_string() + "\n";
    if let Some(mut input) = child.stdin.take() {
        let _ = std::io::Write::write_all(&mut input, line.as_bytes());
    }
    let mut out = child.stdout.take().ok_or("The add-on gave no output")?;
    let reader = std::thread::spawn(move || { let mut buf = Vec::new(); let _ = (&mut out).take(LIMIT).read_to_end(&mut buf); buf });
    let wait = Duration::from_secs(match method { "tracks" => 300, "analyze" => 120, _ => 30 });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < wait => std::thread::sleep(Duration::from_millis(50)),
            _ => { let _ = child.kill(); let _ = child.wait(); let _ = reader.join(); return Err("The add-on took too long to answer".into()) }
        }
    }
    let bytes = reader.join().unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let first = text.lines().map(str::trim).find(|l| !l.is_empty()).ok_or("The add-on gave no answer")?;
    let v: Value = serde_json::from_str(first).map_err(|_| "The add-on's answer was not JSON")?;
    if let Some(e) = v["error"].as_str() { return Err(e.chars().take(300).collect::<String>().into()) }
    if v["ok"] != json!(true) { return Err("The add-on did not say it worked".into()) }
    Ok(v["result"].clone())
}

struct State { enabled: bool, settings: Value, error: String }

fn state(db: &Connection, id: &str) -> State {
    let saved: Option<String> = db.query_row("SELECT config FROM providers WHERE kind=? AND name=?", [KIND, id], |r| r.get::<_, Option<String>>(0))
        .optional().ok().flatten().flatten();
    let v: Value = saved.and_then(|s| serde_json::from_str(&crate::secrets::reveal(&s)).ok()).unwrap_or(Value::Null);
    State { enabled: v["enabled"].as_bool().unwrap_or(false), settings: if v["settings"].is_object() { v["settings"].clone() } else { json!({}) },
        error: v["error"].as_str().unwrap_or("").into() }
}

fn put(db: &Connection, id: &str, s: &State) -> Res<()> {
    db.execute("INSERT OR REPLACE INTO providers(kind,name,config) VALUES(?,?,?)", rusqlite::params![KIND, id,
        crate::secrets::seal(&json!({ "enabled": s.enabled, "settings": s.settings, "error": s.error }).to_string())?])?;
    Ok(())
}

fn remote_id(db: &Connection, id: &str) -> Option<i64> {
    db.query_row("SELECT id FROM remotes WHERE kind='Add-on' AND url=?", [format!("addon:{id}")], |r| r.get(0)).ok()
}

pub fn id_of(url: &str) -> Option<&str> { url.strip_prefix("addon:") }

pub fn list(db: &Connection) -> Res<Value> {
    let mut ids: Vec<String> = std::fs::read_dir(folder()).into_iter().flatten().flatten()
        .filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.starts_with('.')).collect();
    ids.sort();
    let mut out = Vec::new();
    for id in ids {
        let st = state(db, &id);
        match manifest(&id) {
            Err(e) => out.push(json!({ "id": id, "name": id, "status": "broken", "error": e.to_string(), "fields": [] })),
            Ok(m) => {
                let missing = m.fields.iter().any(|f| f.required && st.settings[&f.key].as_str().unwrap_or("").is_empty());
                let status = if !st.enabled { if missing || st.settings.as_object().is_some_and(|o| o.is_empty()) && !m.fields.is_empty() { "setup" } else { "off" } }
                    else if !st.error.is_empty() { "problem" } else { "on" };
                let songs: i64 = remote_id(db, &id).and_then(|r| db.query_row("SELECT COUNT(*) FROM files WHERE folder=?", [format!("remote:{r}")], |x| x.get(0)).ok()).unwrap_or(0);
                let fields: Vec<Value> = m.fields.iter().map(|f| { let v = st.settings[&f.key].as_str().unwrap_or("");
                    json!({ "key": f.key, "label": f.label, "placeholder": f.placeholder, "secret": f.secret, "required": f.required,
                        "value": if f.secret { "" } else { v }, "has": !v.is_empty() }) }).collect();
                out.push(json!({ "id": id, "name": m.name, "version": m.version, "author": m.author, "run": m.run, "status": status,
                    "error": st.error, "songs": songs, "fields": fields, "provides": m.provides }));
            }
        }
    }
    Ok(json!({ "folder": folder().to_string_lossy(), "addons": out }))
}

pub fn turn_on(db: &Connection, a: &Value) -> Res<()> {
    let id = a["id"].as_str().ok_or("Missing id")?;
    let m = manifest(id)?;
    let old = state(db, id);
    let given = &a["settings"];
    let mut settings = json!({});
    for f in &m.fields {
        let mut v = given[&f.key].as_str().unwrap_or("").trim().to_string();
        if v.is_empty() { v = old.settings[&f.key].as_str().unwrap_or("").to_string() }
        if v.is_empty() && f.required { return Err(format!("Fill in {}", f.label).into()) }
        if v.len() > 2000 { return Err(format!("{} is too long", f.label).into()) }
        settings[&f.key] = json!(v);
    }
    call(&m, "test", &json!({}), &settings).map_err(|e| format!("The add-on did not accept these settings: {e}"))?;
    put(db, id, &State { enabled: true, settings, error: String::new() })?;
    if m.provides.iter().any(|p| p == "songs") && remote_id(db, id).is_none() {
        db.execute("INSERT INTO remotes(kind,url,user,secret) VALUES('Add-on',?,?,'')", rusqlite::params![format!("addon:{id}"), m.name])?;
    }
    Ok(())
}

pub fn turn_off(db: &Connection, id: &str) -> Res<()> {
    let mut st = state(db, id);
    st.enabled = false;
    st.error.clear();
    put(db, id, &st)?;
    if let Some(r) = remote_id(db, id) {
        db.execute("DELETE FROM files WHERE folder=?", [format!("remote:{r}")])?;
        db.execute("DELETE FROM names WHERE source=?", [format!("remote:{r}")])?;
        db.execute("DELETE FROM remotes WHERE id=?", [r])?;
        lib::prune(db)?;
    }
    Ok(())
}

pub fn tracks(db: &Connection, url: &str) -> Res<Vec<(String, lib::Track)>> {
    let id = id_of(url).ok_or("Not an add-on")?;
    let st = state(db, id);
    let result = (|| -> Res<Vec<(String, lib::Track)>> {
        if !st.enabled { return Err("This add-on is turned off".into()) }
        let m = manifest(id)?;
        if !m.provides.iter().any(|p| p == "songs") { return Err("This add-on does not provide songs".into()) }
        let answer = call(&m, "tracks", &json!({}), &st.settings)?;
        let list = answer.as_array().ok_or("The add-on's song list was not a list")?;
        let mut out = Vec::new();
        for t in list.iter().take(200_000) {
            let s = |k: &str| t[k].as_str().unwrap_or("").trim().to_string();
            let (link, title) = (s("url"), s("title"));
            if !(link.starts_with("http://") || link.starts_with("https://")) || title.is_empty() { continue }
            let n = |k: &str| t[k].as_u64().unwrap_or(0);
            let format = s("format").to_uppercase();
            out.push((link, lib::Track { release: String::new(), disc_title: String::new(), title, artist: s("artist"), album: s("album"),
                genre: s("genre"), isrc: s("isrc"), mood: String::new(), duration: t["duration"].as_f64().unwrap_or(0.0).max(0.0),
                lossless: t["lossless"].as_bool().unwrap_or(["FLAC", "WAV", "ALAC", "AIFF"].contains(&format.as_str())), format,
                track_number: n("track_number").min(999) as u32, disc_number: n("disc_number").min(99) as u32,
                bits: n("bits").min(64) as u8, rate: n("rate").min(768_000) as u32, bitrate: n("bitrate").min(10_000_000) as u32 }));
        }
        Ok(out)
    })();
    let mut now = state(db, id);
    now.error = match &result { Ok(_) => String::new(), Err(e) => e.to_string() };
    if now.enabled { let _ = put(db, id, &now); }
    result
}

pub fn metadata_ids(db: &Connection) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok())
        .filter(|id| valid_id(id) && ["cover", "photo", "bio"].iter().any(|w| provides(db, id, w))).collect();
    ids.sort();
    ids
}

pub fn provides(db: &Connection, id: &str, what: &str) -> bool {
    state(db, id).enabled && manifest(id).is_ok_and(|m| m.provides.iter().any(|p| p == what))
}

pub fn name_of(id: &str) -> String { manifest(id).map(|m| m.name).unwrap_or_else(|_| id.into()) }

pub fn lookup(db: &Connection, id: &str, what: &str, params: &Value) -> Option<Value> {
    if !provides(db, id, what) { return None }
    let st = state(db, id);
    let answer = call(&manifest(id).ok()?, what, params, &st.settings).ok()?;
    answer.is_object().then_some(answer)
}

pub fn analyser(db: &Connection) -> Option<(String, String)> {
    let mut stmt = db.prepare("SELECT name FROM providers WHERE kind='addon' ORDER BY name").ok()?;
    let ids: Vec<String> = stmt.query_map([], |r| r.get(0)).ok()?.flatten().collect();
    ids.into_iter().find(|id| valid_id(id) && provides(db, id, "analysis")).map(|id| { let n = name_of(&id); (id, n) })
}

pub fn analyze(db: &Connection, id: &str, params: &Value) -> Res<Value> {
    if !provides(db, id, "analysis") { return Err("That add-on does not analyse songs".into()) }
    let answer = call(&manifest(id)?, "analyze", params, &state(db, id).settings)?;
    if answer.is_object() { Ok(answer) } else { Err("The add-on's answer was not an object".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_are_plain() {
        assert!(valid_id("archive-org_2"));
        for bad in ["", "../x", "A", "a b", "a/b"] { assert!(!valid_id(bad), "{bad}") }
    }
}
