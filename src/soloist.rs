use crate::library::Res;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{io::{Read, Write}, net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs}, path::{Path, PathBuf},
    process::{Child, Command, Stdio}, sync::Mutex, time::{Duration, Instant, SystemTime}};

const NAME: &str = "Spotify Soloist";

pub const SCHEMA: &str = "
-- A Spotify link an admin has attached to a song, so it can be played on the server from the song's own menu.
CREATE TABLE IF NOT EXISTS spotify_links(recording_id INTEGER PRIMARY KEY, uri TEXT NOT NULL);
";
const LIFETIME: u64 = 90 * 24 * 3600;

struct Config { binary: String, device: String, key: String, address: String, auto: bool }

fn config(db: &Connection) -> Res<Config> {
    let saved: Option<String> = db.query_row("SELECT config FROM providers WHERE kind='player' AND name=?", [NAME], |r| r.get::<_, Option<String>>(0)).optional()?.flatten();
    let Some(saved) = saved else { return Err("Set up Spotify first".into()) };
    let v: Value = serde_json::from_str(&crate::secrets::reveal(&saved)).map_err(|_| "Enter the Soloist key again")?;
    let text = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    Ok(Config { binary: text("binary"), device: text("device"), key: text("key"), address: text("address"), auto: v["auto"].as_bool().unwrap_or(false) })
}

fn local(address: &str) -> Res<SocketAddr> {
    let a = address.trim().trim_start_matches("ws://");
    let addr = a.to_socket_addrs().map_err(|_| "Enter the address like 127.0.0.1:9090")?.next().ok_or("Enter the address like 127.0.0.1:9090")?;
    let ok = match addr.ip() {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback(),
    };
    if !ok { return Err("Soloist has no sign-in of its own, so Tessera only talks to one on this computer or your home network".into()) }
    Ok(addr)
}

pub fn save(db: &Connection, a: &Value) -> Res<()> {
    let text = |k: &str| a[k].as_str().unwrap_or("").trim().to_string();
    let old = config(db).ok();
    let binary = text("binary");
    if !binary.is_empty() && !Path::new(&binary).is_file() { return Err("Tessera cannot find a file at that path".into()) }
    let address = text("address");
    if !address.is_empty() { local(&address)?; }
    if binary.is_empty() && address.is_empty() { return Err("Give the path to Soloist, or the address of one that is already running".into()) }
    let mut key = text("key");
    if key.is_empty() { key = old.as_ref().map(|o| o.key.clone()).unwrap_or_default() }
    if !binary.is_empty() && key.is_empty() { return Err("Paste the Soloist key from Spotify for Developers".into()) }
    let device = Some(text("device")).filter(|d| !d.is_empty()).unwrap_or_else(|| "Tessera".into());
    if device.chars().count() > 60 { return Err("Use a shorter speaker name".into()) }
    let auto = a["auto"].as_bool().unwrap_or(false);
    db.execute("INSERT OR REPLACE INTO providers(kind,name,config) VALUES('player',?,?)",
        rusqlite::params![NAME, crate::secrets::seal(&json!({ "binary": binary, "device": device, "key": key, "address": address, "auto": auto }).to_string())?])?;
    Ok(())
}

pub fn remove(db: &Connection) -> Res<()> {
    stop();
    db.execute("DELETE FROM providers WHERE kind='player' AND name=?", [NAME])?;
    Ok(())
}

struct Running { child: Child, started: Instant }
static RUN: Mutex<Option<Running>> = Mutex::new(None);
static LAST_EXIT: Mutex<Option<i32>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

fn dirs(root: &Path) -> (PathBuf, PathBuf) { (root.join("soloist").join("data"), root.join("soloist").join("cache")) }

fn reap() -> bool {
    let mut run = lock(&RUN);
    let Some(r) = run.as_mut() else { return false };
    match r.child.try_wait() {
        Ok(Some(status)) => { *lock(&LAST_EXIT) = status.code(); *run = None; false }
        Ok(None) => true,
        Err(_) => { *run = None; false }
    }
}

pub fn start(db: &Connection, root: &Path) -> Res<()> {
    let c = config(db)?;
    if c.binary.is_empty() { return Err("This setup uses a Soloist you started yourself, so there is nothing to start".into()) }
    if reap() { return Ok(()) }
    if endpoint(&c, root).is_some_and(|a| Link::open(a).is_ok()) { *lock(&LAST_EXIT) = None; return Ok(()) }
    let (data, cache) = dirs(root);
    std::fs::create_dir_all(&data)?;
    std::fs::create_dir_all(&cache)?;
    let _ = std::fs::remove_file(data.join("ws.addr"));
    let _ = std::fs::remove_file(data.join("ws.port"));
    *lock(&LAST_EXIT) = None;
    let child = Command::new(&c.binary)
        .args(["--device-name", &c.device, "--api-key", &c.key, "--ws", "127.0.0.1:0"])
        .arg("--data-dir").arg(&data).arg("--cache-dir").arg(&cache)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|_| "Soloist would not start. Check the path and that the file can be run")?;
    *lock(&RUN) = Some(Running { child, started: Instant::now() });
    Ok(())
}

pub fn stop() {
    if let Some(mut r) = lock(&RUN).take() {
        let _ = r.child.kill();
        let _ = r.child.wait();
    }
}

pub fn autostart(db: &Connection, root: &Path) {
    if config(db).is_ok_and(|c| c.auto && !c.binary.is_empty()) { let _ = start(db, root); }
}

fn endpoint(c: &Config, root: &Path) -> Option<SocketAddr> {
    if !c.address.is_empty() { return local(&c.address).ok() }
    let (data, _) = dirs(root);
    let host = std::fs::read_to_string(data.join("ws.addr")).ok()?;
    let port = std::fs::read_to_string(data.join("ws.port")).ok()?;
    local(&format!("{}:{}", host.trim(), port.trim())).ok()
}

struct Link { stream: TcpStream }

impl Link {
    fn open(addr: SocketAddr) -> Res<Link> {
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|_| "Could not reach Soloist")?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        use base64::Engine;
        let mut nonce = [0u8; 16];
        getrandom::getrandom(&mut nonce).map_err(|_| "No random numbers")?;
        let key = base64::engine::general_purpose::STANDARD.encode(nonce);
        write!(stream, "GET / HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n")?;
        let (mut head, mut b) = (Vec::new(), [0u8; 1]);
        while !head.ends_with(b"\r\n\r\n") {
            if head.len() > 8192 || stream.read(&mut b)? == 0 { return Err("Soloist did not answer like a WebSocket".into()) }
            head.push(b[0]);
        }
        if !head.starts_with(b"HTTP/1.1 101") { return Err("Soloist refused the connection".into()) }
        Ok(Link { stream })
    }

    fn send(&mut self, v: &Value) -> Res<()> {
        let data = v.to_string().into_bytes();
        let mut frame = vec![0x81u8];
        match data.len() {
            n if n < 126 => frame.push(0x80 | n as u8),
            n if n < 65536 => { frame.push(0x80 | 126); frame.extend((n as u16).to_be_bytes()) }
            n => { frame.push(0x80 | 127); frame.extend((n as u64).to_be_bytes()) }
        }
        let mut mask = [0u8; 4];
        getrandom::getrandom(&mut mask).map_err(|_| "No random numbers")?;
        frame.extend(mask);
        frame.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.stream.write_all(&frame)?;
        Ok(())
    }

    fn next(&mut self, within: Duration) -> Res<Option<Value>> {
        let end = Instant::now() + within;
        let mut text: Vec<u8> = Vec::new();
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() { return Ok(None) }
            self.stream.set_read_timeout(Some(left))?;
            let mut h = [0u8; 2];
            match self.stream.read_exact(&mut h) {
                Ok(()) => {}
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(None),
                Err(_) => return Err("Soloist closed the connection".into()),
            }
            let (fin, opcode, masked) = (h[0] & 0x80 != 0, h[0] & 0x0f, h[1] & 0x80 != 0);
            let mut len = (h[1] & 0x7f) as u64;
            let skip = |s: &mut TcpStream, n: usize| -> Res<Vec<u8>> { let mut b = vec![0u8; n]; s.read_exact(&mut b)?; Ok(b) };
            if len == 126 { len = u16::from_be_bytes(skip(&mut self.stream, 2)?.try_into().unwrap_or([0; 2])) as u64 }
            else if len == 127 { len = u64::from_be_bytes(skip(&mut self.stream, 8)?.try_into().unwrap_or([0; 8])) }
            if len > 1_000_000 { return Err("Soloist sent too much at once".into()) }
            let mask = if masked { skip(&mut self.stream, 4)? } else { vec![] };
            let mut body = skip(&mut self.stream, len as usize)?;
            if masked { for (i, b) in body.iter_mut().enumerate() { *b ^= mask[i % 4] } }
            match opcode {
                0x8 => return Err("Soloist closed the connection".into()),
                0x9 => { // ping: answer with the same bytes
                    let mut pong = vec![0x8Au8, 0x80 | body.len().min(125) as u8];
                    let m = [1u8, 2, 3, 4];
                    pong.extend(m);
                    pong.extend(body.iter().take(125).enumerate().map(|(i, b)| b ^ m[i % 4]));
                    self.stream.write_all(&pong)?;
                }
                0x1 | 0x0 => {
                    text.extend(body);
                    if fin {
                        if let Ok(v) = serde_json::from_slice::<Value>(&text) { return Ok(Some(v)) }
                        text.clear();
                    }
                }
                _ => {}
            }
        }
    }

    fn wait(&mut self, kind: &str, within: Duration) -> Res<Option<Value>> {
        let end = Instant::now() + within;
        while let Some(m) = self.next(end.saturating_duration_since(Instant::now()))? {
            if m["type"] == kind { return Ok(Some(m)) }
            if m["type"] == "error" { return Err(m["message"].as_str().unwrap_or("Soloist refused that").to_string().into()) }
        }
        Ok(None)
    }
}

pub fn remind(db: &Connection, root: &Path) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last = lock(&LAST);
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) { return }
        *last = Some(Instant::now());
    }
    let _ = root;
    let Ok(c) = config(db) else { return };
    if c.binary.is_empty() { return }
    reap();
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let left = installed(&c).map(|t| (t + LIFETIME) as i64 - now);
    let text = if *lock(&LAST_EXIT) == Some(10) || left.is_some_and(|l| l <= 0) {
        "Spotify Soloist has expired. Install a newer build to play Spotify on this server.".to_string()
    } else if let Some(l) = left.filter(|l| *l <= 7 * 86400) {
        format!("Spotify Soloist stops working in {} days. Install a newer build.", (l + 86399) / 86400)
    } else { return };
    let admins: Vec<i64> = db.prepare("SELECT id FROM users WHERE admin=1").and_then(|mut q| q.query_map([], |r| r.get(0))?.collect()).unwrap_or_default();
    for id in admins {
        let recent: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM notifications WHERE user_id=? AND kind='soloist' AND created > strftime('%s','now') - 172800)", [id], |r| r.get(0)).unwrap_or(true);
        if !recent { let _ = crate::users::notify(db, id, "soloist", &text, "#/sources"); }
    }
}

pub fn link_get(db: &Connection, id: i64) -> Res<Value> {
    let uri: Option<String> = db.query_row("SELECT uri FROM spotify_links WHERE recording_id=?", [id], |r| r.get(0)).optional()?;
    Ok(json!({ "uri": uri }))
}

pub fn link_set(db: &Connection, id: i64, text: &str) -> Res<()> {
    if text.trim().is_empty() { db.execute("DELETE FROM spotify_links WHERE recording_id=?", [id])?; return Ok(()) }
    let uri = parse_uri(text).filter(|u| u.starts_with("spotify:track:") || u.starts_with("spotify:episode:")).ok_or("Paste a Spotify link to one song")?;
    let known: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM recordings WHERE id=?)", [id], |r| r.get(0))?;
    if !known { return Err("That song is not in the Collection".into()) }
    db.execute("INSERT OR REPLACE INTO spotify_links(recording_id,uri) VALUES(?,?)", rusqlite::params![id, uri])?;
    Ok(())
}

pub fn status(db: &Connection, root: &Path) -> Res<Value> {
    let Ok(c) = config(db) else { return Ok(json!({ "configured": false })) };
    let running = reap();
    let exit = *lock(&LAST_EXIT);
    let mut out = json!({
        "configured": true, "managed": !c.binary.is_empty(), "device": c.device, "auto": c.auto, "address": c.address,
        "has_key": !c.key.is_empty(), "running": running, "expired": exit == Some(10),
        "stopped": exit.filter(|x| *x != 10 && *x != 0), "reachable": false, "logged_in": false,
        "installed": null_if_none(installed(&c)), "update_by": null_if_none(installed(&c).map(|t| t + LIFETIME)),
        "binary": c.binary,
    });
    let Some(addr) = endpoint(&c, root).filter(|_| running || !c.address.is_empty() || dirs(root).0.join("ws.port").is_file()) else { return Ok(out) };
    let Ok(mut link) = Link::open(addr) else { return Ok(out) };
    out["reachable"] = json!(true);
    if let Ok(Some(auth)) = link.wait("auth_state", Duration::from_secs(2)) {
        out["logged_in"] = auth["logged_in"].clone();
        out["is_active"] = auth["is_active"].clone();
        if let Some(n) = auth["device_name"].as_str() { out["device"] = json!(n) }
    }
    if out["logged_in"] == true {
        let _ = link.send(&json!({ "type": "command", "command": "get_state" }));
        if let Ok(Some(state)) = link.wait("playback_state", Duration::from_secs(2)) { out["state"] = brief(&state) }
    }
    Ok(out)
}

fn null_if_none(t: Option<u64>) -> Value { t.map(Value::from).unwrap_or(Value::Null) }

fn installed(c: &Config) -> Option<u64> {
    let t = std::fs::metadata(&c.binary).ok()?.modified().ok()?;
    t.duration_since(SystemTime::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

fn first_text(v: &Value, paths: &[&[&str]]) -> String {
    paths.iter().find_map(|p| p.iter().try_fold(v, |x, k| x.get(*k)).and_then(Value::as_str)).unwrap_or("").to_string()
}

fn brief(s: &Value) -> Value {
    let item = &s["item"];
    let d = &item["decorations"];
    let artist = d["creators"].as_array().map(|a| a.iter()
        .map(|c| first_text(c, &[&["decorations", "identity", "name"], &["identity", "name"], &["name"]]))
        .filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    let status = s["status"].as_str().unwrap_or("idle");
    json!({
        "status": status, "playing": status == "playing" || status == "buffering", "volume": s["volume"], "uri": item["uri"],
        "title": first_text(item, &[&["decorations", "identity", "name"], &["decorations", "name"], &["name"]]),
        "artist": artist,
        "album": first_text(d, &[&["parent", "entity", "decorations", "identity", "name"], &["parent", "entity", "name"], &["parent", "name"]]),
        "position_ms": s["position"]["position_ms"], "duration_ms": d["playback"]["duration_ms"],
        "shuffle": s["options"]["shuffle"], "is_active": s["is_active"],
    })
}

pub fn parse_uri(text: &str) -> Option<String> {
    let t = text.trim();
    let valid = |kind: &str, id: &str| ["track", "album", "playlist", "episode"].contains(&kind) && (10..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric());
    if let Some(rest) = t.strip_prefix("spotify:") {
        let (kind, id) = rest.split_once(':')?;
        return valid(kind, id).then(|| format!("spotify:{kind}:{id}"));
    }
    let rest = t.strip_prefix("https://open.spotify.com/")?;
    let rest = rest.split(['?', '#']).next()?;
    let mut parts = rest.split('/').filter(|p| !p.starts_with("intl-"));
    let (kind, id) = (parts.next()?, parts.next()?);
    valid(kind, id).then(|| format!("spotify:{kind}:{id}"))
}

pub fn command(db: &Connection, root: &Path, a: &Value) -> Res<Value> {
    let c = config(db)?;
    let name = a["command"].as_str().unwrap_or("");
    let mut msg = json!({ "type": "command", "command": name });
    match name {
        "pause" | "skip_next" | "skip_prev" | "activate" | "deactivate" => {}
        "play" => {
            if let Some(link) = a["uri"].as_str().filter(|u| !u.trim().is_empty()) {
                msg["uri"] = json!(parse_uri(link).ok_or("Paste a Spotify link to a song, album, playlist or episode")?);
            }
        }
        "seek" => msg["position_ms"] = json!(a["position_ms"].as_u64().ok_or("Missing position")?),
        "set_volume" => msg["volume"] = json!(a["volume"].as_u64().filter(|v| *v <= 100).ok_or("Volume goes from 0 to 100")?),
        "set_shuffle" => msg["enabled"] = json!(a["enabled"].as_bool().ok_or("Missing setting")?),
        _ => return Err("Unknown control".into()),
    }
    let addr = endpoint(&c, root).ok_or("Soloist is not running")?;
    let mut link = Link::open(addr)?;
    match link.wait("auth_state", Duration::from_secs(2))? {
        Some(auth) if auth["logged_in"] == true => {}
        _ => return Err("Soloist is not signed in yet. Choose it in the Spotify app on your phone first".into()),
    }
    link.send(&msg)?;
    link.wait("command_result", Duration::from_secs(3))?.ok_or("Soloist did not answer")?;
    std::thread::sleep(Duration::from_millis(400));
    link.send(&json!({ "type": "command", "command": "get_state" }))?;
    let state = link.wait("playback_state", Duration::from_secs(2))?.map(|s| brief(&s)).unwrap_or(Value::Null);
    Ok(json!({ "state": state }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_become_uris() {
        assert_eq!(parse_uri("https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC?si=abc").as_deref(), Some("spotify:track:4uLU6hMCjMI75M1A2tKUQC"));
        assert_eq!(parse_uri("https://open.spotify.com/intl-de/album/1DFixLWuPkv3KT3TnV35m3").as_deref(), Some("spotify:album:1DFixLWuPkv3KT3TnV35m3"));
        assert_eq!(parse_uri("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M").as_deref(), Some("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"));
        assert_eq!(parse_uri("https://example.com/track/4uLU6hMCjMI75M1A2tKUQC"), None);
        assert_eq!(parse_uri("spotify:artist:4uLU6hMCjMI75M1A2tKUQC"), None);
        assert_eq!(parse_uri("spotify:track:../../x"), None);
    }

    #[test]
    fn only_near_addresses() {
        assert!(local("127.0.0.1:9090").is_ok());
        assert!(local("ws://192.168.1.20:9090").is_ok());
        assert!(local("8.8.8.8:9090").is_err());
    }
}
