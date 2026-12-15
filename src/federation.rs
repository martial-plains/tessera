use crate::library::Res;
use crate::secrets;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const PROTOCOL: i64 = 1;
const MAX_PEERS: i64 = 200;
const MAX_PENDING: i64 = 50;
const CLOCK_SKEW: i64 = 300;

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn enabled(db: &Connection) -> bool { crate::users::setting(db, "federation").map(|v| v == "on").unwrap_or(false) }

pub fn node_id_for(public: &str) -> String {
    let raw = B64.decode(public).unwrap_or_default();
    hex(&Sha256::digest(&raw))[..16].to_string()
}
pub fn fingerprint(public: &str) -> String {
    let raw = B64.decode(public).unwrap_or_default();
    hex(&Sha256::digest(&raw))[..32].as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).to_string()).collect::<Vec<_>>().join(" ")
}

pub struct Node { pub id: String, pub public: String, key: SigningKey, pub name: String, pub description: String, pub url: String, pub region: String }

pub fn node(db: &Connection) -> Res<Node> {
    let _ = db.execute("ALTER TABLE federation_node ADD COLUMN region TEXT NOT NULL DEFAULT ''", []);
    let row: Option<(String, String, String, String, String)> = db.query_row(
        "SELECT secret,name,description,url,region FROM federation_node WHERE id=1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional()?;
    let (secret, name, description, url, region) = match row {
        Some(r) => r,
        None => {
            let mut seed = [0u8; 32];
            getrandom::getrandom(&mut seed).map_err(|e| e.to_string())?;
            let secret = secrets::seal(&B64.encode(seed))?;
            let name = crate::users::setting(db, "server_name").unwrap_or_default();
            db.execute("INSERT INTO federation_node(id,secret,name,description,url,created) VALUES(1,?,?,'','',?)", params![secret, name, now()])?;
            (secret, name, String::new(), String::new(), String::new())
        }
    };
    let seed = B64.decode(secrets::reveal(&secret)).map_err(|_| "The federation key could not be read")?;
    let seed: [u8; 32] = seed.try_into().map_err(|_| "The federation key could not be read")?;
    let key = SigningKey::from_bytes(&seed);
    let public = B64.encode(key.verifying_key().to_bytes());
    Ok(Node { id: node_id_for(&public), public, key, name, description, url, region })
}

fn info_text(id: &str, public: &str, name: &str) -> String { format!("tessera-node-v1\n{id}\n{public}\n{name}") }

pub fn info(db: &Connection) -> Res<Value> {
    let n = node(db)?;
    let name = if n.name.is_empty() { "Tessera".to_string() } else { n.name.clone() };
    let sig = B64.encode(n.key.sign(info_text(&n.id, &n.public, &name).as_bytes()).to_bytes());
    Ok(json!({ "software": "tessera", "version": env!("CARGO_PKG_VERSION"), "protocol": PROTOCOL, "node_id": n.id, "public_key": n.public,
        "name": name, "description": n.description, "region": n.region, "capabilities": ["charts-v1", "catalog-v1", "social-v1"], "created": db.query_row("SELECT created FROM federation_node WHERE id=1", [], |r| r.get::<_, i64>(0))?,
        "signature": sig }))
}

fn verify_raw(public: &str, message: &[u8], sig: &str) -> bool {
    let Ok(pk) = B64.decode(public) else { return false };
    let Ok(pk): Result<[u8; 32], _> = pk.try_into() else { return false };
    let Ok(vk) = VerifyingKey::from_bytes(&pk) else { return false };
    let Ok(sig) = B64.decode(sig) else { return false };
    let Ok(sig): Result<[u8; 64], _> = sig.try_into() else { return false };
    vk.verify(message, &Signature::from_bytes(&sig)).is_ok()
}

pub fn check_info(v: &Value) -> Res<()> {
    let s = |k: &str| v[k].as_str().unwrap_or("");
    if v["software"] != "tessera" { return Err("That address does not run Tessera".into()) }
    if v["protocol"].as_i64() != Some(PROTOCOL) { return Err("That server speaks a different federation version".into()) }
    if s("node_id") != node_id_for(s("public_key")) { return Err("That server's identity does not match its key".into()) }
    if !verify_raw(s("public_key"), info_text(s("node_id"), s("public_key"), s("name")).as_bytes(), s("signature")) { return Err("That server's description is not signed correctly".into()) }
    Ok(())
}

fn agent() -> ureq::Agent { ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).user_agent("Tessera/0.4 federation").build() }

pub fn clean_url(raw: &str) -> Res<String> {
    let t = raw.trim().trim_end_matches('/');
    if !(t.starts_with("http://") || t.starts_with("https://")) { return Err("Start the address with https:// (or http:// on a home network)".into()) }
    if t.len() > 200 || t.contains(['?', '#', ' ']) { return Err("That address does not look right".into()) }
    if t.split('/').nth(2).unwrap_or("").is_empty() { return Err("That address does not look right".into()) }
    Ok(t.to_string())
}

fn fetch_info(url: &str) -> Res<Value> {
    let r = agent().get(&format!("{url}/federation/v1/info")).call().map_err(|e| format!("Could not reach {url}: {}", short(&e.to_string())))?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 65_536), &mut bytes)?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| "That address did not answer like Tessera")?;
    check_info(&v)?;
    Ok(v)
}
fn short(s: &str) -> String { s.chars().take(120).collect() }

fn sign_request(n: &Node, method: &str, path: &str, date: i64, body: &[u8], target: &str) -> String {
    let msg = format!("tessera-v1\n{method}\n{path}\n{date}\n{}\n{target}", hex(&Sha256::digest(body)));
    B64.encode(n.key.sign(msg.as_bytes()).to_bytes())
}

pub fn send(n: &Node, peer_url: &str, peer_id: &str, path: &str, body: &Value) -> Res<Value> {
    let bytes = serde_json::to_vec(body)?;
    let date = now();
    let sig = sign_request(n, "POST", path, date, &bytes, peer_id);
    let res = agent().post(&format!("{peer_url}{path}")).set("Content-Type", "application/json")
        .set("X-Tessera-Node", &n.id).set("X-Tessera-Date", &date.to_string()).set("X-Tessera-Signature", &sig)
        .send_bytes(&bytes);
    match res {
        Ok(r) => { let mut out = Vec::new(); std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 65_536), &mut out)?; Ok(serde_json::from_slice(&out).unwrap_or(json!({}))) }
        Err(ureq::Error::Status(c, r)) => {
            let body = r.into_json::<Value>().ok().unwrap_or(Value::Null);
            let mut msg = body["error"].as_str().map(String::from).unwrap_or_default();
            if let Some(theirs) = body["now"].as_i64() {
                let diff = (theirs - now()).abs();
                if diff > CLOCK_SKEW { msg = format!("{msg}. Its clock is {} minutes {} yours. Set both servers to automatic time", diff / 60, if theirs > now() { "ahead of" } else { "behind" }) }
            }
            Err(format!("{} answered {c}{}", short(peer_url), if msg.is_empty() { String::new() } else { format!(": {msg}") }).into())
        }
        Err(e) => Err(format!("Could not reach {}: {}", short(peer_url), short(&e.to_string())).into()),
    }
}

pub fn get_signed(n: &Node, peer_url: &str, peer_id: &str, path: &str, range: Option<&str>) -> Res<ureq::Response> {
    let date = now();
    let sig = sign_request(n, "GET", path, date, b"", peer_id);
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(8)).timeout_read(Duration::from_secs(30)).user_agent("Tessera/0.4 federation").build();
    let mut req = agent.get(&format!("{peer_url}{path}")).set("X-Tessera-Node", &n.id).set("X-Tessera-Date", &date.to_string()).set("X-Tessera-Signature", &sig);
    if let Some(r) = range { req = req.set("Range", r) }
    match req.call() {
        Ok(r) => Ok(r),
        Err(ureq::Error::Status(c, _)) => Err(format!("{} answered {c}", short(peer_url)).into()),
        Err(e) => Err(format!("Could not reach {}: {}", short(peer_url), short(&e.to_string())).into()),
    }
}

pub fn incoming_get(db: &Connection, r: &Signed) -> Result<(), (u16, Value)> {
    let fail = |c: u16, m: &str| (c, json!({ "error": m, "now": now() }));
    if !enabled(db) { return Err(fail(404, "Federation is off here")) }
    let known: Option<(String, String)> = db.query_row("SELECT public_key,status FROM federation_peers WHERE node_id=?", [r.node], |x| Ok((x.get(0)?, x.get(1)?))).ok();
    let Some((pk, status)) = known else { return Err(fail(404, "Unknown server")) };
    if status != "trusted" { return Err(fail(403, "Not connected")) }
    verify_request(db, r, &pk).map_err(|e| fail(401, &e.to_string()))
}

pub fn overview(db: &Connection) -> Res<Value> {
    let n = node(db)?;
    let mut st = db.prepare("SELECT id,url,node_id,name,description,public_key,status,added,last_seen,last_error FROM federation_peers ORDER BY status='incoming' DESC, name COLLATE NOCASE")?;
    let peers: Vec<Value> = st.query_map([], |r| {
        let pk: String = r.get(5)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "url": r.get::<_, String>(1)?, "node_id": r.get::<_, String>(2)?, "name": r.get::<_, String>(3)?,
            "description": r.get::<_, String>(4)?, "fingerprint": fingerprint(&pk), "status": r.get::<_, String>(6)?, "added": r.get::<_, i64>(7)?,
            "last_seen": r.get::<_, Option<i64>>(8)?, "last_error": r.get::<_, String>(9)? }))
    })?.collect::<Result<_, _>>()?;
    Ok(json!({ "enabled": enabled(db), "protocol": PROTOCOL, "node_id": n.id, "public_key": n.public, "fingerprint": fingerprint(&n.public),
        "name": n.name, "description": n.description, "url": n.url, "region": n.region, "peers": peers, "groups": groups(db)?,
        "share_catalog": crate::users::setting(db, "fed_share_catalog").map(|v| v == "on").unwrap_or(false), "share_audio": crate::users::setting(db, "fed_share_audio").map(|v| v == "on").unwrap_or(false) }))
}

pub fn groups(db: &Connection) -> Res<Vec<Value>> {
    let mut st = db.prepare("SELECT id,name,include_me FROM federation_groups ORDER BY name COLLATE NOCASE")?;
    let rows: Vec<(i64, String, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for (id, name, me) in rows {
        let mut m = db.prepare("SELECT node_id FROM federation_group_members WHERE group_id=? ORDER BY node_id")?;
        let members: Vec<String> = m.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        out.push(json!({ "id": id, "name": name, "include_me": me != 0, "members": members }));
    }
    Ok(out)
}
pub fn group_save(db: &Connection, id: Option<i64>, name: &str, include_me: bool, members: &[String]) -> Res<()> {
    let name: String = name.trim().chars().take(60).collect();
    if name.is_empty() { return Err("Give the community a name".into()) }
    if members.len() > 100 { return Err("That is too many servers for one community".into()) }
    let id = match id {
        Some(id) => { db.execute("UPDATE federation_groups SET name=?, include_me=? WHERE id=?", params![name, include_me, id])?; id }
        None => {
            let n: i64 = db.query_row("SELECT COUNT(*) FROM federation_groups", [], |r| r.get(0))?;
            if n >= 30 { return Err("That is the most communities one server can have".into()) }
            db.execute("INSERT INTO federation_groups(name,include_me) VALUES(?,?)", params![name, include_me])?; db.last_insert_rowid()
        }
    };
    db.execute("DELETE FROM federation_group_members WHERE group_id=?", [id])?;
    for m in members { db.execute("INSERT OR IGNORE INTO federation_group_members(group_id,node_id) VALUES(?,?)", params![id, m])?; }
    Ok(())
}
pub fn group_delete(db: &Connection, id: i64) -> Res<()> {
    db.execute("DELETE FROM federation_group_members WHERE group_id=?", [id])?;
    db.execute("DELETE FROM federation_groups WHERE id=?", [id])?; Ok(())
}

pub fn save_node(db: &Connection, name: Option<&str>, description: Option<&str>, url: Option<&str>, region: Option<&str>) -> Res<()> {
    node(db)?;
    if let Some(v) = region { db.execute("UPDATE federation_node SET region=? WHERE id=1", [v.trim().chars().take(40).collect::<String>()])?; }
    if let Some(v) = name { db.execute("UPDATE federation_node SET name=? WHERE id=1", [v.trim().chars().take(60).collect::<String>()])? ; }
    if let Some(v) = description { db.execute("UPDATE federation_node SET description=? WHERE id=1", [v.trim().chars().take(300).collect::<String>()])?; }
    if let Some(v) = url { let u = if v.trim().is_empty() { String::new() } else { clean_url(v)? }; db.execute("UPDATE federation_node SET url=? WHERE id=1", [u])?; }
    Ok(())
}

fn peer_row(db: &Connection, id: i64) -> Res<(String, String, String, String)> {
    db.query_row("SELECT url,node_id,public_key,status FROM federation_peers WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?.ok_or_else(|| "That server is not in the list".into())
}
fn must_be_ready(db: &Connection) -> Res<Node> {
    if !enabled(db) { return Err("Turn federation on first".into()) }
    let n = node(db)?;
    if n.url.is_empty() { return Err("Set this server's public address first, so others know where to reach it".into()) }
    Ok(n)
}
fn mark(db: &Connection, id: i64, status: Option<&str>, err: &str) -> Res<()> {
    if let Some(s) = status { db.execute("UPDATE federation_peers SET status=? WHERE id=?", params![s, id])?; }
    db.execute("UPDATE federation_peers SET last_error=?, last_seen=CASE WHEN ?='' THEN ? ELSE last_seen END WHERE id=?", params![err, err, now(), id])?;
    Ok(())
}

pub type Db = std::sync::Arc<std::sync::Mutex<Connection>>;
fn l(db: &Db) -> std::sync::MutexGuard<'_, Connection> { db.lock().unwrap_or_else(|e| e.into_inner()) }

pub fn add_peer(db: &Db, raw_url: &str) -> Res<Value> {
    let (n, url, existing, count) = {
        let c = l(db);
        let n = must_be_ready(&c)?;
        let url = clean_url(raw_url)?;
        let existing: Option<i64> = c.query_row("SELECT id FROM federation_peers WHERE url=?", [&url], |r| r.get(0)).optional()?;
        let count: i64 = c.query_row("SELECT COUNT(*) FROM federation_peers", [], |r| r.get(0))?;
        (n, url, existing, count)
    };
    if let Some(id) = existing {
        let status = peer_row(&l(db), id)?.3;
        return if status == "incoming" { accept(db, id) } else { check(db, id) };
    }
    if count >= MAX_PEERS { return Err("That is the most servers one node can list".into()) }
    if url == n.url { return Err("That is this server".into()) }
    let theirs = fetch_info(&url)?;
    let s = |k: &str| theirs[k].as_str().unwrap_or("").to_string();
    if s("node_id") == n.id { return Err("That is this server".into()) }
    let id = {
        let c = l(db);
        if c.query_row("SELECT 1 FROM federation_peers WHERE node_id=?", [s("node_id")], |r| r.get::<_, i64>(0)).optional()?.is_some() { return Err("That server is already in the list under another address".into()) }
        c.execute("INSERT INTO federation_peers(url,node_id,name,description,public_key,protocol,status,added,last_error) VALUES(?,?,?,?,?,?,'outgoing',?,'')",
            params![url, s("node_id"), s("name"), s("description"), s("public_key"), PROTOCOL, now()])?;
        c.last_insert_rowid()
    };
    check(db, id)
}

pub fn check(db: &Db, id: i64) -> Res<Value> {
    let (n, url, pid, status, mine) = {
        let c = l(db);
        let n = must_be_ready(&c)?;
        let (url, pid, _pk, status) = peer_row(&c, id)?;
        (n, url, pid, status, info(&c)?)
    };
    if status == "blocked" { return Err("That server is blocked".into()) }
    let reply = if status == "outgoing" { send(&n, &url, &pid, "/federation/v1/request", &json!({ "url": n.url, "info": mine })) }
        else { send(&n, &url, &pid, "/federation/v1/ping", &json!({})) };
    let c = l(db);
    match reply {
        Ok(v) => {
            let theirs = v["status"].as_str().unwrap_or("");
            let now_status = peer_row(&c, id).map(|r| r.3).unwrap_or_default();
            let new = match (now_status.as_str(), theirs) {
                ("outgoing", "trusted") => Some("trusted"),
                ("trusted", t) if t != "trusted" => Some("outgoing"),
                _ => None,
            };
            mark(&c, id, new, "")?;
        }
        Err(e) => mark(&c, id, None, &e.to_string())?,
    }
    overview(&c)
}

pub fn accept(db: &Db, id: i64) -> Res<Value> {
    let (n, url, pid, pk, status) = { let c = l(db); let n = must_be_ready(&c)?; let (u, i, k, s) = peer_row(&c, id)?; (n, u, i, k, s) };
    if status != "incoming" { return Err("There is no request from that server".into()) }
    let theirs = fetch_info(&url)?;
    if theirs["public_key"].as_str() != Some(pk.as_str()) || theirs["node_id"].as_str() != Some(pid.as_str()) {
        return Err("The server at that address has a different key than the one that asked. It was not accepted".into());
    }
    l(db).execute("UPDATE federation_peers SET status='trusted', name=?, description=?, last_error='' WHERE id=?",
        params![theirs["name"].as_str().unwrap_or(""), theirs["description"].as_str().unwrap_or(""), id])?;
    if let Err(e) = send(&n, &url, &pid, "/federation/v1/accepted", &json!({})) { mark(&l(db), id, None, &format!("Accepted here, but they have not been told yet: {e}"))? }
    overview(&l(db))
}

pub fn block(db: &Connection, id: i64, on: bool) -> Res<Value> {
    peer_row(db, id)?;
    db.execute("UPDATE federation_peers SET status=? WHERE id=?", params![if on { "blocked" } else { "incoming" }, id])?;
    overview(db)
}

pub fn remove(db: &Db, id: i64) -> Res<Value> {
    let (told, url, pid) = {
        let c = l(db);
        let (url, pid, _, status) = peer_row(&c, id)?;
        let n = if status != "blocked" && enabled(&c) { node(&c).ok().filter(|n| !n.url.is_empty()) } else { None };
        (n, url, pid)
    };
    if let Some(n) = told { let _ = send(&n, &url, &pid, "/federation/v1/removed", &json!({})); }
    let c = l(db);
    c.execute("DELETE FROM federation_peers WHERE id=?", [id])?;
    overview(&c)
}

pub struct Signed<'a> { pub method: &'a str, pub path: &'a str, pub node: &'a str, pub date: &'a str, pub signature: &'a str, pub body: &'a [u8] }

fn verify_request(db: &Connection, r: &Signed, public: &str) -> Res<()> {
    let n = node(db)?;
    let date: i64 = r.date.parse().map_err(|_| "Bad date")?;
    if (now() - date).abs() > CLOCK_SKEW { return Err("The clock differs too much between the servers".into()) }
    let msg = format!("tessera-v1\n{}\n{}\n{}\n{}\n{}", r.method, r.path, date, hex(&Sha256::digest(r.body)), n.id);
    if !verify_raw(public, msg.as_bytes(), r.signature) { return Err("Bad signature".into()) }
    Ok(())
}

pub fn incoming(db: &Connection, r: &Signed) -> (u16, Value) {
    let fail = |c: u16, m: &str| (c, json!({ "error": m, "now": now() }));
    if !enabled(db) { return fail(404, "Federation is off here") }
    let known: Option<(i64, String, String)> = db.query_row("SELECT id,public_key,status FROM federation_peers WHERE node_id=?", [r.node], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?))).ok();
    if r.path == "/federation/v1/request" {
        let body: Value = serde_json::from_slice(r.body).unwrap_or(Value::Null);
        let theirs = &body["info"];
        if check_info(theirs).is_err() || theirs["node_id"].as_str() != Some(r.node) { return fail(400, "Bad description") }
        let public = theirs["public_key"].as_str().unwrap_or("");
        if let Err(e) = verify_request(db, r, public) { return fail(401, &e.to_string()) }
        let Ok(url) = clean_url(body["url"].as_str().unwrap_or("")) else { return fail(400, "Bad address") };
        if let Some((id, pk, status)) = known {
            if pk != public { return fail(403, "That identity is already known with a different key") }
            return match status.as_str() {
                "blocked" => fail(403, "Not accepted"),
                "outgoing" => { let _ = db.execute("UPDATE federation_peers SET status='trusted', last_error='' WHERE id=?", [id]); (200, json!({ "status": "trusted" })) }
                s => (200, json!({ "status": if s == "trusted" { "trusted" } else { "pending" } })),
            };
        }
        let pending: i64 = db.query_row("SELECT COUNT(*) FROM federation_peers WHERE status='incoming'", [], |x| x.get(0)).unwrap_or(0);
        let total: i64 = db.query_row("SELECT COUNT(*) FROM federation_peers", [], |x| x.get(0)).unwrap_or(0);
        if pending >= MAX_PENDING || total >= MAX_PEERS { return fail(429, "Too many requests waiting here") }
        let s = |k: &str| theirs[k].as_str().unwrap_or("").chars().take(300).collect::<String>();
        let ok = db.execute("INSERT OR IGNORE INTO federation_peers(url,node_id,name,description,public_key,protocol,status,added,last_error) VALUES(?,?,?,?,?,?, 'incoming',?,'')",
            params![url, s("node_id"), s("name"), s("description"), s("public_key"), PROTOCOL, now()]).is_ok();
        return if ok { (200, json!({ "status": "pending" })) } else { fail(500, "Could not save the request") };
    }
    let Some((id, pk, status)) = known else { return fail(404, "Unknown server") };
    if status == "blocked" { return fail(403, "Not accepted") }
    if let Err(e) = verify_request(db, r, &pk) { return fail(401, &e.to_string()) }
    let _ = db.execute("UPDATE federation_peers SET last_seen=?, last_error='' WHERE id=?", params![now(), id]);
    match r.path {
        "/federation/v1/ping" => (200, json!({ "status": if status == "trusted" { "trusted" } else { "pending" }, "node_id": node(db).map(|n| n.id).unwrap_or_default() })),
        "/federation/v1/accepted" => {
            if status == "outgoing" { let _ = db.execute("UPDATE federation_peers SET status='trusted' WHERE id=?", [id]); }
            (200, json!({ "status": "trusted" }))
        }
        "/federation/v1/removed" => { let _ = db.execute("DELETE FROM federation_peers WHERE id=?", [id]); (200, json!({})) }
        "/federation/v1/social" => {
            if status != "trusted" { return fail(403, "Not connected") }
            crate::social::serve(db, r.node, r.body)
        }
        "/federation/v1/catalog" => {
            if status != "trusted" { return fail(403, "Not connected") }
            crate::discovery::serve(db, r.body)
        }
        "/federation/v1/charts" => {
            if status != "trusted" { return fail(403, "Not connected") }
            crate::netcharts::serve(db, r.body)
        }
        _ => fail(404, "Unknown call"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_follow_keys() {
        let k = SigningKey::from_bytes(&[7u8; 32]);
        let public = B64.encode(k.verifying_key().to_bytes());
        let id = node_id_for(&public);
        assert_eq!(id.len(), 16);
        let info = json!({ "software": "tessera", "protocol": 1, "node_id": id, "public_key": public, "name": "A",
            "signature": B64.encode(k.sign(info_text(&id, &public, "A").as_bytes()).to_bytes()) });
        assert!(check_info(&info).is_ok());
        let mut forged = info.clone(); forged["name"] = json!("B");
        assert!(check_info(&forged).is_err());
        let mut other = info.clone(); other["node_id"] = json!("0000000000000000");
        assert!(check_info(&other).is_err());
    }
    #[test]
    fn urls() {
        assert_eq!(clean_url(" https://a.example/ ").unwrap(), "https://a.example");
        assert!(clean_url("ftp://a").is_err());
        assert!(clean_url("https://").is_err());
        assert!(clean_url("https://a.example/?x=1").is_err());
    }
}
