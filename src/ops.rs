use crate::library::{self as lib, Res};
use hmac::{Hmac, Mac};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::Sha256;
use std::{net::IpAddr, path::{Path, PathBuf}, sync::{OnceLock, RwLock}, time::{Duration, SystemTime, UNIX_EPOCH}};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS play_log(id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL, recording_id INTEGER NOT NULL, at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS play_log_user ON play_log(user_id, at);
CREATE TABLE IF NOT EXISTS invites(code TEXT PRIMARY KEY, created_by INTEGER, role_id INTEGER, uses_left INTEGER NOT NULL,
  expires INTEGER NOT NULL DEFAULT 0, note TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, used INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS webhooks(id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, events TEXT NOT NULL,
  secret TEXT NOT NULL DEFAULT '', active INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL,
  last_at INTEGER NOT NULL DEFAULT 0, last_status TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS scrobblers(user_id INTEGER NOT NULL, service TEXT NOT NULL, token TEXT NOT NULL, name TEXT NOT NULL DEFAULT '',
  created INTEGER NOT NULL, ok INTEGER NOT NULL DEFAULT 0, failed INTEGER NOT NULL DEFAULT 0, last_error TEXT NOT NULL DEFAULT '',
  PRIMARY KEY(user_id, service));
CREATE TABLE IF NOT EXISTS scrobble_queue(id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL, service TEXT NOT NULL,
  artist TEXT, title TEXT, album TEXT, at INTEGER, tries INTEGER NOT NULL DEFAULT 0);
";

static DB_PATH: OnceLock<PathBuf> = OnceLock::new();
pub fn init(path: &Path) { let _ = DB_PATH.set(path.to_path_buf()); started(); }

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }
pub fn get(db: &Connection, key: &str) -> String {
    db.query_row("SELECT value FROM server WHERE key=?", [key], |r| r.get::<_, String>(0)).optional().ok().flatten().unwrap_or_default()
}
pub fn put(db: &Connection, key: &str, value: &str) -> Res<()> {
    db.execute("INSERT INTO server(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", params![key, value])?;
    Ok(())
}
fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }
fn short(text: &str, n: usize) -> String { text.trim().chars().take(n).collect() }

const CODE_CHARS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";

pub fn invite_create(db: &Connection, by: i64, a: &Value) -> Res<Value> {
    let uses = a["uses"].as_i64().unwrap_or(1).clamp(1, 100);
    let days = a["days"].as_i64().unwrap_or(7).clamp(0, 365);
    let role = a["role"].as_i64().filter(|r| *r > 0);
    if let Some(r) = role {
        let found: Option<i64> = db.query_row("SELECT id FROM roles WHERE id=?", [r], |x| x.get(0)).optional()?;
        if found.is_none() { return Err("That role no longer exists".into()) }
    }
    let note = short(a["note"].as_str().unwrap_or(""), 80);
    let mut raw = [0u8; 12];
    getrandom::getrandom(&mut raw).map_err(|e| e.to_string())?;
    let code: String = raw.iter().map(|b| CODE_CHARS[*b as usize % CODE_CHARS.len()] as char).collect();
    let expires = if days == 0 { 0 } else { now() + days * 86400 };
    db.execute("INSERT INTO invites(code,created_by,role_id,uses_left,expires,note,created) VALUES(?,?,?,?,?,?,?)",
        params![code, by, role, uses, expires, note, now()])?;
    Ok(json!({ "code": code }))
}

pub fn invites(db: &Connection) -> Res<Value> {
    let t = now();
    let list = lib::rows(db, "SELECT i.code,i.note,i.uses_left,i.used,i.expires,i.created,IFNULL(r.name,'') AS role, IFNULL(u.name,'') AS by \
        FROM invites i LEFT JOIN roles r ON r.id=i.role_id LEFT JOIN users u ON u.id=i.created_by ORDER BY i.created DESC LIMIT 200")?;
    let list: Vec<Value> = list.into_iter().map(|mut m| {
        let left = m["uses_left"].as_i64().unwrap_or(0);
        let exp = m["expires"].as_i64().unwrap_or(0);
        let status = if exp > 0 && exp <= t { "expired" } else if left <= 0 { "used up" } else { "active" };
        m.insert("status".into(), json!(status));
        Value::Object(m)
    }).collect();
    let roles = lib::rows(db, "SELECT id,name FROM roles ORDER BY name COLLATE NOCASE")?;
    Ok(json!({ "invites": list, "roles": roles }))
}

pub fn invite_revoke(db: &Connection, code: &str) -> Res<()> {
    db.execute("DELETE FROM invites WHERE code=?", [code])?;
    Ok(())
}

pub fn invite_check(db: &Connection, code: &str) -> Option<String> {
    db.query_row("SELECT note FROM invites WHERE code=?1 AND uses_left>0 AND (expires=0 OR expires>?2)", params![code.trim().to_lowercase(), now()],
        |r| r.get::<_, String>(0)).optional().ok().flatten()
}

pub fn join(db: &Connection, code: &str, username: &str, password: &str, details: &Value) -> Res<i64> {
    let code = code.trim().to_lowercase();
    if invite_check(db, &code).is_none() { return Err("That invite is not valid any more. Ask for a new one.".into()) }
    let role: Option<i64> = db.query_row("SELECT role_id FROM invites WHERE code=?", [&code], |r| r.get(0)).optional()?.flatten();
    let id = crate::users::create(db, username, password, false, details)?;
    if let Some(r) = role { db.execute("UPDATE users SET role_id=? WHERE id=?", params![r, id])?; }
    db.execute("UPDATE invites SET uses_left=uses_left-1, used=used+1 WHERE code=?", [&code])?;
    let name = username.trim().to_string();
    crate::admin::audit(db, id, &name, "joined with an invite", "account", &format!("Invite {}…", &code[..code.len().min(4)]))?;
    emit("joined", json!({ "user": name }));
    Ok(id)
}

pub const EVENTS: [&str; 4] = ["play", "joined", "login_failed", "task_finished"];

pub fn hook_add(db: &Connection, a: &Value) -> Res<()> {
    let url = a["url"].as_str().unwrap_or("").trim().to_string();
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.len() > 300 || url.contains(char::is_whitespace) {
        return Err("Enter a web address that starts with http:// or https://".into());
    }
    let events: Vec<String> = a["events"].as_array().into_iter().flatten().filter_map(|e| e.as_str())
        .filter(|e| EVENTS.contains(e)).map(String::from).collect();
    if events.is_empty() { return Err("Pick at least one event".into()) }
    let secret = crate::secrets::seal(a["secret"].as_str().unwrap_or("").trim())?;
    db.execute("INSERT INTO webhooks(url,events,secret,created) VALUES(?,?,?,?)", params![url, events.join(","), secret, now()])?;
    Ok(())
}

pub fn hooks(db: &Connection) -> Res<Value> {
    let list = lib::rows(db, "SELECT id,url,events,active,last_at,last_status,secret<>'' AS signed FROM webhooks ORDER BY id")?;
    Ok(json!({ "hooks": list, "events": EVENTS, "lastfm_key": get(db, "lastfm_key"), "lastfm_secret_set": !get(db, "lastfm_secret").is_empty() }))
}

pub fn hook_delete(db: &Connection, id: i64) -> Res<()> { db.execute("DELETE FROM webhooks WHERE id=?", [id])?; Ok(()) }
pub fn hook_toggle(db: &Connection, id: i64, on: bool) -> Res<()> { db.execute("UPDATE webhooks SET active=? WHERE id=?", params![on, id])?; Ok(()) }

pub fn sign(secret: &str, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("any key length works");
    mac.update(body.as_bytes());
    format!("sha256={}", hex(&mac.finalize().into_bytes()))
}

fn deliver(url: &str, secret: &str, event: &str, body: &str) -> String {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(8)).redirects(0).build();
    let mut req = agent.post(url).set("Content-Type", "application/json").set("User-Agent", "Tessera-Webhook/1").set("X-Tessera-Event", event);
    if !secret.is_empty() { req = req.set("X-Tessera-Signature", &sign(secret, body)) }
    match req.send_string(body) {
        Ok(r) => format!("{} {}", r.status(), r.status_text()),
        Err(ureq::Error::Status(code, _)) => format!("{code} Refused"),
        Err(e) => short(&e.to_string(), 120),
    }
}

fn send_to(db: &Connection, hook: i64, url: &str, secret: &str, event: &str, data: &Value) {
    let body = json!({ "event": event, "at": now(), "data": data }).to_string();
    let status = deliver(url, &crate::secrets::reveal(secret), event, &body);
    let _ = db.execute("UPDATE webhooks SET last_at=?, last_status=? WHERE id=?", params![now(), status, hook]);
}

pub fn emit(event: &str, data: Value) {
    let Some(path) = DB_PATH.get().cloned() else { return };
    let event = event.to_string();
    std::thread::spawn(move || {
        let Ok(db) = lib::open(&path) else { return };
        let list: Vec<(i64, String, String, String)> = db.prepare("SELECT id,url,secret,events FROM webhooks WHERE active=1")
            .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect()).unwrap_or_default();
        for (id, url, secret, events) in list {
            if events.split(',').any(|e| e == event) { send_to(&db, id, &url, &secret, &event, &data) }
        }
    });
}

pub fn hook_test(path: &Path, id: i64) -> Res<String> {
    let db = lib::open(path)?;
    let (url, secret): (String, String) = db.query_row("SELECT url,secret FROM webhooks WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| "That webhook no longer exists")?;
    send_to(&db, id, &url, &secret, "test", &json!({ "message": "This is a test from Tessera" }));
    Ok(db.query_row("SELECT last_status FROM webhooks WHERE id=?", [id], |r| r.get(0))?)
}

fn lb_base() -> String { crate::extras::base("CRATE_LISTENBRAINZ_URL", "https://api.listenbrainz.org") }
fn fm_base() -> String { crate::extras::base("CRATE_LASTFM_URL", "https://ws.audioscrobbler.com/2.0/") }
fn web() -> ureq::Agent { ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent("Tessera/0.4").build() }

pub fn fm_sig(params: &[(&str, String)], secret: &str) -> String {
    use md5::{Digest, Md5};
    let mut sorted: Vec<&(&str, String)> = params.iter().filter(|(k, _)| *k != "format" && *k != "callback").collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let mut text: String = sorted.iter().map(|(k, v)| format!("{k}{v}")).collect();
    text.push_str(secret);
    hex(&Md5::digest(text.as_bytes()))
}

pub fn scrobble_status(db: &Connection, user: i64) -> Res<Value> {
    let list = lib::rows(db, &format!("SELECT service,name,ok,failed,last_error,(SELECT COUNT(*) FROM scrobble_queue q WHERE q.user_id=s.user_id AND q.service=s.service) AS queued \
        FROM scrobblers s WHERE user_id={user} ORDER BY service"))?;
    Ok(json!({ "services": list, "lastfm_ready": !get(db, "lastfm_key").is_empty() && !get(db, "lastfm_secret").is_empty() }))
}

pub fn lastfm_keys(db: &Connection, key: &str, secret: &str) -> Res<()> {
    put(db, "lastfm_key", key.trim())?;
    if !secret.trim().is_empty() { put(db, "lastfm_secret", &crate::secrets::seal(secret.trim())?)?; }
    Ok(())
}

pub fn connect_listenbrainz(path: &Path, user: i64, token: &str) -> Res<String> {
    let token = token.trim();
    if token.is_empty() || token.len() > 200 { return Err("Paste your ListenBrainz user token".into()) }
    let found: Value = web().get(&format!("{}/1/validate-token", lb_base())).set("Authorization", &format!("Token {token}"))
        .call().map_err(|_| "Could not reach ListenBrainz")?.into_json()?;
    if found["valid"].as_bool() != Some(true) { return Err("ListenBrainz did not accept that token".into()) }
    let name = short(found["user_name"].as_str().unwrap_or(""), 60);
    let db = lib::open(path)?;
    db.execute("INSERT INTO scrobblers(user_id,service,token,name,created) VALUES(?,?,?,?,?) \
        ON CONFLICT(user_id,service) DO UPDATE SET token=excluded.token,name=excluded.name,last_error='',failed=0", params![user, "listenbrainz", crate::secrets::seal(token)?, name, now()])?;
    Ok(name)
}

pub fn connect_lastfm(path: &Path, user: i64, username: &str, password: &str) -> Res<String> {
    let db = lib::open(path)?;
    let (key, secret) = (get(&db, "lastfm_key"), crate::secrets::reveal(&get(&db, "lastfm_secret")));
    drop(db);
    if key.is_empty() || secret.is_empty() { return Err("Ask an admin to add the Last.fm API key first".into()) }
    let mut p = vec![("method", "auth.getMobileSession".to_string()), ("username", username.trim().to_string()),
        ("password", password.to_string()), ("api_key", key.clone())];
    let sig = fm_sig(&p, &secret);
    p.push(("api_sig", sig));
    p.push(("format", "json".into()));
    let form: Vec<(&str, &str)> = p.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let found: Value = match web().post(&fm_base()).send_form(&form) {
        Ok(r) => r.into_json()?,
        Err(ureq::Error::Status(_, r)) => r.into_json().unwrap_or_default(),
        Err(_) => return Err("Could not reach Last.fm".into()),
    };
    let session = found["session"]["key"].as_str().ok_or_else(|| found["message"].as_str().unwrap_or("Last.fm did not accept that name and password").to_string())?;
    let name = short(found["session"]["name"].as_str().unwrap_or(username), 60);
    let db = lib::open(path)?;
    db.execute("INSERT INTO scrobblers(user_id,service,token,name,created) VALUES(?,?,?,?,?) \
        ON CONFLICT(user_id,service) DO UPDATE SET token=excluded.token,name=excluded.name,last_error='',failed=0", params![user, "lastfm", crate::secrets::seal(session)?, name, now()])?;
    Ok(name)
}

pub fn disconnect(db: &Connection, user: i64, service: &str) -> Res<()> {
    db.execute("DELETE FROM scrobblers WHERE user_id=? AND service=?", params![user, service])?;
    db.execute("DELETE FROM scrobble_queue WHERE user_id=? AND service=?", params![user, service])?;
    Ok(())
}

struct Listen { artist: String, title: String, album: String, at: i64 }

fn submit(db: &Connection, service: &str, token: &str, l: &Listen) -> Result<(), String> {
    match service {
        "listenbrainz" => {
            let body = json!({ "listen_type": "single", "payload": [{ "listened_at": l.at,
                "track_metadata": { "artist_name": l.artist, "track_name": l.title, "release_name": l.album } }] });
            match web().post(&format!("{}/1/submit-listens", lb_base())).set("Authorization", &format!("Token {token}")).send_json(body) {
                Ok(_) => Ok(()),
                Err(ureq::Error::Status(code, _)) => Err(format!("ListenBrainz answered {code}")),
                Err(_) => Err("Could not reach ListenBrainz".into()),
            }
        }
        "lastfm" => {
            let (key, secret) = (get(db, "lastfm_key"), crate::secrets::reveal(&get(db, "lastfm_secret")));
            let mut p = vec![("method", "track.scrobble".to_string()), ("artist[0]", l.artist.clone()), ("track[0]", l.title.clone()),
                ("timestamp[0]", l.at.to_string()), ("api_key", key), ("sk", token.to_string())];
            if !l.album.is_empty() { p.push(("album[0]", l.album.clone())) }
            let sig = fm_sig(&p, &secret);
            p.push(("api_sig", sig));
            p.push(("format", "json".into()));
            let form: Vec<(&str, &str)> = p.iter().map(|(k, v)| (*k, v.as_str())).collect();
            match web().post(&fm_base()).send_form(&form) {
                Ok(r) => { let v: Value = r.into_json().unwrap_or_default(); if v["error"].is_null() { Ok(()) } else { Err(short(v["message"].as_str().unwrap_or("Last.fm refused that"), 100)) } }
                Err(ureq::Error::Status(code, _)) => Err(format!("Last.fm answered {code}")),
                Err(_) => Err("Could not reach Last.fm".into()),
            }
        }
        "subsonic" => subsonic_scrobble(db, l),
        _ => Err("Unknown service".into()),
    }
}

fn subsonic_scrobble(db: &Connection, l: &Listen) -> Result<(), String> {
    let path: Option<String> = db.query_row("SELECT f.path FROM files f JOIN recordings r ON r.id=f.recording_id
        WHERE r.title=?1 COLLATE NOCASE AND r.artist=?2 COLLATE NOCASE AND f.path LIKE 'remote:%/stream.view?id=%' LIMIT 1", params![l.title, l.artist], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    let Some(path) = path else { return Ok(()) };
    let Some(rest) = path.strip_prefix("remote:") else { return Ok(()) };
    let Some((remote, tail)) = rest.split_once(':') else { return Ok(()) };
    let Ok(remote) = remote.parse::<i64>() else { return Ok(()) };
    let Some((_, id)) = tail.split_once("/stream.view?id=") else { return Ok(()) };
    let is_subsonic: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM remotes WHERE id=? AND kind='Subsonic')", [remote], |r| r.get(0)).map_err(|e| e.to_string())?;
    if !is_subsonic { return Ok(()) }
    let r = crate::providers::remote(db, remote).map_err(|e| e.to_string())?;
    let ask = r.subsonic(&format!("{}/scrobble.view", r.url)).query("id", id).query("time", &(l.at * 1000).to_string()).query("submission", "true");
    match ask.call() {
        Ok(answer) => { let v: Value = answer.into_json().unwrap_or_default(); if v["subsonic-response"]["status"] == "ok" { Ok(()) } else { Err(short(v["subsonic-response"]["error"]["message"].as_str().unwrap_or("The server refused that"), 100)) } }
        Err(ureq::Error::Status(code, _)) => Err(format!("The server answered {code}")),
        Err(_) => Err("Could not reach the server".into()),
    }
}

pub fn connect_subsonic(db: &Connection, user: i64) -> Res<String> {
    let any: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM remotes WHERE kind='Subsonic')", [], |r| r.get(0))?;
    if !any { return Err("Add a Subsonic source on the Sources page first".into()) }
    db.execute("INSERT INTO scrobblers(user_id,service,token,name,created) VALUES(?,?,?,?,?) \
        ON CONFLICT(user_id,service) DO UPDATE SET last_error='',failed=0", params![user, "subsonic", crate::secrets::seal("on")?, "Your Subsonic servers", now()])?;
    Ok("Your Subsonic servers".into())
}

pub fn played(db: &Connection, user: i64, recording: i64) {
    let at = now();
    let _ = db.execute("INSERT INTO play_log(user_id,recording_id,at) VALUES(?,?,?)", params![user, recording, at]);
    let Some(path) = DB_PATH.get().cloned() else { return };
    std::thread::spawn(move || {
        let Ok(db) = lib::open(&path) else { return };
        let row: Option<(String, String, String, String)> = db.query_row(
            "SELECT IFNULL(r.title,''),IFNULL(r.artist,''),IFNULL(r.album,''),IFNULL((SELECT name FROM users WHERE id=?2),'') FROM recordings r WHERE r.id=?1",
            params![recording, user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional().ok().flatten();
        let Some((title, artist, album, who)) = row else { return };
        announce(&db, user, &who, &title, &artist, &album, at);
    });
}

pub fn played_external(db: &Connection, user: i64, title: &str, artist: &str, album: &str) {
    let at = now();
    let Some(path) = DB_PATH.get().cloned() else { return };
    let who: String = db.query_row("SELECT name FROM users WHERE id=?", [user], |r| r.get(0)).unwrap_or_default();
    let (title, artist, album) = (short(title, 200), short(artist, 200), short(album, 200));
    std::thread::spawn(move || {
        let Ok(db) = lib::open(&path) else { return };
        announce(&db, user, &who, &title, &artist, &album, at);
    });
}

fn announce(db: &Connection, user: i64, who: &str, title: &str, artist: &str, album: &str, at: i64) {
    let (db, who, title, artist, album) = (db, who.to_string(), title.to_string(), artist.to_string(), album.to_string());
    {
        let hooks: Vec<(i64, String, String)> = db.prepare("SELECT id,url,secret FROM webhooks WHERE active=1 AND (',' || events || ',') LIKE '%,play,%'")
            .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()).unwrap_or_default();
        for (id, url, secret) in hooks {
            send_to(db, id, &url, &secret, "play", &json!({ "user": who, "title": title, "artist": artist, "album": album }));
        }
        let l = Listen { artist: artist.clone(), title: title.clone(), album: album.clone(), at };
        let services: Vec<(String, String)> = db.prepare("SELECT service,token FROM scrobblers WHERE user_id=?")
            .and_then(|mut q| q.query_map([user], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()).unwrap_or_default();
        for (service, sealed) in services {
            let token = crate::secrets::reveal(&sealed);
            let waiting: Vec<(i64, Listen, i64)> = db.prepare("SELECT id,artist,title,album,at,tries FROM scrobble_queue WHERE user_id=? AND service=? ORDER BY id LIMIT 50")
                .and_then(|mut q| q.query_map(params![user, service], |r| Ok((r.get(0)?, Listen { artist: r.get(1)?, title: r.get(2)?, album: r.get(3)?, at: r.get(4)? }, r.get(5)?)))?.collect()).unwrap_or_default();
            let mut offline = false;
            for (id, l, tries) in waiting {
                match submit(db, &service, &token, &l) {
                    Ok(()) => { let _ = db.execute("DELETE FROM scrobble_queue WHERE id=?", [id]); let _ = db.execute("UPDATE scrobblers SET ok=ok+1 WHERE user_id=? AND service=?", params![user, service]); }
                    Err(e) => { offline = true; note_failure(db, user, &service, &e); if tries >= 5 { let _ = db.execute("DELETE FROM scrobble_queue WHERE id=?", [id]); } else { let _ = db.execute("UPDATE scrobble_queue SET tries=tries+1 WHERE id=?", [id]); } break }
                }
            }
            let sent = if offline { Err("Waiting for an earlier listen to send".to_string()) } else { submit(db, &service, &token, &l) };
            match sent {
                Ok(()) => { let _ = db.execute("UPDATE scrobblers SET ok=ok+1,last_error='' WHERE user_id=? AND service=?", params![user, service]); }
                Err(e) => {
                    note_failure(db, user, &service, &e);
                    let _ = db.execute("INSERT INTO scrobble_queue(user_id,service,artist,title,album,at) VALUES(?,?,?,?,?,?)", params![user, service, l.artist, l.title, l.album, l.at]);
                    let _ = db.execute("DELETE FROM scrobble_queue WHERE user_id=?1 AND service=?2 AND id NOT IN (SELECT id FROM scrobble_queue WHERE user_id=?1 AND service=?2 ORDER BY id DESC LIMIT 500)", params![user, service]);
                }
            }
        }
    }
}

fn note_failure(db: &Connection, user: i64, service: &str, error: &str) {
    let _ = db.execute("UPDATE scrobblers SET failed=failed+1,last_error=? WHERE user_id=? AND service=?", params![error, user, service]);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cidr { addr: IpAddr, bits: u8 }

static RULES: RwLock<(Vec<Cidr>, bool)> = RwLock::new((Vec::new(), false));

pub fn parse_rules(text: &str) -> Result<Vec<Cidr>, String> {
    let mut out = Vec::new();
    for part in text.split(|c: char| c == '\n' || c == ',' || c == ';' || c.is_whitespace()).map(str::trim).filter(|p| !p.is_empty()) {
        let (addr, bits) = part.split_once('/').map(|(a, b)| (a, Some(b))).unwrap_or((part, None));
        let ip: IpAddr = addr.parse().map_err(|_| format!("\"{part}\" is not an address. Use something like 192.168.1.0/24"))?;
        let max = if ip.is_ipv4() { 32 } else { 128 };
        let bits = match bits { Some(b) => b.parse::<u8>().ok().filter(|b| *b <= max).ok_or_else(|| format!("\"{part}\" has a bad prefix length"))?, None => max };
        out.push(Cidr { addr: ip.to_canonical(), bits });
    }
    if out.len() > 200 { return Err("That is more than 200 entries".into()) }
    Ok(out)
}

fn matches(rule: &Cidr, ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    match (rule.addr, ip) {
        (IpAddr::V4(a), IpAddr::V4(b)) => { let m = if rule.bits == 0 { 0 } else { u32::MAX << (32 - rule.bits as u32) }; u32::from(a) & m == u32::from(b) & m }
        (IpAddr::V6(a), IpAddr::V6(b)) => { let m = if rule.bits == 0 { 0 } else { u128::MAX << (128 - rule.bits as u32) }; u128::from(a) & m == u128::from(b) & m }
        _ => false,
    }
}

fn allowed_by(rules: &[Cidr], ip: Option<IpAddr>) -> bool {
    if rules.is_empty() { return true }
    let Some(ip) = ip else { return false };
    ip.is_loopback() || rules.iter().any(|r| matches(r, ip))
}

pub fn reload(db: &Connection) {
    let off = std::env::var("CRATE_IP_ALLOW").is_ok_and(|v| v == "off");
    let rules = if off { Vec::new() } else { parse_rules(&get(db, "ip_allow")).unwrap_or_default() };
    if let Ok(mut w) = RULES.write() { *w = (rules, get(db, "ip_proxy") == "on") }
}

pub fn client_ip(peer: Option<IpAddr>, forwarded: Option<&str>) -> Option<IpAddr> {
    let trust = RULES.read().map(|r| r.1).unwrap_or(false);
    if trust { if let Some(first) = forwarded.and_then(|f| f.split(',').next()).and_then(|s| s.trim().parse::<IpAddr>().ok()) { return Some(first) } }
    peer
}

pub fn allowed(ip: Option<IpAddr>) -> bool { RULES.read().map(|r| allowed_by(&r.0, ip)).unwrap_or(true) }

pub fn ip_settings(db: &Connection, your_ip: Option<IpAddr>) -> Value {
    json!({ "rules": get(db, "ip_allow"), "proxy": get(db, "ip_proxy") == "on", "your_ip": your_ip.map(|i| i.to_string()).unwrap_or_default(),
        "overridden": std::env::var("CRATE_IP_ALLOW").is_ok_and(|v| v == "off") })
}

pub fn ip_save(db: &Connection, text: &str, proxy: bool, peer: Option<IpAddr>, forwarded: Option<&str>) -> Res<()> {
    let rules = parse_rules(text)?;
    let ip = if proxy { forwarded.and_then(|f| f.split(',').next()).and_then(|s| s.trim().parse::<IpAddr>().ok()).or(peer) } else { peer };
    if !allowed_by(&rules, ip) {
        return Err(format!("That list leaves out the address you are using ({}), so you would be locked out. Add it first.", ip.map(|i| i.to_string()).unwrap_or_else(|| "unknown".into())).into());
    }
    put(db, "ip_allow", &rules.iter().map(|r| if r.bits == if r.addr.is_ipv4() { 32 } else { 128 } { r.addr.to_string() } else { format!("{}/{}", r.addr, r.bits) }).collect::<Vec<_>>().join("\n"))?;
    put(db, "ip_proxy", if proxy { "on" } else { "off" })?;
    reload(db);
    Ok(())
}

pub fn health(db: &Connection, db_path: &Path) -> Res<Value> {
    let report = crate::admin::library_report(db, db_path)?;
    let n = |k: &str| report["counts"][k].as_i64().unwrap_or(0);
    let songs = n("songs");
    if songs == 0 { return Ok(json!({ "score": Value::Null, "grade": "Empty", "parts": [], "songs": 0 })) }
    let complete: i64 = db.query_row("SELECT COUNT(*) FROM recordings WHERE trim(IFNULL(title,''))!='' AND trim(IFNULL(artist,''))!='' AND trim(IFNULL(album,''))!='' AND trim(IFNULL(genre,''))!=''", [], |r| r.get(0))?;
    let pct = |good: i64, all: i64| if all <= 0 { 100.0 } else { (good as f64 / all as f64 * 100.0).clamp(0.0, 100.0) };
    let files = n("files");
    let missing = report["missing_files_total"].as_i64().unwrap_or(0);
    let gone = report["unavailable_sources"].as_array().map(|a| a.len() as i64).unwrap_or(0);
    let extra: i64 = report["duplicate_candidates"].as_array().into_iter().flatten().map(|d| d["recordings"].as_i64().unwrap_or(1) - 1).sum();
    let no_track = report["missing_counts"]["track_number"].as_i64().unwrap_or(0);
    let parts = vec![
        ("Tags", 40.0, pct(complete, songs), format!("{complete} of {songs} songs have a title, artist, album and genre"),
            if complete < songs { "Fill in the missing tags with the metadata editor and Records to review below" } else { "" }),
        ("Files", 30.0, (pct(files - missing, files) - 10.0 * gone as f64).max(0.0),
            if missing + gone == 0 { "Every file and music folder can be reached".to_string() } else { format!("{missing} files and {gone} folders can't be reached") },
            if missing + gone > 0 { "Check that drives are connected, then run a scan" } else { "" }),
        ("Duplicates", 15.0, (100.0 - extra as f64 / songs as f64 * 400.0).clamp(0.0, 100.0),
            if extra == 0 { "No songs look like they are listed twice".to_string() } else { format!("{extra} songs may be duplicates of others") },
            if extra > 0 { "Review them in Collection, then merge the ones that are the same song" } else { "" }),
        ("Track numbers", 15.0, pct(songs - no_track, songs),
            if no_track == 0 { "Album tracks are all numbered".to_string() } else { format!("{no_track} album tracks have no number") },
            if no_track > 0 { "Add track numbers so albums play in order" } else { "" }),
    ];
    let score: f64 = parts.iter().map(|(_, w, p, _, _)| w * p / 100.0).sum();
    let score = score.round() as i64;
    let grade = if score >= 90 { "Excellent" } else if score >= 75 { "Good" } else if score >= 50 { "Needs attention" } else { "Poor" };
    Ok(json!({ "score": score, "grade": grade, "songs": songs,
        "parts": parts.into_iter().map(|(name, weight, p, detail, fix)| json!({ "name": name, "weight": weight, "score": p.round(), "detail": detail, "fix": fix })).collect::<Vec<_>>() }))
}

static STARTED: OnceLock<std::time::Instant> = OnceLock::new();
pub fn started() { let _ = STARTED.set(std::time::Instant::now()); }

fn check(id: &str, label: &str, status: &str, detail: String) -> Value { json!({ "id": id, "label": label, "status": status, "detail": detail }) }

fn reachable(host: &str) -> Result<u128, String> {
    use std::net::{TcpStream, ToSocketAddrs};
    let began = std::time::Instant::now();
    let addr = (host, 443u16).to_socket_addrs().map_err(|_| "its name could not be found".to_string())?.next().ok_or("its name could not be found")?;
    TcpStream::connect_timeout(&addr, Duration::from_secs(4)).map_err(|_| "no answer within 4 seconds".to_string())?;
    Ok(began.elapsed().as_millis())
}

pub fn diagnostics(db_path: &Path, lan: bool, setup_code: bool) -> Res<Value> {
    let db = lib::open(db_path)?;
    let mut checks = Vec::new();
    let quick: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0)).unwrap_or_else(|e| e.to_string());
    let size: u64 = ["", "-wal"].iter().map(|x| { let mut p = db_path.as_os_str().to_os_string(); p.push(x); std::fs::metadata(p).map(|m| m.len()).unwrap_or(0) }).sum();
    checks.push(check("database", "Database", if quick == "ok" { "ok" } else { "fail" }, if quick == "ok" { format!("Healthy, {:.1} MB", size as f64 / 1_048_576.0) } else { format!("Integrity check said: {quick}") }));
    let folders: Vec<String> = db.prepare("SELECT path FROM folders")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let bad: Vec<&String> = folders.iter().filter(|f| !f.starts_with("http") && !Path::new(f.as_str()).is_dir()).collect();
    checks.push(check("folders", "Music folders", if bad.is_empty() { "ok" } else { "fail" },
        if folders.is_empty() { "No folders added yet".into() } else if bad.is_empty() { format!("All {} can be read", folders.len()) } else { format!("{} of {} can't be reached: {}", bad.len(), folders.len(), bad.iter().take(3).map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) }));
    checks.push(match crate::transcode::tool() {
        Some(t) => check("ffmpeg", "ffmpeg", "ok", format!("Version {}", if t.version.is_empty() { "unknown" } else { &t.version })),
        None => check("ffmpeg", "ffmpeg", "warn", "Not installed, so formats a browser can't play won't convert".into()),
    });
    let wanted: Vec<(&str, &str)> = [("MusicBrainz", "musicbrainz.org"), ("LRCLIB", "lrclib.net"), ("Deezer", "api.deezer.com"), ("Wikipedia", "en.wikipedia.org"), ("iTunes podcast search", "itunes.apple.com"),
        ("Internet Archive", "archive.org"), ("RadioBrowser", "all.api.radio-browser.info"), ("TuneIn Radio", "opml.radiotime.com")]
        .into_iter().filter(|(name, _)| crate::users::enabled(&db, name).unwrap_or(false)).collect();
    let handles: Vec<_> = wanted.iter().map(|(name, host)| { let (name, host) = (name.to_string(), host.to_string()); std::thread::spawn(move || (name, host.clone(), reachable(&host))) }).collect();
    for h in handles {
        if let Ok((name, host, result)) = h.join() {
            checks.push(match result {
                Ok(ms) => check("service", &name, "ok", format!("{host} answered in {ms} ms")),
                Err(e) => check("service", &name, "warn", format!("{host}: {e}")),
            });
        }
    }
    let backup: Option<(String, i64)> = db.query_row("SELECT status,IFNULL(finished,0) FROM task_runs WHERE task='backup' ORDER BY id DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    checks.push(match backup {
        None => check("backup", "Backups", "warn", "No backup has been made yet".into()),
        Some((st, at)) if st == "completed" && now() - at < 7 * 86400 => check("backup", "Backups", "ok", format!("Last one finished {} day(s) ago", (now() - at) / 86400)),
        Some((st, at)) if st == "completed" => check("backup", "Backups", "warn", format!("The last one is {} days old", (now() - at) / 86400)),
        Some((st, _)) => check("backup", "Backups", "warn", format!("The last backup {st}")),
    });
    let broken: Vec<(String, String)> = db.prepare("SELECT url,last_status FROM webhooks WHERE active=1 AND last_at>0 AND substr(last_status,1,1)<>'2'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let hooks: i64 = db.query_row("SELECT COUNT(*) FROM webhooks WHERE active=1", [], |r| r.get(0))?;
    if hooks > 0 { checks.push(if broken.is_empty() { check("webhooks", "Webhooks", "ok", format!("{hooks} active, last deliveries went through")) } else { check("webhooks", "Webhooks", "warn", format!("{} not delivering: {}", broken.len(), broken.iter().take(2).map(|(u, s)| format!("{u} ({s})")).collect::<Vec<_>>().join("; "))) }) }
    let scrobble_bad: i64 = db.query_row("SELECT COUNT(*) FROM scrobblers WHERE last_error<>''", [], |r| r.get(0))?;
    let scrobble_all: i64 = db.query_row("SELECT COUNT(*) FROM scrobblers", [], |r| r.get(0))?;
    if scrobble_all > 0 { checks.push(if scrobble_bad == 0 { check("scrobble", "Scrobbling", "ok", format!("{scrobble_all} connected")) } else { check("scrobble", "Scrobbling", "warn", format!("{scrobble_bad} of {scrobble_all} connections had a problem. See each person's Scrobbling settings")) }) }
    let feed_errors = crate::podcasts::status().errors.len();
    checks.push(if feed_errors == 0 { check("podcasts", "Podcast feeds", "ok", "No errors on the last refresh".into()) } else { check("podcasts", "Podcast feeds", "warn", format!("{feed_errors} feed(s) failed on the last refresh")) });
    let admins_without: i64 = db.query_row("SELECT COUNT(*) FROM users WHERE admin=1 AND totp_enabled=0", [], |r| r.get(0))?;
    let ip_rules = !get(&db, "ip_allow").trim().is_empty();
    checks.push(if !lan { check("exposure", "Who can connect", "ok", "Only this computer".into()) }
        else if admins_without > 0 && !ip_rules { check("exposure", "Who can connect", "warn", format!("Other devices can connect and {admins_without} admin(s) have no two-factor sign-in. Turn on 2FA or limit the allowed addresses")) }
        else { check("exposure", "Who can connect", "ok", format!("Other devices can connect{}{}", if ip_rules { ", limited to the allowed addresses" } else { "" }, if setup_code { ", setup code set" } else { "" })) });
    let up = STARTED.get().map(|s| s.elapsed().as_secs()).unwrap_or(0);
    checks.push(check("server", "Server", "ok", format!("Tessera {} on {}, running for {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS,
        if up >= 86400 { format!("{} days", up / 86400) } else if up >= 3600 { format!("{} hours", up / 3600) } else { format!("{} minutes", up / 60) })));
    let count = |st: &str| checks.iter().filter(|c| c["status"] == st).count();
    let (okn, warn, fail) = (count("ok"), count("warn"), count("fail"));
    let text = checks.iter().map(|c| format!("[{}] {}: {}", c["status"].as_str().unwrap_or("").to_uppercase(), c["label"].as_str().unwrap_or(""), c["detail"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
    Ok(json!({ "checks": checks, "ok": okn, "warn": warn, "fail": fail, "text": text, "ran": now() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let path = std::env::temp_dir().join(format!("tessera-ops-{}-{:?}.db", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_file(&path);
        lib::open(&path).unwrap()
    }

    #[test]
    fn allow_list_matches_ranges() {
        let rules = parse_rules("192.168.1.0/24, 10.0.0.5\n2001:db8::/32").unwrap();
        let ip = |s: &str| Some(s.parse::<IpAddr>().unwrap());
        assert!(allowed_by(&rules, ip("192.168.1.77")) && allowed_by(&rules, ip("10.0.0.5")) && allowed_by(&rules, ip("2001:db8::9")));
        assert!(!allowed_by(&rules, ip("192.168.2.1")) && !allowed_by(&rules, ip("10.0.0.6")) && !allowed_by(&rules, ip("8.8.8.8")));
        assert!(allowed_by(&rules, ip("127.0.0.1")), "this computer can always get in");
        assert!(allowed_by(&[], ip("8.8.8.8")), "an empty list allows everyone");
        assert!(allowed_by(&parse_rules("192.168.1.0/24").unwrap(), ip("::ffff:192.168.1.5")), "mapped addresses count");
        assert!(parse_rules("nonsense").is_err() && parse_rules("10.0.0.0/40").is_err());
    }

    #[test]
    fn saving_a_list_that_excludes_you_is_refused() {
        let db = db();
        let me = Some("203.0.113.9".parse().unwrap());
        assert!(ip_save(&db, "192.168.1.0/24", false, me, None).is_err());
        assert!(ip_save(&db, "203.0.113.0/24", false, me, None).is_ok());
        assert!(ip_save(&db, "198.51.100.0/24", true, me, Some("198.51.100.7, 10.0.0.1")).is_ok());
        let _ = ip_save(&db, "", false, me, None);
    }

    #[test]
    fn invites_are_spent_and_expire() {
        let db = db();
        let made = invite_create(&db, 0, &json!({ "uses": 2, "days": 1, "note": "For Sam" })).unwrap();
        let code = made["code"].as_str().unwrap().to_string();
        assert_eq!(code.len(), 12);
        assert_eq!(invite_check(&db, &code).as_deref(), Some("For Sam"));
        assert!(join(&db, "wrong", "sam", "longenough1", &Value::Null).is_err());
        assert!(join(&db, &code, "sam", "longenough1", &Value::Null).is_ok());
        assert!(join(&db, &code, "sam", "longenough1", &Value::Null).is_err(), "the name is taken");
        assert!(join(&db, &code.to_uppercase(), "kim", "longenough1", &Value::Null).is_ok());
        assert!(join(&db, &code, "lee", "longenough1", &Value::Null).is_err(), "two uses are spent");
        assert_eq!(invites(&db).unwrap()["invites"][0]["status"], "used up");
        let old = invite_create(&db, 0, &json!({ "uses": 1, "days": 1 })).unwrap()["code"].as_str().unwrap().to_string();
        db.execute("UPDATE invites SET expires=1 WHERE code=?", [&old]).unwrap();
        assert!(invite_check(&db, &old).is_none());
        invite_revoke(&db, &code).unwrap();
        assert!(invites(&db).unwrap()["invites"].as_array().unwrap().len() == 1);
    }

    #[test]
    fn signatures_follow_the_published_recipes() {
        assert_eq!(sign("Jefe", "what do ya want for nothing?"), "sha256=5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        let p = [("method", "auth.getSession".to_string()), ("api_key", "xxxxxxxx".to_string()), ("token", "yyyyyy".to_string())];
        assert_eq!(fm_sig(&p, "mysecret").len(), 32);
        assert_eq!(fm_sig(&p, "mysecret"), fm_sig(&[p[2].clone(), p[0].clone(), p[1].clone()], "mysecret"), "order does not matter");
    }

    #[test]
    fn library_health_scores_the_parts() {
        let path = std::env::temp_dir().join(format!("tessera-health-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = lib::open(&path).unwrap();
        assert!(health(&db, &path).unwrap()["score"].is_null(), "an empty library has no score");
        for (i, (t, a, al, g)) in [("A", "X", "One", "Rock"), ("B", "X", "One", "Rock"), ("C", "", "", ""), ("D", "Y", "Two", "Pop")].iter().enumerate() {
            db.execute("INSERT INTO recordings(id,title,artist,album,genre,song_key) VALUES(?,?,?,?,?,?)", params![i as i64 + 1, t, a, al, g, format!("k{i}")]).unwrap();
        }
        let h = health(&db, &path).unwrap();
        let part = |n: &str| h["parts"].as_array().unwrap().iter().find(|p| p["name"] == n).unwrap()["score"].as_f64().unwrap();
        assert_eq!(part("Tags"), 75.0);
        assert_eq!(part("Duplicates"), 100.0);
        assert!(h["score"].as_i64().unwrap() > 80 && h["score"].as_i64().unwrap() < 100, "{h}");
        db.execute("UPDATE recordings SET song_key='k0' WHERE id IN (2,3)", []).unwrap();
        assert!(part_of(&health(&db, &path).unwrap(), "Duplicates") < 100.0);
        let d = diagnostics(&path, false, false).unwrap();
        assert!(d["checks"].as_array().unwrap().iter().any(|c| c["id"] == "database" && c["status"] == "ok"));
        assert!(d["text"].as_str().unwrap().contains("[OK] Database"));
        let _ = std::fs::remove_file(&path);
    }
    fn part_of(h: &Value, n: &str) -> f64 { h["parts"].as_array().unwrap().iter().find(|p| p["name"] == n).unwrap()["score"].as_f64().unwrap() }
}

pub fn listenbrainz_picks(path: &Path, user: i64) -> Res<Value> {
    let db = lib::open(path)?;
    let name: Option<String> = db.query_row("SELECT name FROM scrobblers WHERE user_id=? AND service='listenbrainz'", [user], |r| r.get(0)).optional()?;
    let Some(name) = name.filter(|n| !n.is_empty()) else { return Ok(json!({ "connected": false, "have": [], "missing": [], "total": 0 })) };
    let cached: Option<String> = db.query_row("SELECT data FROM lb_picks WHERE user_id=? AND tried > strftime('%s','now') - 43200", [user], |r| r.get(0)).optional()?;
    let list: Vec<(String, String)> = match cached.and_then(|s| serde_json::from_str::<Vec<(String, String)>>(&s).ok()) {
        Some(l) => l,
        None => {
            drop(db);
            let url = format!("{}/1/cf/recommendation/user/{}/recording", lb_base(), name.replace('/', ""));
            let got: Value = match web().get(&url).query("count", "50").call() { Ok(r) if r.status() == 200 => r.into_json().unwrap_or_default(), _ => Value::Null };
            let mbids: Vec<String> = got["payload"]["mbids"].as_array().into_iter().flatten().filter_map(|m| m["recording_mbid"].as_str().map(String::from)).collect();
            let mut out = Vec::new();
            if !mbids.is_empty() {
                let meta: Value = web().post(&format!("{}/1/metadata/recording/", lb_base())).send_json(json!({ "recording_mbids": mbids, "inc": "artist" }))
                    .ok().and_then(|r| r.into_json().ok()).unwrap_or_default();
                for m in &mbids {
                    let (t, a) = (meta[m]["recording"]["name"].as_str().unwrap_or(""), meta[m]["artist"]["name"].as_str().unwrap_or(""));
                    if !t.is_empty() && !a.is_empty() { out.push((t.to_string(), a.to_string())) }
                }
            }
            if !out.is_empty() { lib::open(path)?.execute("INSERT OR REPLACE INTO lb_picks VALUES(?,?,strftime('%s','now'))", params![user, serde_json::to_string(&out)?])?; }
            out
        }
    };
    let db = lib::open(path)?;
    let (mut have, mut missing) = (Vec::new(), Vec::new());
    for (t, a) in &list {
        let id: Option<i64> = db.query_row("SELECT id FROM recordings WHERE title=?1 COLLATE NOCASE AND artist=?2 COLLATE NOCASE", [t, a], |r| r.get(0)).optional()?;
        match id {
            Some(id) if lib::recording_accessible(&db, id, user)? && !have.contains(&id) => have.push(id),
            Some(_) => {}
            None => missing.push(json!({ "title": t, "artist": a })),
        }
    }
    Ok(json!({ "connected": true, "have": have, "total": list.len(), "missing": missing.into_iter().take(40).collect::<Vec<_>>() }))
}
