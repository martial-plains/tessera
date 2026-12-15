//! Tessera
mod web;
mod extras;
mod federation;
mod netcharts;
mod discovery;
mod social;
mod library;
mod ops;
mod stories;
mod genres;
mod lang;
mod loudness;
mod party;
mod backup;
mod admin;
mod meta;
mod users;
mod podcasts;
mod providers;
mod radio;
mod recommend;
mod secrets;
mod totp;
mod speakers;
mod dlna;
mod chromecast;
mod sound;
mod hue;
mod mcp;
mod soloist;
mod addons;
mod applemusic;
mod tasks;
mod transcode;
use library::{self as lib, Res};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{json, Value};
use std::{collections::HashMap, env, fs::File, io::Read, path::PathBuf,
    process::Command, sync::{atomic::Ordering::Relaxed, Arc, LazyLock, Mutex}, thread};
use web::{Header, Method, Request, Response};

const PAGE: &str = include_str!("../web/index.html");
type Db = Arc<Mutex<Connection>>;
static USER_STREAMS: LazyLock<Mutex<HashMap<i64, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

struct UserStreamPermit(i64);

impl Drop for UserStreamPermit {
    fn drop(&mut self) {
        let mut streams = USER_STREAMS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = streams.get_mut(&self.0) {
            *count = count.saturating_sub(1);
            if *count == 0 { streams.remove(&self.0); }
        }
    }
}

fn acquire_user_stream(user_id: i64, limit: i64) -> Option<UserStreamPermit> {
    let mut streams = USER_STREAMS.lock().unwrap_or_else(|e| e.into_inner());
    if limit > 0 && streams.get(&user_id).copied().unwrap_or(0) >= limit as usize { return None }
    *streams.entry(user_id).or_default() += 1;
    Some(UserStreamPermit(user_id))
}

fn header(name: &str, value: &str) -> Header { Header::new(name, value) }

fn get<'a>(req: &'a Request, name: &'static str) -> Option<&'a str> {
    req.headers().iter().find(|h| h.is(name)).map(|h| h.value.as_str())
}

fn full_folder(path: &str) -> Res<String> {
    let mut p = path.trim().trim_matches('"').to_string();
    if let (Some(rest), Some(home)) = (p.strip_prefix('~'), env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"))) {
        p = format!("{}{rest}", home.to_string_lossy());
    }
    if p.is_empty() || !PathBuf::from(&p).is_dir() { return Err("That folder was not found".into()) }
    Ok(std::path::absolute(&p)?.components().collect::<PathBuf>().to_string_lossy().into_owned())
}

fn mount_network_share(kind: &str, server: &str, share: &str, user: &str, secret: &str, root: &std::path::Path) -> Res<String> {
    let server = server.trim().trim_matches('/').trim();
    let share = share.trim().trim_matches('/').trim();
    if server.is_empty() || share.is_empty() { return Err("Enter the server address and share path".into()) }
    let safe = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect::<String>();
    let mount_dir = root.join("mounts").join(format!("{}_{}_{}", safe(kind), safe(server), safe(&share.replace('/', "_"))));
    std::fs::create_dir_all(&mount_dir)?;

    let already = Command::new("mount").output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains(&*mount_dir.to_string_lossy()))
        .unwrap_or(false);
    if !already {
        let out = match kind {
            "smb" => {
                let enc = |v: &str| v.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
                let auth = if user.is_empty() { String::new() } else if secret.is_empty() { format!("{}@", enc(user)) } else { format!("{}:{}@", enc(user), enc(secret)) };
                let spec = format!("//{auth}{server}/{share}");
                if cfg!(target_os = "macos") {
                    Command::new("mount_smbfs").arg(&spec).arg(&mount_dir).output()
                } else {
                    let uid = Command::new("id").arg("-u").output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default().trim().to_string();
                    let gid = Command::new("id").arg("-g").output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default().trim().to_string();
                    let uid = if uid.is_empty() { "0".to_string() } else { uid };
                    let gid = if gid.is_empty() { "0".to_string() } else { gid };

                    let cred_path = root.join("mounts").join(format!(".cred_{}_{}", safe(server), safe(&share.replace('/', "_"))));
                    let has_creds = !user.is_empty() || !secret.is_empty();
                    if has_creds {
                        let _ = std::fs::write(&cred_path, format!("username={}\npassword={}\ndomain=\n", user.replace('\n', ""), secret.replace('\n', "")));
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::PermissionsExt;
                            let _ = std::fs::set_permissions(&cred_path, std::fs::Permissions::from_mode(0o600));
                        }
                    }
                    let base = if has_creds {
                        format!("credentials={},iocharset=utf8", cred_path.to_string_lossy().replace(',', "%2C"))
                    } else {
                        "guest,iocharset=utf8".to_string()
                    };
                    let run = |opts: &str| {
                        let mut cmd = Command::new("mount");
                        cmd.args(["-t", "cifs", &format!("//{server}/{share}"), &mount_dir.to_string_lossy(), "-o", opts]);
                        let out = cmd.output();
                        match out {
                            Err(_) => {
                                let mut c2 = Command::new("mount.cifs");
                                c2.args([&format!("//{server}/{share}"), &mount_dir.to_string_lossy().into_owned(), "-o", opts]);
                                c2.output()
                            }
                            other => other,
                        }
                    };
                    let attempts = [
                        format!("{base},vers=3.0,uid={uid},gid={gid},file_mode=0777,dir_mode=0777,noperm"),
                        format!("{base},vers=3.0,sec=ntlmssp,uid={uid},gid={gid},file_mode=0777,dir_mode=0777,noperm"),
                        format!("{base},vers=2.1,uid={uid},gid={gid},file_mode=0777,dir_mode=0777,noperm"),
                        format!("{base},vers=1.0,sec=ntlm,uid={uid},gid={gid},file_mode=0777,dir_mode=0777,noperm"),
                        format!("{base},vers=3.0,uid={uid},gid={gid},noperm"),
                        format!("{base},vers=3.0"),
                    ];
                    let mut last = run(&attempts[0]);
                    for opts in attempts.iter().skip(1) {
                        match &last {
                            Ok(o) if !o.status.success() => last = run(opts),
                            _ => break,
                        }
                    }
                    last
                }
            }
            "nfs" => {
                let export = if share.starts_with('/') { share.to_string() } else { format!("/{share}") };
                let spec = format!("{server}:{export}");
                Command::new("mount").args(["-t", "nfs", &spec, &mount_dir.to_string_lossy()]).output()
            }
            _ => return Err("Unknown connection type".into()),
        }.map_err(|e| format!("Could not mount share: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let err = if err.is_empty() { String::from_utf8_lossy(&out.stdout).trim().to_string() } else { err };
            if !err.to_lowercase().contains("already mounted") {
                let lower = err.to_lowercase();
                let hint = if lower.contains("permission denied") || lower.contains("operation not permitted") {
                    " Check username/password, and that Tessera has permission to mount shares (in Docker/Home Assistant it may need privileged access; otherwise mount the share on the host and use \"Folder already mounted on this computer\")."
                } else if lower.contains("no such file or directory") {
                    " Check the share name/path."
                } else { "" };
                return Err(if err.is_empty() { "Could not connect to the share. Check the address/share and that this system can mount it.".into() }
                    else { format!("Could not connect: {err}.{hint}") }.into());
            }
        }
    }
    if !mount_dir.is_dir() { return Err("The share did not mount".into()) }
    std::fs::read_dir(&mount_dir).map_err(|_| "The share mounted but could not be read")?;
    full_folder(&mount_dir.to_string_lossy())
}

fn set_name(db: &Connection, source: &str, a: &Value) -> Res<()> {
    let name: String = a["name"].as_str().unwrap_or("").trim().chars().take(60).collect();
    db.execute("INSERT OR REPLACE INTO names VALUES(?,?,?)", [source, name.as_str(), a["type"].as_str().unwrap_or("")])?;
    Ok(())
}

fn forget(db: &Connection, source: &str) -> Res<()> {
    db.execute("DELETE FROM files WHERE folder=?", [source])?;
    db.execute("DELETE FROM names WHERE source=?", [source])?;
    Ok(())
}

fn remote_address(kind: &str, url: &str) -> Res<String> {
    if !["WebDAV", "Plex Media Server library", "Bandcamp", "Subsonic", "Jellyfin"].contains(&kind) { return Err("Unknown kind of source".into()) }
    let url = if kind == "Bandcamp" { providers::bandcamp_address() } else { url.trim().trim_end_matches('/').to_string() };
    if !radio::web_link(&url) { return Err("Enter an address starting with http".into()) }
    let url = if kind == "Subsonic" && !url.ends_with("/rest") { format!("{url}/rest") } else { url };
    Ok(if kind == "WebDAV" { format!("{url}/") } else { url })
}

fn from_form(db: &Connection, a: &Value) -> Res<providers::Remote> {
    let saved = match a["id"].as_i64() { Some(id) => Some(providers::remote(db, id)?), None => None };
    let kind = saved.as_ref().map(|r| r.kind.clone()).unwrap_or_else(|| a["kind"].as_str().unwrap_or("").to_string());
    let url = remote_address(&kind, a["url"].as_str().unwrap_or(""))?;
    let user = a["user"].as_str().unwrap_or("").to_string();
    let mut secret = a["secret"].as_str().unwrap_or("").to_string();
    if let (true, Some(old)) = (secret.is_empty(), saved) {
        if !providers::same_server(&old.url, &url) { return Err("Enter the password or token again for the new address".into()) }
        secret = old.secret;
    }
    Ok(providers::Remote { kind, url, user, secret })
}

fn action(db: &Connection, name: &str, a: &Value) -> Res<Value> {
    let int = |k: &str| a[k].as_i64().ok_or_else(|| format!("Missing {k}"));
    let text = |k: &str| a[k].as_str().ok_or_else(|| format!("Missing {k}"));
    match name {
        "add_folder" => {
            if !users::enabled(db, "Filesystem (local disk)")? && !users::enabled(db, "Filesystem (remote share)")? {
                return Err("Add a Filesystem music provider first".into());
            }
            let full = full_folder(text("path")?)?;
            db.execute("INSERT OR IGNORE INTO folders VALUES(?)", [&full])?;
            set_name(db, &full, a)?;
        }
        "update_folder" => {
            let (old, full) = (text("old")?, full_folder(text("path")?)?);
            if old != full {
                forget(db, old)?;
                db.execute("DELETE FROM folders WHERE path=?", [old])?;
                db.execute("INSERT OR IGNORE INTO folders VALUES(?)", [&full])?;
                lib::prune(db)?;
            }
            set_name(db, &full, a)?;
        }
        "name_source" => set_name(db, text("source")?, a)?,
        "update_home" => speakers::save(db, a)?,
        "remove_folder" => {
            forget(db, text("path")?)?;
            db.execute("DELETE FROM folders WHERE path=?", [text("path")?])?;
            lib::prune(db)?;
        }
        "remove_item" => {
            forget(db, text("folder")?)?;
            db.execute("DELETE FROM items WHERE folder=?", [text("folder")?])?;
            lib::prune(db)?;
        }
        "scan" => {}
        "add_remote" => {
            let r = from_form(db, a)?;
            if !users::enabled(db, &r.kind)? { return Err(format!("Add the {} provider first", r.kind).into()) }
            db.execute("INSERT INTO remotes(kind,url,user,secret) VALUES(?,?,?,?)", [&r.kind, &r.url, &r.user, &secrets::seal(&r.secret)?])?;
            set_name(db, &format!("remote:{}", db.last_insert_rowid()), a)?;
        }
        "update_remote" => {
            let (id, r) = (int("id")?, from_form(db, a)?);
            db.execute("UPDATE remotes SET url=?,user=?,secret=? WHERE id=?", rusqlite::params![r.url, r.user, secrets::seal(&r.secret)?, id])?;
            set_name(db, &format!("remote:{id}"), a)?;
        }
        "remove_remote" => {
            forget(db, &format!("remote:{}", int("id")?))?;
            db.execute("DELETE FROM remotes WHERE id=?", [int("id")?])?;
            lib::prune(db)?;
        }
        "sync_remotes" => {}
        "merge" => lib::merge(db, int("keep")?, int("other")?)?,
        "split" => lib::split(db, int("file")?)?,
        _ => return Err("Unknown action".into()),
    }
    Ok(json!({}))
}

fn system_accent() -> Option<&'static str> {
    if !cfg!(target_os = "macos") { return None }
    let out = std::process::Command::new("defaults").args(["read", "-g", "AppleAccentColor"]).output().ok()?;
    Some(mac_colour(String::from_utf8_lossy(&out.stdout).trim()))
}

fn mac_colour(value: &str) -> &'static str {
    match value {
        "-1" => "#8c8c8c", "0" => "#ff5257", "1" => "#f7821b", "2" => "#ffc600",
        "3" => "#62ba46", "5" => "#a550a7", "6" => "#f74f9e",
        _ => "#007aff", // blue, also what "Multicolour" (no setting) shows
    }
}

fn send_json(req: Request, status: u16, body: Value) -> Res<()> {
    req.respond(Response::from_string(body.to_string()).with_status_code(status)
        .with_header(header("Content-Type", "application/json")))?;
    Ok(())
}

fn byte_range(range: Option<&str>, size: u64) -> Option<(u64, u64, bool)> {
    let last = size.checked_sub(1)?;
    let Some((a, b)) = range.and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.split_once('-')) else {
        return Some((0, last, false));
    };
    let (start, end) = match (a.parse::<u64>().ok(), b.parse::<u64>().ok()) {
        (Some(s), e) => (s, e.map_or(last, |e| e.min(last))),
        (None, Some(n)) => (size.saturating_sub(n), last),
        _ => return Some((0, last, false)),
    };
    (start <= end).then_some((start, end, true))
}

fn relay(req: Request, source: &providers::Remote, url: &str, db: &Db) -> Res<()> {
    let held=db.lock().unwrap_or_else(|e|e.into_inner());
    let Ok(answer) = source.stream(url, get(&req, "Range")) else {
        admin::stream_failed(&held,&format!("remote:{}",url),"Remote provider stream failed");
        return Ok(req.respond(Response::empty(502))?)
    };
    drop(held);
    let status = answer.status();
    if status != 200 && status != 206 {
        let held=db.lock().unwrap_or_else(|e|e.into_inner());
        admin::stream_failed(&held,&format!("remote:{}",url),"Remote provider returned error");
        return Ok(req.respond(Response::empty(502))?)
    }
    let ext = url.split('?').next().unwrap_or("").rsplit('.').next().unwrap_or("").to_lowercase();
    let said = answer.content_type().to_string();
    let kind = if source.is_subsonic() || source.kind == "Jellyfin" || source.kind == "Add-on" {
        if said.starts_with("audio/") || said.starts_with("video/") { said } else { "application/octet-stream".into() }
    } else { mime(&ext).to_string() };
    let mut headers = vec![header("Content-Type", &kind), header("Accept-Ranges", "bytes"), header("X-Content-Type-Options", "nosniff")];
    if let Some(range) = answer.header("Content-Range") { headers.push(header("Content-Range", range)) }
    let len = answer.header("Content-Length").and_then(|l| l.parse::<usize>().ok());
    admin::stream_started();
    let bytes = len.unwrap_or(0) as u64;
    req.respond(Response::stream(status, headers, answer.into_reader()).on_done(move || admin::stream_finished(bytes)))?;
    Ok(())
}

fn mime(ext: &str) -> &'static str {
    match ext {
        "mp3" => "audio/mpeg", "flac" => "audio/flac", "m4a" => "audio/mp4", "aac" => "audio/aac",
        "mp4" | "m4v" => "video/mp4", "mov" => "video/quicktime", "webm" => "video/webm",
        "ogg" | "opus" => "audio/ogg", "wav" => "audio/wav", "aif" | "aiff" => "audio/aiff",
        _ => "application/octet-stream",
    }
}

fn audio(req: Request, db: &Db, id: i64, user_id: Option<i64>, quality: Option<&str>) -> Res<()> {
    let _permit = if let Some(user_id) = user_id {
        let limit = db.lock().unwrap_or_else(|e| e.into_inner())
            .query_row("SELECT stream_limit FROM users WHERE id=?", [user_id], |r| r.get::<_, i64>(0))?;
        let Some(permit) = acquire_user_stream(user_id, limit) else {
            return Ok(req.respond(Response::empty(429))?)
        };
        Some(permit)
    } else { None };
    let path: Option<String> = {
        let held = db.lock().unwrap_or_else(|e| e.into_inner());
        match user_id {
            Some(uid) => lib::file_path_for_user(&held,id,uid)?,
            None => held.query_row("SELECT path FROM files WHERE id=? AND owner_id IS NULL", [id], |r| r.get(0)).optional()?,
        }
    };
    if path.is_none() { return Ok(req.respond(Response::empty(404))?) }
    if let Some((id, url)) = path.as_ref().and_then(|p| p.strip_prefix("remote:")).and_then(|p| p.split_once(':')) {
        let source = providers::remote(&db.lock().unwrap_or_else(|e| e.into_inner()), id.parse()?)?;
        return relay(req, &source, url, db);
    }
    if let Some(url) = path.as_ref().filter(|p| p.starts_with("http")) {
        return Ok(req.respond(Response::empty(302).with_header(header("Location", url)))?);
    }
    let Some(mut file) = path.as_ref().and_then(|p| File::open(p).ok()) else {
        let held=db.lock().unwrap_or_else(|e|e.into_inner());
        admin::stream_failed(&held,&format!("file:{id}"),"Local audio file is missing or inaccessible");
        return Ok(req.respond(Response::empty(404))?);
    };
    let mut converted: Option<&'static transcode::Profile> = None;
    if let Some(q) = quality.filter(|q| *q != "original") {
        let (enabled, limit, paused, who) = {
            let held = db.lock().unwrap_or_else(|e| e.into_inner());
            let who = user_id.and_then(|u| held.query_row("SELECT name FROM users WHERE id=?", [u], |r| r.get::<_, String>(0)).ok()).unwrap_or_else(|| "speaker".into());
            (users::setting(&held, "transcode_profiles")?, users::setting(&held, "transcode_cache_gb")?, users::setting(&held, "transcode_paused")? == "on", who)
        };
        if enabled.split(',').any(|p| p == q) {
            let source = path.clone().unwrap_or_default();
            let title = PathBuf::from(&source).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if let Ok((out, profile)) = transcode::ensure(&source, q, &who, &title, limit.parse().unwrap_or(10.0), paused) {
                if let Ok(f) = File::open(&out) { file = f; converted = Some(profile) }
            }
        }
    }
    let size = file.metadata()?.len();
    let Some((start, end, partial)) = byte_range(get(&req, "Range"), size) else {
        return Ok(req.respond(Response::empty(416))?);
    };
    let ext = PathBuf::from(path.unwrap_or_default()).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mut headers = vec![header("Content-Type", converted.map_or(mime(&ext), |p| p.mime)), header("Accept-Ranges", "bytes")];
    if partial {
        headers.push(header("Content-Range", &format!("bytes {start}-{end}/{size}")));
    }
    let len = end - start + 1;
    let status = if partial { 206 } else { 200 };
    admin::stream_started();
    headers.push(header("Content-Length", &len.to_string()));
    req.respond(Response::file(status, headers, file, start, len).on_done(move || { drop(_permit); admin::stream_finished(len as u64) }))?;
    Ok(())
}

const CORS_HEADERS: [(&str, &str); 5] = [
    ("Access-Control-Allow-Origin", "*"),
    ("Access-Control-Allow-Headers", "Authorization, Content-Type, X-Crate, X-Crate-Filename, Range"),
    ("Access-Control-Allow-Methods", "GET, POST, OPTIONS"),
    ("Access-Control-Expose-Headers", "Content-Range, Accept-Ranges, Content-Length, Content-Type"),
    ("Access-Control-Max-Age", "600"),
];

fn static_mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8", "js" | "mjs" => "application/javascript; charset=utf-8", "css" => "text/css; charset=utf-8",
        "json" | "map" | "webmanifest" => "application/json", "svg" => "image/svg+xml", "png" => "image/png", "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif", "webp" => "image/webp", "avif" => "image/avif", "ico" => "image/x-icon", "woff2" => "font/woff2", "woff" => "font/woff",
        "ttf" => "font/ttf", "otf" => "font/otf", "wasm" => "application/wasm", "txt" | "md" => "text/plain; charset=utf-8",
        "mp3" => "audio/mpeg", "ogg" => "audio/ogg", "wav" => "audio/wav", "mp4" => "video/mp4", "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

fn custom_file(ui_dir: &std::path::Path, path: &str) -> Option<(File, u64, &'static str)> {
    if !ui_dir.join("index.html").is_file() { return None }
    let decoded = decode(path.split('?').next().unwrap_or(""));
    let rel = decoded.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if rel.contains('\\') || rel.contains('\0') || rel.split('/').any(|p| p == ".." || p.is_empty() && !rel.ends_with('/')) { return None }
    let rel = if rel.ends_with('/') { format!("{rel}index.html") } else { rel.to_string() };
    let root = ui_dir.canonicalize().ok()?;
    let full = root.join(&rel).canonicalize().ok()?;
    if !full.starts_with(&root) || !full.is_file() { return None }
    let file = File::open(&full).ok()?;
    let len = file.metadata().ok()?.len();
    Some((file, len, static_mime(&rel)))
}

fn scope_of(s: &str) -> String { if s.is_empty() { "full".into() } else { s.to_string() } }

fn api_info(cfg: &Config, enabled: bool) -> Value {
    json!({ "name": "Tessera", "api_version": 1, "server_version": env!("CARGO_PKG_VERSION"), "api_enabled": enabled,
        "auth": ["bearer"], "custom_ui": cfg.ui_dir.join("index.html").is_file(),
        "docs": "/api/v1/docs", "openapi": "/api/v1/openapi.json" })
}

fn needs_password(action: &str) -> bool {
    action.contains("password") || action.starts_with("two_factor") || action.starts_with("token_")
}

fn error(req: Request, status: u16, message: &str) -> Res<()> {
    send_json(req, status, json!({ "error": message }))
}

struct Config { port: u16, lan: bool, setup_code: Option<String>, db_path: PathBuf, ui_dir: PathBuf }

fn cookie_token(req: &Request) -> String {
    get(req, "Cookie").unwrap_or("").split(';').filter_map(|c| c.trim().strip_prefix("crate="))
        .next().unwrap_or("").to_string()
}

fn signed_in(req: Request, token: &str) -> Res<()> {
    req.respond(Response::from_string("{}").with_header(header("Content-Type", "application/json"))
        .with_header(header("Set-Cookie", &format!("crate={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=7776000"))))?;
    Ok(())
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hex { Some(v) => { out.push(v); i += 3 } None => { out.push(b[i]); i += 1 } }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn public_host(host: &str) -> bool {
    use std::net::{IpAddr, ToSocketAddrs};
    if env::var("CRATE_FETCH_PRIVATE").is_ok_and(|v| v == "1") { return true }
    let addrs = match (host, 443u16).to_socket_addrs() { Ok(a) => a.collect::<Vec<_>>(), Err(_) => return false };
    !addrs.is_empty() && addrs.iter().all(|a| match a.ip() {
        IpAddr::V4(v) => !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_broadcast() || v.is_documentation()
            || v.octets()[0] == 0 || (v.octets()[0] == 100 && (64..128).contains(&v.octets()[1]))),
        IpAddr::V6(v) => !(v.is_loopback() || v.is_unspecified() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80
            || v.to_ipv4_mapped().is_some()),
    })
}
fn remote_fetch(url: &str, limit: u64, https_only: bool, images: bool) -> Option<(String, Vec<u8>)> {
    let agent = ureq::AgentBuilder::new().redirects(0).timeout(std::time::Duration::from_secs(10)).build();
    let mut current = url.to_string();
    for _ in 0..4 {
        let (scheme, rest) = if let Some(r) = current.strip_prefix("https://") { ("https", r) }
            else if !https_only { ("http", current.strip_prefix("http://")?) } else { return None };
        let host = rest.split(['/', '?', '#']).next()?.split('@').next_back()?;
        let (name, port) = match host.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => (h, Some(p)),
            _ => (host, None),
        };
        if name.is_empty() || name.contains(':') || name.starts_with('[') || !public_host(name) { return None }
        let response = match agent.get(&current).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) if (300..400).contains(&code) => r,
            Err(_) => return None,
        };
        if (300..400).contains(&response.status()) {
            let next = response.header("Location")?.to_string();
            current = if next.starts_with("https://") || (!https_only && next.starts_with("http://")) { next }
                      else if next.starts_with('/') { format!("{scheme}://{name}{}{next}", port.map(|p| format!(":{p}")).unwrap_or_default()) } else { return None };
            continue;
        }
        let kind = response.content_type().to_string();
        let ok = if images { ["image/jpeg", "image/png", "image/webp", "image/gif"].contains(&kind.as_str()) }
                 else { !["image/", "audio/", "video/"].iter().any(|p| kind.starts_with(p)) };
        if !ok { return None }
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(response.into_reader(), limit), &mut bytes).ok()?;
        if bytes.is_empty() { return None }
        return Some((kind, bytes));
    }
    None
}
pub fn remote_text(url: &str, limit: u64) -> Option<String> {
    remote_fetch(url, limit, false, false).map(|(_, b)| String::from_utf8_lossy(&b).into_owned())
}
fn remote_art(url: &str) -> Option<(String, Vec<u8>)> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Vec<(String, (String, Vec<u8>))>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Some(hit) = cache.lock().ok()?.iter().find(|(u, _)| u == url) { return Some(hit.1.clone()) }
    let found = remote_fetch(url, 4_000_000, true, true)?;
    let mut c = cache.lock().ok()?;
    if c.len() >= 60 { c.remove(0); }
    c.push((url.to_string(), found.clone()));
    Some(found)
}

fn picture(req: Request, found: Option<(String, Vec<u8>)>) -> Res<()> {
    match found {
        Some((kind, bytes)) => Ok(req.respond(Response::from_data(bytes)
            .with_header(header("Content-Type", &kind))
            .with_header(header("X-Content-Type-Options", "nosniff"))
            .with_header(header("Cache-Control", "private, max-age=3600")))?),
        None => Ok(req.respond(Response::empty(404))?),
    }
}

fn private_upload(db_path: &PathBuf) -> Res<(PathBuf, File)> {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let mut name = db_path.as_os_str().to_os_string();
    name.push(format!(".upload-{}-{nonce}", std::process::id()));
    let path = PathBuf::from(name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok((path.clone(), options.open(path)?))
}

const MAX_USER_UPLOAD: u64 = 100 * 1024 * 1024;

fn upload_name(raw: &str) -> Option<String> {
    let decoded = decode(raw);
    let base = decoded.rsplit(['/', '\\']).next()?.trim();
    let cleaned: String = base.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).take(96).collect();
    let ext = PathBuf::from(&cleaned).extension()?.to_str()?.to_ascii_lowercase();
    if !["mp3","flac","m4a","aac","ogg","opus","wav","aif","aiff","wma","mp4","m4v","mov","webm"].contains(&ext.as_str()) {
        return None;
    }
    Some(cleaned)
}

fn user_upload(mut req: Request, db: &Db, cfg: &Config, user_id: i64, raw_name: &str, content_length: u64) -> Res<()> {
    let Some(name) = upload_name(raw_name) else { return error(req,400,"Choose a supported audio or video file") };
    if content_length == 0 || content_length > MAX_USER_UPLOAD {
        return error(req,413,"Uploads must be between 1 byte and 100 MB");
    }
    let root = PathBuf::from(format!("{}.uploads/{user_id}", cfg.db_path.display()));
    std::fs::create_dir_all(&root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(root.parent().ok_or("Invalid upload directory")?, std::fs::Permissions::from_mode(0o700))?;
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))?;
    }
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut nonce).map_err(|e| e.to_string())?;
    let nonce = nonce.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let path = root.join(format!("{nonce}-{name}"));
    let result: Res<()> = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut output = options.open(&path)?;
        let copied = std::io::copy(&mut req.as_reader().take(MAX_USER_UPLOAD + 1), &mut output)?;
        if copied != content_length { return Err("Upload size did not match Content-Length".into()) }
        output.sync_all()?;
        drop(output);
        let tags = lib::read_uploaded_tags(&path)?;
        let mut held = db.lock().unwrap_or_else(|e| e.into_inner());
        let tx = held.transaction()?;
        let (quota, used): (i64,i64) = tx.query_row("SELECT storage_quota,IFNULL((SELECT SUM(bytes) FROM files WHERE owner_id=users.id),0) \
            FROM users WHERE id=?", [user_id], |r|Ok((r.get(0)?,r.get(1)?)))?;
        if quota > 0 && used.saturating_add(copied as i64) > quota {
            return Err("Storage quota exceeded".into());
        }
        let path_text = path.to_string_lossy();
        lib::insert(&tx,&path_text,&format!("user:{user_id}"),std::fs::metadata(&path)?.modified()?.duration_since(std::time::UNIX_EPOCH)?.as_secs_f64(),&tags)?;
        tx.execute("UPDATE files SET owner_id=?,bytes=? WHERE path=?",params![user_id,copied,path_text.as_ref()])?;
        tx.commit()?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&path);
        let message = e.to_string();
        return error(req,if message.contains("Storage quota exceeded"){413}else{400},&message);
    }
    send_json(req,200,json!({"ok":true}))
}

fn handle(mut req: Request, db: &Db, cfg: &Config) -> Res<()> {
    if !cfg.lan && !req.url().starts_with("/federation/v1/") {
        let host = get(&req, "Host").unwrap_or("");
        if host != format!("127.0.0.1:{}", cfg.port) && host != format!("localhost:{}", cfg.port) {
            return Ok(req.respond(Response::empty(403))?);
        }
    }
    let lock = || db.lock().unwrap_or_else(|e| e.into_inner());
    let peer = req.remote_addr().map(|a| a.ip());
    let forwarded = get(&req, "X-Forwarded-For").map(String::from);
    if !ops::allowed(ops::client_ip(peer, forwarded.as_deref())) {
        return Ok(req.respond(Response::from_string("This server only accepts connections from approved addresses.").with_status_code(403))?);
    }
    let mut url = req.url().to_string();
    let local = req.remote_addr().is_some_and(|a| a.ip().is_loopback())
        && get(&req, "Host").is_some_and(|h| h == format!("127.0.0.1:{}", cfg.port) || h == format!("localhost:{}", cfg.port));

    let origin = get(&req, "Origin").map(String::from);
    let api_on = users::api_enabled(&lock());
    if origin.is_some() && api_on { for (k, v) in CORS_HEADERS { req.add_header(header(k, v)) } }
    if *req.method() == Method::Options {
        return Ok(req.respond(Response::empty(if api_on { 204 } else { 403 }))?);
    }
    let bare = url.split('?').next().unwrap_or("").to_string();
    match (req.method(), bare.as_str()) {
        (Method::Get, "/api/v1/info") => return send_json(req, 200, api_info(cfg, api_on)),
        (Method::Get, "/api/v1/openapi.json") => return Ok(req.respond(Response::from_string(include_str!("../web/openapi.json"))
            .with_header(header("Content-Type", "application/json")).with_header(header("Cache-Control", "no-cache")))?),
        (Method::Get, "/api/v1/docs") => return Ok(req.respond(Response::from_string(include_str!("../web/api-docs.html"))
            .with_header(header("Content-Type", "text/html; charset=utf-8")))?),
        _ => {}
    }
    if let Some(call) = bare.strip_prefix("/federation/v1/") {
        if call == "info" && *req.method() == Method::Get {
            return if federation::enabled(&lock()) { send_json(req, 200, federation::info(&lock())?) } else { error(req, 404, "Federation is off here") };
        }
        if let (Some(id), Method::Get) = (call.strip_prefix("audio/").and_then(|n| n.parse::<i64>().ok()), req.method()) {
            let (node, date, signature) = (get(&req, "X-Tessera-Node").unwrap_or("").to_string(), get(&req, "X-Tessera-Date").unwrap_or("").to_string(), get(&req, "X-Tessera-Signature").unwrap_or("").to_string());
            let checked = { let c = lock(); discovery::authorize_get(&c, &federation::Signed { method: "GET", path: &bare, node: &node, date: &date, signature: &signature, body: b"" })
                .and_then(|_| if discovery::audio_ok(&c, id) { Ok(()) } else { Err((403, json!({ "error": "Streaming is not allowed here" }))) }) };
            return match checked { Ok(()) => audio(req, db, id, None, None), Err((code, out)) => send_json(req, code, out) };
        }
        if *req.method() == Method::Post && ["request", "accepted", "ping", "removed", "charts", "catalog", "social"].contains(&call) {
            let mut body = Vec::new();
            req.as_reader().take(65_536).read_to_end(&mut body)?;
            let (node, date, signature) = (get(&req, "X-Tessera-Node").unwrap_or("").to_string(), get(&req, "X-Tessera-Date").unwrap_or("").to_string(), get(&req, "X-Tessera-Signature").unwrap_or("").to_string());
            let (code, out) = federation::incoming(&lock(), &federation::Signed { method: "POST", path: &bare, node: &node, date: &date, signature: &signature, body: &body });
            return send_json(req, code, out);
        }
        return error(req, 404, "Unknown call");
    }
    if let Some(rest) = url.strip_prefix("/api/v1/") { url = format!("/api/{rest}") }
    if *req.method() == Method::Get && bare == "/classic" {
        return Ok(req.respond(Response::from_string(PAGE).with_header(header("Content-Type", "text/html; charset=utf-8")))?);
    }
    const OWN: [&str; 8] = ["/api/", "/audio/", "/fedaudio/", "/art/", "/artistart/", "/cast/", "/ambient/", "/classic"];
    if matches!(*req.method(), Method::Get | Method::Head) && !OWN.iter().any(|p| bare.starts_with(p)) {
        if let Some((file, len, kind)) = custom_file(&cfg.ui_dir, &bare) {
            return Ok(req.respond(Response::file(200, vec![header("Content-Type", kind), header("Cache-Control", "no-cache"),
                header("X-Content-Type-Options", "nosniff")], file, 0, len))?);
        }
    }

    let mut bearer = get(&req, "Authorization").and_then(|h| h.get(..7).filter(|p| p.eq_ignore_ascii_case("bearer ")).map(|_| h[7..].trim().to_string()));
    if bearer.is_none() && *req.method() == Method::Get {
        let found = url.split_once('?').map(|(path, query)| {
            let token = query.split('&').find_map(|kv| kv.strip_prefix("access_token=")).map(decode);
            let rest: Vec<&str> = query.split('&').filter(|kv| !kv.starts_with("access_token=")).collect();
            (token, if rest.is_empty() { path.to_string() } else { format!("{path}?{}", rest.join("&")) })
        });
        if let Some((Some(token), kept)) = found { bearer = Some(token); url = kept }
    }
    let via_token = bearer.is_some();
    let cross_site = origin.as_deref().is_some_and(|o| o.split_once("://").map(|x| x.1) != get(&req, "Host"));
    let ip = ops::client_ip(peer, forwarded.as_deref()).map(|a| a.to_string()).unwrap_or_default();
    let mut scope = String::from("full");
    let user = match bearer.as_deref() {
        Some(secret) => {
            if !api_on { return error(req, 403, "An admin has turned off outside apps") }
            match users::token_user(&lock(), secret, &ip)? {
                Some((u, s)) => { scope = s; Some(u) }
                None => return error(req, 401, "That token is not valid. Make a new one in Settings, Connected apps"),
            }
        }
        None if cross_site => None,
        None => users::current(&lock(), &cookie_token(&req))?,
    };
    if via_token && scope == "read" && *req.method() != Method::Get {
        return error(req, 403, "This token can only read. Make a full-access token to change things");
    }
    let csrf_ok = via_token || get(&req, "X-Crate") == Some("1") || (*req.method() == Method::Post && url == "/api/app_login");

    if url == "/api/backup" || url == "/api/restore" || url == "/api/backup_check" {
        if user.as_ref().is_some_and(|u|u.two_factor_setup_required) {
            return error(req,403,"Set up two-factor authentication before using Tessera")
        }
        if !user.as_ref().is_some_and(|u| u.admin) { return Ok(req.respond(Response::empty(403))?) }
        if url == "/api/backup" && *req.method() == Method::Get {
            let bytes = backup::make(&cfg.db_path)?;
            return Ok(req.respond(Response::from_data(bytes)
                .with_header(header("Content-Type", "application/octet-stream"))
                .with_header(header("Content-Disposition", "attachment; filename=\"crate-backup.db\""))
                .with_header(header("Cache-Control", "no-store")))?);
        }
        if url == "/api/restore" && *req.method() == Method::Post && csrf_ok {
            let (temp, mut upload) = private_upload(&cfg.db_path)?;
            let result = (|| -> Res<()> {
                if lib::status().running { return Err("Wait for the music scan to finish first".into()) }
                std::io::copy(&mut req.as_reader().take(1 << 31), &mut upload)?;
                drop(upload);
                let _held = lock();
                backup::restore(&cfg.db_path, &temp)
            })();
            let _ = std::fs::remove_file(&temp);
            return match result {
                Ok(()) => send_json(req, 200, json!({})),
                Err(e) => send_json(req, 400, json!({ "error": e.to_string() })),
            };
        }
        if url == "/api/backup_check" && *req.method() == Method::Post && csrf_ok {
            let (temp, mut upload) = private_upload(&cfg.db_path)?;
            let result = (|| -> Res<Value> {
                std::io::copy(&mut req.as_reader().take(1 << 31), &mut upload)?;
                drop(upload);
                backup::check(&temp)
            })();
            let _ = std::fs::remove_file(&temp);
            return match result {
                Ok(v) => send_json(req, 200, v),
                Err(e) => send_json(req, 400, json!({ "error": e.to_string() })),
            };
        }
        return Ok(req.respond(Response::empty(405))?);
    }

    let mut args = Value::Null;
    if *req.method() == Method::Post && url != "/api/user_upload" {
        if !csrf_ok {
            return Ok(req.respond(Response::empty(403))?);
        }
        let mut body = String::new();
        let cap = if url == "/api/import_history" { 1_500_000 } else { 65_536 };
        req.as_reader().take(cap).read_to_string(&mut body)?;
        args = serde_json::from_str(&body).unwrap_or(Value::Null);
    }
    let field = |k: &str| args[k].as_str().unwrap_or("").to_string();

    if let Some(token) = url.strip_prefix("/cast/").and_then(|u| u.split('/').next()) {
        return match speakers::linked(token) {
            Some(src) => match src.strip_prefix("/audio/").and_then(|n| n.parse().ok()) {
                Some(id) => audio(req, db, id, None, None),
                None => match src.strip_prefix("/ambient/").and_then(|n| n.strip_suffix(".wav")).and_then(|n| providers::ambient(n, 600)) {
                    Some(bytes) => Ok(req.respond(Response::from_data(bytes).with_header(header("Content-Type", "audio/wav")))?),
                    None => Ok(req.respond(Response::empty(404))?),
                },
            },
            None => Ok(req.respond(Response::empty(404))?),
        };
    }

    if *req.method() == Method::Get {
        let data_dir = cfg.db_path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        if url == "/api/langs" { return send_json(req, 200, lang::list(&data_dir)) }
        if url == "/api/lang_template" { return Ok(req.respond(Response::from_string(lang::TEMPLATE).with_header(header("Content-Type", "application/json")))?) }
        if let Some(code) = url.strip_prefix("/api/lang/") { return send_json(req, 200, json!({ "strings": lang::strings(code, &data_dir) })) }
        if let Some(code) = url.strip_prefix("/api/invite/") {
            let note = ops::invite_check(&lock(), &decode(code));
            return send_json(req, 200, json!({ "valid": note.is_some(), "note": note.unwrap_or_default() }));
        }
    }
    match (req.method(), url.as_str()) {
        (Method::Post, "/api/join") => {
            let made = {
                let db = lock();
                ops::join(&db, &field("code"), &field("username"), &field("password"), &args).and_then(|id| users::session(&db, id)).map_err(|e| e.to_string())
            };
            return match made {
                Ok(t) => signed_in(req, &t),
                Err(e) => { thread::sleep(std::time::Duration::from_millis(800)); error(req, 400, &e) }
            };
        }
        (Method::Get, "/") => {
            return Ok(req.respond(Response::from_string(PAGE).with_header(header("Content-Type", "text/html; charset=utf-8")))?);
        }
        (Method::Get, "/sw.js") => {
            const SW: &str = include_str!("../web/sw.js");
            return Ok(req.respond(Response::from_string(SW)
                .with_header(header("Content-Type", "application/javascript; charset=utf-8"))
                .with_header(header("Cache-Control", "no-cache")))?);
        }
        (Method::Get, "/manifest.json") => return send_json(req, 200, json!({
            "name": "Tessera", "short_name": "Tessera", "start_url": "/", "display": "standalone" })),
        (Method::Get, "/api/me") => {
            let setup = users::count(&lock())? == 0;
            let server = users::setting(&lock(), "name")?;
            let mut names: Vec<Value> = lib::rows(&lock(), "SELECT name AS username, IIF(display='', name, display) AS name FROM users ORDER BY id")?
                .into_iter().map(Value::Object).collect();
            if users::setting(&lock(), "show_names")? == "off" { names.clear() }
            return send_json(req, 200, json!({ "signed_in": user.is_some(), "setup": setup,
                "needs_code": setup && !local, "names": names, "server": server }));
        }
        (Method::Post, "/api/setup") => {
            let token = {
                let db = lock();
                if users::count(&db)? != 0 { return error(req, 400, "Tessera is already set up") }
                if !local && cfg.setup_code.as_deref() != Some(field("code").as_str()) {
                    return error(req, 400, "Enter the setup code (the CRATE_PASSWORD value)");
                }
                let made = users::create(&db, &field("username"), &field("password"), true, &args)
                    .and_then(|id| { users::adopt(&db, id)?; users::session(&db, id) });
                made.map_err(|e| e.to_string())
            };
            return match token { Ok(t) => signed_in(req, &t), Err(e) => error(req, 400, &e) };
        }
        (Method::Post, "/api/app_login") => {
            if !api_on { return error(req, 403, "An admin has turned off outside apps") }
            let made = users::app_login(&lock(), &field("username"), &field("password"), &field("code"), &field("name"),
                &scope_of(&field("scope")), args["days"].as_i64().unwrap_or(0)).map_err(|e| e.to_string());
            return match made {
                Ok(v) => send_json(req, 200, v),
                Err(e) => { ops::emit("login_failed", json!({ "username": field("username").chars().take(60).collect::<String>() })); thread::sleep(std::time::Duration::from_millis(800)); error(req, 400, &e) }
            };
        }
        (Method::Post, "/api/login") => {
            let token = users::sign_in(&lock(), &field("username"), &field("password"), &field("code")).map_err(|e| e.to_string());
            return match token {
                Ok(t) => signed_in(req, &t),
                Err(e) => { ops::emit("login_failed", json!({ "username": field("username").chars().take(60).collect::<String>() })); thread::sleep(std::time::Duration::from_millis(800)); error(req, 400, &e) } // slows guessing
            };
        }
        _ => {}
    }
    let Some(user) = user else { return error(req, 401, "Please sign in") };
    if user.two_factor_setup_required {
        let allowed = match req.method() {
            Method::Get => url == "/api/state",
            Method::Post => ["/api/logout", "/api/two_factor_begin", "/api/two_factor_confirm"].contains(&url.as_str()),
            _ => false,
        };
        if !allowed { return error(req, 403, "Set up two-factor authentication before using Tessera") }
    }
    if *req.method() == Method::Post && url == "/api/user_upload" {
        if !csrf_ok { return Ok(req.respond(Response::empty(403))?) }
        let filename = get(&req,"X-Crate-Filename").map(str::to_string).unwrap_or_default();
        let Some(length) = get(&req,"Content-Length").and_then(|v|v.parse::<u64>().ok()) else {
            return error(req,411,"Content-Length is required for uploads");
        };
        return user_upload(req,db,cfg,user.id,&filename,length);
    }

    match req.method() {
        Method::Get => {
            let number = |prefix: &str| url.strip_prefix(prefix).and_then(|s| s.parse::<i64>().ok());
            if url == "/api/state" {
                let mut body = users::state(&lock(), &user)?;
                body["system_accent"] = json!(if local { system_accent() } else { None });
                send_json(req, 200, body)
            } else if url == "/api/playback" {
                send_json(req, 200, users::playback(&lock(), &user)?)
            } else if url == "/api/progress" {
                let s = lib::status().clone();
                send_json(req, 200, json!({ "running": s.running, "text": s.text, "errors": if users::can(&lock(),&user,"library")? { s.errors } else { vec![] } }))
            } else if url == "/api/podcasts" {
                let s = podcasts::status().clone();
                let mut body = podcasts::list(&lock(), user.id)?;
                body["running"] = json!(s.running > 0);
                body["errors"] = json!(s.errors);
                send_json(req, 200, body)
            } else if url == "/api/matches" && users::can(&lock(),&user,"library")? {
                send_json(req, 200, extras::matching())
            } else if url == "/api/archive_import" && users::can(&lock(),&user,"library")? {
                send_json(req, 200, extras::archive_import_status())
            } else if url == "/api/tasks" && users::can(&lock(),&user,"automation")? {
                match tasks::history(&lock()) {
                    Ok(v) => send_json(req, 200, v),
                    Err(e) => error(req, 500, &e.to_string()),
                }
            } else if url == "/api/admin_health" && users::can(&lock(),&user,"automation")? {
                let db = lock();
                let check: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
                let database_bytes = ["", "-wal"].iter().map(|suffix| {
                    let mut path = cfg.db_path.as_os_str().to_os_string();
                    path.push(suffix);
                    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
                }).sum::<u64>();
                let counts = json!({
                    "songs": db.query_row("SELECT COUNT(*) FROM recordings", [], |r| r.get::<_, i64>(0))?,
                    "files": db.query_row("SELECT COUNT(*) FROM files", [], |r| r.get::<_, i64>(0))?,
                    "users": db.query_row("SELECT COUNT(*) FROM users", [], |r| r.get::<_, i64>(0))?,
                    "feeds": db.query_row("SELECT COUNT(*) FROM feeds", [], |r| r.get::<_, i64>(0))?,
                    "database_bytes": database_bytes
                });
                let providers = lib::rows(&db, "SELECT kind,name FROM providers ORDER BY kind,name")?;
                let scan = lib::status().clone();
                let feeds = podcasts::status().clone();
                send_json(req, 200, json!({
                    "database": check,
                    "counts": counts,
                    "providers": providers,
                    "scan_running": scan.running,
                    "podcast_refresh_running": feeds.running > 0,
                    "lan": cfg.lan,
                    "port": cfg.port
                }))
            } else if url == "/api/library_report" {
                if !users::can(&lock(),&user,"library")? { return error(req, 403, "You do not have permission to view library intelligence") }
                match admin::library_report(&lock(), &cfg.db_path) {
                    Ok(v) => send_json(req, 200, v),
                    Err(e) => error(req, 500, &e.to_string()),
                }
            } else if let Some(term) = url.strip_prefix("/api/library_metadata/").map(decode) {
                if !users::can(&lock(),&user,"library")? { return error(req, 403, "You do not have permission to edit library metadata") }
                send_json(req, 200, admin::metadata_search(&lock(), &term)?)
            } else if url == "/api/admin_overview" && users::can(&lock(),&user,"analytics")? {
                send_json(req, 200, admin::overview(&lock())?)
            } else if url == "/api/admin_users" && users::can(&lock(),&user,"users")? {
                send_json(req, 200, admin::users(&lock())?)
            } else if url == "/api/admin_roles" && users::can(&lock(),&user,"users")? {
                send_json(req, 200, users::role_list(&lock())?)
            } else if url == "/api/admin_analytics" && users::can(&lock(),&user,"analytics")? {
                send_json(req, 200, admin::analytics(&lock())?)
            } else if url == "/api/admin_audit" && users::can(&lock(),&user,"security")? {
                send_json(req, 200, admin::audit_history(&lock())?)
            } else if url == "/api/admin_announcement" {
                send_json(req, 200, admin::announcement(&lock())?)
            } else if url == "/api/tokens" {
                send_json(req, 200, users::token_list(&lock(), user.id)?)
            } else if url == "/api/party_time" {
                send_json(req, 200, json!({"now": party::now_ms()}))
            } else if url == "/api/party" {
                send_json(req, 200, json!({"room": party::mine(user.id)}))
            } else if let Some(code) = url.strip_prefix("/api/party_events/") {
                match party::open_stream(&code.to_uppercase(), user.id) {
                    Ok(stream) => {
                        req.respond(Response::stream(200, vec![header("Content-Type", "text/event-stream"), header("Cache-Control", "no-cache"),
                            header("X-Accel-Buffering", "no")], stream))?;
                        Ok(())
                    }
                    Err(e) => error(req, 404, &e.to_string()),
                }
            } else if let Some(id) = number("/api/loudness/") {
                let first = {
                    let held = lock();
                    let path = lib::file_path_for_user(&held, id, user.id)?;
                    loudness::lookup(&held, id, path)?
                };
                let reply = if first["source"] == "pending" {
                    let path = first["path"].as_str().unwrap_or("").to_string();
                    let measured = loudness::measure_only(&path);
                    let held = lock();
                    loudness::store(&held, id, measured)?
                } else { first };
                send_json(req, 200, reply)
            } else if url == "/api/admin_transcoding" && users::can(&lock(),&user,"streaming")? {
                let held = lock();
                let on: Vec<String> = users::setting(&held, "transcode_profiles")?.split(',').map(str::to_string).collect();
                let limit: f64 = users::setting(&held, "transcode_cache_gb")?.parse().unwrap_or(10.0);
                let paused = users::setting(&held, "transcode_paused")? == "on";
                drop(held);
                send_json(req, 200, transcode::status(&on, limit, paused))
            } else if url == "/api/admin_streaming" && users::can(&lock(),&user,"streaming")? {
                send_json(req, 200, admin::streaming(&lock())?)
            } else if url == "/api/admin_security" && users::can(&lock(),&user,"security")? {
                send_json(req, 200, admin::security(&lock())?)
            } else if url == "/api/admin_curation" && users::can(&lock(),&user,"editorial")? {
                send_json(req, 200, admin::curation(&lock())?)
            } else if url == "/api/admin_recommendations" && users::can(&lock(),&user,"editorial")? {
                send_json(req, 200, admin::recommendations(&lock())?)
            } else if url == "/api/admin_playlists" && users::can(&lock(),&user,"editorial")? {
                send_json(req, 200, admin::playlist_intelligence(&lock())?)
            } else if url == "/api/recommend" {
                let (songs, day) = recommend::load(&lock(), user.id)?;
                let mut base = recommend::everything(&songs, day);
                base["insights"] = recommend::insights(&lock(), user.id)?;
                send_json(req, 200, base)
            } else if url == "/api/admin_genres" && users::can(&lock(),&user,"library")? {
                send_json(req, 200, genres::report(&lock())?)
            } else if url == "/api/dna" {
                send_json(req, 200, stories::dna(&lock(), user.id)?)
            } else if url == "/api/decades" {
                send_json(req, 200, stories::decades(&lock(), user.id)?)
            } else if let Some(d) = url.strip_prefix("/api/decade/") {
                send_json(req, 200, stories::decade_songs(&lock(), user.id, d.parse().unwrap_or(0))?)
            } else if url == "/api/calendar" {
                send_json(req, 200, stories::calendar_cached(&lock(), user.id))
            } else if url == "/api/admin_meta_queue" && users::can(&lock(),&user,"library")? {
                send_json(req, 200, stories::queue(&lock())?)
            } else if url == "/api/insights" {
                send_json(req, 200, recommend::insights(&lock(), user.id)?)
            } else if url == "/api/notifications" {
                let list = library::rows(&lock(), &format!("SELECT id,kind,text,created,seen,link FROM notifications WHERE user_id={} ORDER BY created DESC LIMIT 100", user.id))?;
                send_json(req, 200, json!({"notifications":list}))
            } else if let Some(id) = url.strip_prefix("/api/station/").map(decode) {
                let (songs, day) = recommend::load(&lock(), user.id)?;
                send_json(req, 200, json!({ "songs": recommend::station(&songs, &id, day) }))
            } else if let Some(country) = url.strip_prefix("/api/chart/") {
                match extras::chart(country) {
                    Ok(list) => send_json(req, 200, json!({ "songs": list })),
                    Err(e) => error(req, 400, &e.to_string()),
                }
            } else if let Some(id) = number("/api/lyrics/") {
                match meta::lyrics(&cfg.db_path, id, user.id).map_err(|e| e.to_string()) {
                    Ok(v) => send_json(req, 200, v),
                    Err(e) => error(req, 400, &e),
                }
            } else if let Some(id) = number("/api/episode_info/") {
                match podcasts::info(&cfg.db_path, id).map_err(|e| e.to_string()) {
                    Ok(v) => send_json(req, 200, v),
                    Err(e) => error(req, 400, &e),
                }
            } else if let Some(id) = number("/api/transcript/") {
                match meta::transcript(&cfg.db_path, id).map_err(|e| e.to_string()) {
                    Ok(v) => send_json(req, 200, v),
                    Err(e) => error(req, 400, &e),
                }
            } else if let Some(name) = url.strip_prefix("/ambient/").and_then(|n| n.strip_suffix(".wav")) {
                match providers::ambient(name, 20) {
                    Some(bytes) => Ok(req.respond(Response::from_data(bytes).with_header(header("Content-Type", "audio/wav")))?),
                    None => Ok(req.respond(Response::empty(404))?),
                }
            } else if let Some(artist) = url.strip_prefix("/artistart/").map(decode) {
                let found = providers::cached_art(&lock(), &cfg.db_path, &artist, None)?;
                picture(req, found)
            } else if let Some(u) = url.strip_prefix("/api/remote_art?u=").map(decode) {
                picture(req, remote_art(&u))
            } else if let Some(id) = number("/art/") {
                let db = lock();
                if !lib::recording_accessible(&db,id,user.id)? { return Ok(req.respond(Response::empty(404))?) }
                let files = meta::local_files_for_user(&db, id, user.id)?;
                let mut found = meta::art(&files).map(|(k, b)| (k.to_string(), b));
                if found.is_none() {
                    let song: Option<(String, String)> = db.query_row("SELECT artist,album FROM recordings WHERE id=?", [id],
                        |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
                    if let Some((artist, album)) = song { found = providers::cached_art(&db, &cfg.db_path, &artist, Some(&album))? }
                }
                picture(req, found)
            } else if let Some(name) = url.strip_prefix("/api/artist_facts/").map(decode) {
                match providers::artist_facts(&cfg.db_path, &name).map_err(|e| e.to_string()) {
                    Ok(v) => send_json(req, 200, v),
                    Err(e) => error(req, 400, &e),
                }
            } else if let Some(id) = url.strip_prefix("/api/apple_match/").and_then(|s| s.split('?').next()).and_then(|s| s.parse::<i64>().ok()) {
                let sf = url.split("sf=").nth(1).unwrap_or("").split('&').next().unwrap_or("").to_string();
                if !lib::recording_accessible(&lock(), id, user.id)? { return Ok(req.respond(Response::empty(404))?) }
                match applemusic::matched(&cfg.db_path, id, &sf).map_err(|e| e.to_string()) {
                    Ok(v) => send_json(req, 200, v),
                    Err(e) => error(req, 400, &e),
                }
            } else if let Some(name) = url.strip_prefix("/api/artist_more/").map(decode) {
                match providers::artist_more(&cfg.db_path, &name).map_err(|e| e.to_string()) {
                    Ok(v) => send_json(req, 200, v),
                    Err(e) => error(req, 400, &e),
                }
            } else if let Some(id) = number("/api/sound/") {
                let held = lock();
                if !lib::recording_accessible(&held, id, user.id)? { return Ok(req.respond(Response::empty(404))?) }
                let reply = sound::get(&held, id)?;
                drop(held);
                send_json(req, 200, reply)
            } else if let Some(id) = number("/api/song_about/") {
                let db = lock();
                if !lib::recording_accessible(&db, id, user.id)? { return Ok(req.respond(Response::empty(404))?) }
                let song: Option<(String, String)> = db.query_row("SELECT artist,title FROM recordings WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
                drop(db);
                match song.map(|(a, t)| providers::song_about(&cfg.db_path, &a, &t).map_err(|e| e.to_string())) {
                    Some(Ok(v)) => send_json(req, 200, v),
                    Some(Err(e)) => error(req, 400, &e),
                    None => Ok(req.respond(Response::empty(404))?),
                }
            } else if let Some(name) = url.strip_prefix("/api/artist/").map(decode) {
                match providers::artist_info(&cfg.db_path, &name).map_err(|e| e.to_string()) {
                    Ok(v) => send_json(req, 200, v),
                    Err(e) => error(req, 400, &e),
                }
            } else if url == "/api/sveriges" {
                let result = if users::enabled(&lock(), "Sveriges Radio")? { providers::sveriges_radio().map_err(|e| e.to_string()) }
                             else { Err("Sveriges Radio is not added".into()) };
                match result { Ok(v) => send_json(req, 200, v), Err(e) => error(req, 400, &e) }
            } else if let Some((node, id)) = url.strip_prefix("/fedaudio/").and_then(|r| { let (n, f) = r.split_once('/')?; Some((n.to_string(), f.split('?').next()?.parse::<i64>().ok()?)) }) {
                let range = get(&req, "Range").map(String::from);
                match discovery::relay(db, &node, id, range.as_deref()) {
                    Ok(answer) => {
                        let status = answer.status();
                        let mut headers = vec![header("Content-Type", answer.header("Content-Type").unwrap_or("audio/mpeg")), header("Accept-Ranges", "bytes"), header("X-Content-Type-Options", "nosniff")];
                        if let Some(r) = answer.header("Content-Range") { headers.push(header("Content-Range", r)) }
                        admin::stream_started();
                        let bytes = answer.header("Content-Length").and_then(|l| l.parse::<u64>().ok()).unwrap_or(0);
                        Ok(req.respond(Response::stream(status, headers, answer.into_reader()).on_done(move || admin::stream_finished(bytes)))?)
                    }
                    Err(e) => error(req, 502, &e.to_string()),
                }
            } else if let Some((id, q)) = url.strip_prefix("/audio/").and_then(|r| {
                let (n, q) = r.split_once('?').unwrap_or((r, ""));
                Some((n.parse::<i64>().ok()?, q.strip_prefix("q=").unwrap_or("").to_string()))
            }) {
                audio(req, db, id, Some(user.id), (!q.is_empty()).then_some(q.as_str()))
            } else {
                Ok(req.respond(Response::empty(404))?)
            }
        }
        Method::Post => {
            let name = url.trim_start_matches("/api/").to_string();
            if name == "mcp" {
                if !via_token { return error(req, 403, "Use an API token from Settings, Connected apps") }
                if !mcp::enabled(&lock()) { return error(req, 403, "An admin has not turned on the MCP server") }
                let held = lock();
                let answer = mcp::handle(&held, user.id, &args);
                drop(held);
                return match answer { Some(v) => send_json(req, 200, v), None => Ok(req.respond(Response::empty(202))?) };
            }
            if name == "logout" {
                match bearer.as_deref() {
                    Some(secret) => { users::token_revoke_secret(&lock(), secret)?; return send_json(req, 200, json!({})) }
                    None => { lock().execute("DELETE FROM sessions WHERE token=?", [cookie_token(&req)])?; return signed_in(req, "gone") }
                }
            }
            if via_token && needs_password(&name) {
                return error(req, 403, "Do this on the web page, signed in with your password");
            }
            if users::admin_only(&name) || ["task_run","task_cancel","task_clear"].contains(&name.as_str()) {
                let permission = users::permission_for_action(&name);
                let authorized = if let Some(permission) = permission {
                    users::can(&lock(),&user,permission)?
                } else { user.admin };
                if !authorized { return error(req,403,"You do not have permission to perform this admin action") }
            }
            let permission = match name.as_str() {
                "players" | "player_status" | "player_control" | "player_play" => "members_speakers",
                "add_feed" | "podcast_search" | "podcast_preview" | "top_podcasts" => "members_podcasts",
                "add_station" | "save_station" => "members_stations",
                "party_create" | "party_join" => "members_parties",
                _ => "",
            };
            if !user.admin && !permission.is_empty() && users::setting(&lock(), permission)? == "off" {
                return error(req, 403, "An admin has turned this off for members");
            }
            let need = |provider: &str| -> Res<()> {
                if users::enabled(&lock(), provider)? { Ok(()) } else { Err(format!("Ask an admin to add the {provider} provider in Settings").into()) }
            };
            let audit = |action: &str, target: &str, detail: &str| {
                let db = lock();
                let actor: String = db.query_row("SELECT name FROM users WHERE id=?", [user.id], |r| r.get(0)).unwrap_or_default();
                let _ = admin::audit(&db, user.id, &actor, action, target, detail);
            };
            let result: Res<Value> = (|| match name.as_str() {
                "token_create" => {
                    let made = users::token_create(&lock(), user.id, &field("name"), &scope_of(&field("scope")), args["days"].as_i64().unwrap_or(0))?;
                    audit("created an access token", "token", &field("name"));
                    Ok(made)
                }
                "token_revoke" => { users::token_revoke(&lock(), user.id, args["id"].as_i64().ok_or("Missing token")?)?; audit("removed an access token", "token", ""); Ok(json!({})) }
                "genre_merge" => {
                    let from: Vec<String> = args["from"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
                    let done = genres::merge(&lock(), &field("to"), &from)?;
                    audit("merged genres", "genre", &format!("{} into {} ({} songs)", from.join(", "), field("to"), done["changed"]));
                    Ok(done)
                }
                "genre_undo" => { let r = genres::undo(&lock(), args["id"].as_i64().ok_or("Missing merge")?)?; audit("undid a genre merge", "genre", ""); Ok(r) }
                "genre_ignore" => { genres::ignore(&lock(), &field("id"))?; Ok(json!({})) }
                "genre_unignore_all" => { genres::unignore_all(&lock())?; Ok(json!({})) }
                "recap" => stories::recap(&lock(), user.id, &args),
                "import_history" => stories::import_plays(&lock(), user.id, &args),
                "calendar_refresh" => {
                    let (artists, (today, until, since)) = { let db = lock(); (stories::calendar_artists(&db, user.id)?, stories::calendar_window(&db)?) };
                    let data = stories::calendar_fetch(&artists, &today, &until, &since);
                    stories::calendar_store(&lock(), user.id, data)
                }
                "meta_suggest" => stories::suggest(&lock(), user.id, &args),
                "meta_decide" => { let label = stories::decide(&lock(), user.id, &args)?; audit(if args["approve"].as_bool() == Some(true) { "approved a metadata fix" } else { "declined a metadata fix" }, "metadata", &label); Ok(json!({})) }
                "admin_library_health" => ops::health(&lock(), &cfg.db_path),
                "admin_diagnostics" => ops::diagnostics(&cfg.db_path, cfg.lan, cfg.setup_code.is_some()),
                "admin_invites" => ops::invites(&lock()),
                "admin_invite_create" => { let made = ops::invite_create(&lock(), user.id, &args)?; audit("created an invite", "account", &field("note")); Ok(made) }
                "admin_invite_revoke" => { ops::invite_revoke(&lock(), &field("code"))?; audit("revoked an invite", "account", ""); Ok(json!({})) }
                "admin_webhooks" => ops::hooks(&lock()),
                "admin_webhook_add" => { ops::hook_add(&lock(), &args)?; audit("added a webhook", "integration", &field("url").chars().take(80).collect::<String>()); Ok(json!({})) }
                "admin_webhook_delete" => { ops::hook_delete(&lock(), args["id"].as_i64().ok_or("Missing id")?)?; audit("removed a webhook", "integration", ""); Ok(json!({})) }
                "admin_webhook_toggle" => { ops::hook_toggle(&lock(), args["id"].as_i64().ok_or("Missing id")?, args["on"].as_bool().unwrap_or(false))?; Ok(json!({})) }
                "admin_webhook_test" => Ok(json!({ "status": ops::hook_test(&cfg.db_path, args["id"].as_i64().ok_or("Missing id")?)? })),
                "admin_lastfm_keys" => { ops::lastfm_keys(&lock(), &field("key"), &field("secret"))?; audit("changed Last.fm keys", "integration", ""); Ok(json!({})) }
                "admin_federation_group_save" => {
                    let members: Vec<String> = args["members"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
                    federation::group_save(&lock(), args["id"].as_i64(), &field("name"), args["include_me"].as_bool().unwrap_or(true), &members)?;
                    audit("saved a chart community", "federation", &field("name")); federation::overview(&lock())
                }
                "admin_federation_group_delete" => { federation::group_delete(&lock(), args["id"].as_i64().ok_or("Missing id")?)?; audit("deleted a chart community", "federation", ""); federation::overview(&lock()) }
                "admin_federation_charts_sync" => {
                    let n = netcharts::sync(db)?;
                    audit("refreshed network charts", "federation", "");
                    let mut o = federation::overview(&lock())?; o["synced"] = json!(n); Ok(o)
                }
                "network_chart" => {
                    let c = lock();
                    if !federation::enabled(&c) { return Err("Network charts are off on this server".into()) }
                    netcharts::network_chart(&c, user.id, args["week"].as_str() == Some("last"), args["scope"].as_str().unwrap_or("global"), args["genre"].as_str().unwrap_or(""), args["rising"].as_bool() == Some(true))
                }
                "social_me" => { let c = lock(); social::me(&c, user.id, &args) }
                "social_find" => social::find(db, user.id, &field("handle")),
                "social_follow" => social::follow(db, user.id, &field("node"), &field("name"), args["on"].as_bool().unwrap_or(true)),
                "social_following" => social::following(db, user.id),
                "social_playlist" => social::playlist(db, &field("node"), &field("name"), args["id"].as_i64().ok_or("Missing playlist")?),
                "social_playlist_copy" => social::copy(db, user.id, &field("node"), &field("name"), args["id"].as_i64().ok_or("Missing playlist")?),
                "fed_connected" => Ok(json!({ "nodes": discovery::connected(db) })),
                "discover_remote" => discovery::search(db, &field("kind"), &field("q")),
                "discover_remote_detail" => discovery::detail(db, &field("node"), args.clone()),
                "network_opt" => {
                    let c = lock();
                    if let Some(on) = args["on"].as_bool() { netcharts::set_opt(&c, user.id, on)?; }
                    Ok(json!({ "on": netcharts::user_opted_in(&c, user.id), "enabled": federation::enabled(&c), "min_listeners": netcharts::min_listeners(&c), "user_cap": netcharts::USER_CAP }))
                }
                "admin_federation" => {
                    if args["name"].is_string() || args["description"].is_string() || args["url"].is_string() || args["region"].is_string() {
                        federation::save_node(&lock(), args["name"].as_str(), args["description"].as_str(), args["url"].as_str(), args["region"].as_str())?;
                        audit("changed this server's federation identity", "federation", "");
                    }
                    federation::overview(&lock())
                }
                "admin_federation_peer_add" => { let r = federation::add_peer(db, &field("url"))?; audit("asked a server to peer", "federation", &field("url")); Ok(r) }
                "admin_federation_peer_accept" => { let r = federation::accept(db, args["id"].as_i64().ok_or("Missing id")?)?; audit("accepted a peer", "federation", ""); Ok(r) }
                "admin_federation_peer_check" => federation::check(db, args["id"].as_i64().ok_or("Missing id")?),
                "admin_federation_peer_block" => { let r = federation::block(&lock(), args["id"].as_i64().ok_or("Missing id")?, args["on"].as_bool().unwrap_or(true))?; audit("changed a peer's block", "federation", ""); Ok(r) }
                "admin_federation_peer_remove" => { let r = federation::remove(db, args["id"].as_i64().ok_or("Missing id")?)?; audit("removed a peer", "federation", ""); Ok(r) }
                "admin_ip_allow" => {
                    if args["rules"].is_string() {
                        ops::ip_save(&lock(), &field("rules"), args["proxy"].as_bool().unwrap_or(false), peer, forwarded.as_deref())?;
                        audit("changed the address allow-list", "security", "");
                    }
                    Ok(ops::ip_settings(&lock(), ops::client_ip(peer, forwarded.as_deref())))
                }
                "scrobble_status" => ops::scrobble_status(&lock(), user.id),
                "scrobble_connect" => {
                    let who = match field("service").as_str() {
                        "listenbrainz" => ops::connect_listenbrainz(&cfg.db_path, user.id, &field("token"))?,
                        "lastfm" => ops::connect_lastfm(&cfg.db_path, user.id, &field("username"), &field("password"))?,
                        "subsonic" => ops::connect_subsonic(&lock(), user.id)?,
                        _ => return Err("Unknown service".into()),
                    };
                    Ok(json!({ "name": who }))
                }
                "scrobble_disconnect" => { ops::disconnect(&lock(), user.id, &field("service"))?; Ok(json!({})) }
                n if n.starts_with("party_") => {
                    let held = lock();
                    let who: String = held.query_row("SELECT name FROM users WHERE id=?", [user.id], |r| r.get(0)).unwrap_or_else(|_| "Someone".into());
                    party::act(&held, user.id, n, &who, &args)
                }
                "download_add" => {
                    let file_id=args["file_id"].as_i64().ok_or("Missing file id")?;
                    let bytes=args["bytes"].as_i64().unwrap_or(0).max(0);
                    let db=lock();
                    let recording_id=db.query_row("SELECT recording_id FROM files WHERE id=? AND (owner_id IS NULL OR owner_id=?)",
                        params![file_id,user.id],|r|r.get::<_,i64>(0)).map_err(|_|"File not found")?;
                    db.execute("INSERT INTO user_downloads(user_id,file_id,recording_id,bytes,downloaded_at)
                        VALUES(?1,?2,?3,?4,strftime('%s','now'))
                        ON CONFLICT(user_id,file_id) DO UPDATE SET recording_id=excluded.recording_id,bytes=excluded.bytes,downloaded_at=strftime('%s','now')",
                        params![user.id,file_id,recording_id,bytes])?;
                    Ok(json!({}))
                }
                "download_remove" => {
                    let file_id=args["file_id"].as_i64().ok_or("Missing file id")?;
                    lock().execute("DELETE FROM user_downloads WHERE user_id=? AND file_id=?",params![user.id,file_id])?;
                    Ok(json!({}))
                }
                "user_upload_delete" => {
                    let id=args["id"].as_i64().ok_or("Missing upload id")?;
                    lib::delete_user_file(&lock(),id,user.id)?.ok_or("Upload not found")?;
                    Ok(json!({}))
                }
                "stream_report" => {
                    let db=lock();
                    db.execute("INSERT INTO delivery_failures(at,path,detail) VALUES(?,?,?)",
                        params![std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() as i64,
                        format!("browser:{}",field("source").chars().take(200).collect::<String>()),
                        field("detail").chars().take(500).collect::<String>()])?;
                    Ok(json!({}))
                }
                "admin_set_curation" => {
                    let key=field("key");let db=lock();
                    admin::set_curation(&db,&key,&field("value"))?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"changed curation",&key,&field("value"))?;
                    Ok(json!({}))
                }
                "admin_set_home_layout" => {
                    let sections = args["sections"].as_array().ok_or("Missing homepage sections")?
                        .iter().map(|value| value.as_str().map(String::from).ok_or("Invalid homepage section"))
                        .collect::<Result<Vec<_>, _>>()?;
                    let db=lock();
                    admin::set_home_layout(&db,&sections)?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"changed homepage layout","platform",&sections.join(", "))?;
                    Ok(json!({}))
                }
                "two_factor_begin" => users::begin_two_factor(&lock(),&user,&field("password")),
                "two_factor_confirm" => {
                    users::confirm_two_factor(&lock(),&user,&field("code"))?;
                    Ok(json!({}))
                }
                "two_factor_disable" => {
                    users::disable_two_factor(&lock(),&user,&field("password"),&field("code"))?;
                    Ok(json!({}))
                }
                "admin_two_factor_reset" => {
                    let id=args["id"].as_i64().ok_or("Missing user id")?;
                    if id==user.id { return Err("Use your profile to change your own two-factor settings".into()) }
                    let db=lock();
                    let is_admin:bool=db.query_row("SELECT admin FROM users WHERE id=?",[id],|r|r.get(0))?;
                    if is_admin&&!user.admin { return Err("Only a built-in administrator can reset an administrator's two-factor authentication".into()) }
                    users::reset_two_factor(&db,id)?;
                    let target=db.query_row("SELECT name FROM users WHERE id=?",[id],|r|r.get::<_,String>(0))?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"reset two-factor authentication",&target,"Removed two-factor secret and revoked sessions")?;
                    Ok(json!({}))
                }
                "admin_user_limits" => {
                    let db=lock();
                    if !users::action(&db,&user,"admin_user_limits",&args)? { return Err("Could not update user limits".into()) }
                    let id=args["id"].as_i64().ok_or("Missing user id")?;
                    let target=db.query_row("SELECT name FROM users WHERE id=?",[id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Unknown".into());
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"changed account limits",&target,
                        &format!("Library songs: {}; simultaneous streams: {}",args["library_quota"],args["stream_limit"]))?;
                    Ok(json!({}))
                }
                "admin_role_save" => {
                    let permissions=args["permissions"].as_array().ok_or("Missing role permissions")?
                        .iter().map(|value| value.as_str().map(String::from).ok_or("Invalid role permission"))
                        .collect::<Result<Vec<_>,_>>()?;
                    let id=if args["id"].is_null(){None}else{Some(args["id"].as_i64().ok_or("Invalid role id")?)};
                    let db=lock();
                    users::save_role(&db,&user,id,&field("name"),&permissions)?;
                    let role_id=db.query_row("SELECT id FROM roles WHERE name=? COLLATE NOCASE",[field("name").trim()],|r|r.get::<_,i64>(0))?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"saved role",&field("name"),&permissions.join(", "))?;
                    Ok(json!({"id":role_id}))
                }
                "admin_role_delete" => {
                    let id=args["id"].as_i64().ok_or("Missing role id")?;
                    let db=lock();
                    let name=db.query_row("SELECT name FROM roles WHERE id=?",[id],|r|r.get::<_,String>(0))?;
                    users::delete_role(&db,&user,id)?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"deleted role",&name,"Assigned accounts returned to the member role")?;
                    Ok(json!({}))
                }
                "admin_user_role" => {
                    let target=args["user"].as_i64().ok_or("Missing user id")?;
                    let role=if args["role"].is_null(){None}else{Some(args["role"].as_i64().ok_or("Invalid role id")?)};
                    let db=lock();
                    users::assign_role(&db,&user,target,role)?;
                    let target_name=db.query_row("SELECT name FROM users WHERE id=?",[target],|r|r.get::<_,String>(0))?;
                    let role_name=role.and_then(|id|db.query_row("SELECT name FROM roles WHERE id=?",[id],|r|r.get::<_,String>(0)).ok()).unwrap_or_else(||"Member".into());
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"assigned role",&target_name,&role_name)?;
                    Ok(json!({}))
                }
                "admin_set_recommendation" => {
                    let key=field("key");let db=lock();
                    admin::set_recommendation(&db,&key,&field("value"))?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"changed recommendations",&key,&field("value"))?;
                    Ok(json!({}))
                }
                "admin_recommendation_exclude" => {
                    let db=lock();admin::set_recommendation_exclusion(&db,&field("kind"),&field("value"))?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"excluded recommendation",&field("value"),&field("kind"))?;
                    Ok(json!({}))
                }
                "admin_recommendation_unexclude" => {
                    let db=lock();admin::remove_recommendation_exclusion(&db,&field("kind"),&field("value"))?;
                    Ok(json!({}))
                }
                "admin_clear_failed_logins" => {
                    lock().execute("DELETE FROM login_events WHERE success=0", [])?;
                    Ok(json!({}))
                }
                "metadata_update" => {
                    let id=args["id"].as_i64().ok_or("Missing recording id")?;
                    let db=lock();
                    let before=db.query_row("SELECT title,artist,album FROM recordings WHERE id=?",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional()?.ok_or("Recording not found")?;
                    let result=admin::update_metadata(&db,id,&args)?;
                    let after=db.query_row("SELECT title,artist,album FROM recordings WHERE id=?",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?)))?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"edited metadata",&format!("{} — {}",after.1,after.0),&format!("Before: {} / {} / {}; after: {} / {} / {}",before.1,before.2,before.0,after.1,after.2,after.0))?;
                    Ok(result)
                }
                "metadata_batch" => {
                    let ids=args["ids"].as_array().ok_or("Missing recording IDs")?.iter().filter_map(|v|v.as_i64()).collect::<Vec<_>>();
                    let field=args["field"].as_str().ok_or("Missing metadata field")?;
                    let value=args["value"].as_str().unwrap_or("");
                    let db=lock();
                    let changed=admin::batch_metadata(&db,&ids,field,value)?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"batch edited metadata",&format!("{changed} recordings"),&format!("{field} set to {value:?}"))?;
                    Ok(json!({"changed":changed}))
                }
                "art_refresh" => {
                    let artist=field("artist");let album=args["album"].as_str();
                    let db=lock();
                    admin::refresh_art(&db,&artist,album)?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"refreshed artwork",album.unwrap_or(&artist),&"Artwork cache cleared")?;
                    Ok(json!({}))
                }
                "admin_session_revoke" => {
                    let id=field("user").parse::<i64>().map_err(|_| "Invalid user")?;
                    lock().execute("DELETE FROM sessions WHERE user_id=?", [id])?;
                    let db=lock();
                    let name=db.query_row("SELECT name FROM users WHERE id=?",[id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Unknown".into());
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"revoked sessions",&name,&"All sign-in sessions revoked")?;
                    Ok(json!({}))
                }
                "admin_announcement" => {
                    let db=lock();
                    let kind=field("kind");
                    let expires=args["expires"].as_i64().unwrap_or(0);
                    admin::set_announcement(&db,&field("text"),if kind=="warning"||kind=="success"{&kind}else{"info"},expires)?;
                    let actor=db.query_row("SELECT name FROM users WHERE id=?",[user.id],|r|r.get::<_,String>(0)).unwrap_or_else(|_|"Administrator".into());
                    admin::audit(&db,user.id,&actor,"changed announcement","platform","Platform announcement updated")?;
                    Ok(json!({}))
                }
                "task_run" => {
                    let retry = args["retry_id"].as_i64().map(|id| tasks::retry(&lock(), id)).transpose()?;
                    let task = retry.as_ref().and_then(|v| v["task"].as_str()).unwrap_or_else(|| args["task"].as_str().unwrap_or("")).to_string();
                    let options = retry.as_ref().map(|v| &v["args"]).unwrap_or(&args);
                    match task.as_str() {
                        "scan" => lib::start_scan(cfg.db_path.clone()),
                        "podcast_refresh" => podcasts::start(cfg.db_path.clone(), podcasts::feeds(&lock())?),
                        "archive_import" => {
                            need("Internet Archive")?;
                            let kind = options["kind"].as_str().unwrap_or("all");
                            let query = extras::archive_bulk_query(kind).ok_or("Unknown Internet Archive collection")?;
                            extras::start_archive_import(cfg.db_path.clone(), query.to_string(), kind);
                        }
                        "matches" => extras::start_matching(cfg.db_path.clone()),
                        "fill_genres" => {
                            need("MusicBrainz")?;
                            if lib::status().running { return Err("A library scan or genre lookup is already running".into()) }
                            providers::fill_genres(cfg.db_path.clone());
                        }
                        "maintenance" => tasks::start_maintenance(cfg.db_path.clone())?,
                        "backup" => {
                            let keep=options["keep"].as_u64().unwrap_or_else(|| users::setting(&lock(), "backup_keep").ok().and_then(|n| n.parse().ok()).unwrap_or(7)) as usize;
                            tasks::start_backup(cfg.db_path.clone(), keep.clamp(1, 30))?;
                        }
                        _ => return Err("Unknown server task".into()),
                    }
                    Ok(json!({}))
                }
                "task_cancel" => { tasks::cancel(&lock(), args["id"].as_i64().ok_or("Missing task id")?)?; Ok(json!({})) }
                "task_clear" => { tasks::clear_finished(&lock())?; Ok(json!({})) }
                "playback_sync" => users::sync_playback(&lock(), &user, &args),
                "playback_command" => users::playback_command(&lock(), &user, &args),
                "add_archive" => {
                    need("Internet Archive")?;
                    let (id, tracks) = extras::archive_item(&field("url"))?;
                    let db = lock();
                    extras::save_item(&db, &id, &tracks)?;
                    set_name(&db, &format!("archive.org:{id}"), &args)?;
                    Ok(json!({}))
                }
                "add_archive_all" => {
                    need("Internet Archive")?;
                    let kind = args["kind"].as_str().unwrap_or("all");
                    let query = extras::archive_bulk_query(kind).ok_or("Unknown Internet Archive collection")?;
                    extras::start_archive_import(cfg.db_path.clone(), query.to_string(), kind);
                    Ok(json!({ "started": true }))
                }
                "server_info" => {
                    let db = lock();
                    let count = |sql: &str| -> Res<i64> { Ok(db.query_row(sql, [], |r| r.get(0))?) };
                    let bytes: u64 = ["", "-wal"].iter().map(|end| {
                        let mut p = cfg.db_path.clone().into_os_string();
                        p.push(end);
                        std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
                    }).sum();
                    Ok(json!({ "version": env!("CARGO_PKG_VERSION"), "songs": count("SELECT COUNT(*) FROM recordings")?,
                        "files": count("SELECT COUNT(*) FROM files")?, "people": count("SELECT COUNT(*) FROM users")?,
                        "bytes": bytes, "lan": cfg.lan, "port": cfg.port }))
                }
                "test_folder" => { full_folder(&field("path"))?; Ok(json!({})) }
                "plex_auth_start" => providers::plex_pin_start(),
                "plex_auth_check" => {
                    let id = args["id"].as_i64().ok_or("Missing Plex sign-in id")?;
                    let code = field("code");
                    let client = field("client");
                    providers::plex_pin_check(id, &code, &client)
                }
                "connect_share" => {
                    let kind = field("kind");
                    let server = field("server");
                    let share = field("share");
                    let user = args["user"].as_str().unwrap_or("").to_string();
                    let secret = args["secret"].as_str().unwrap_or("").to_string();
                    let name = args["name"].as_str().unwrap_or("Network share").trim().to_string();
                    let save = args["save"].as_bool().unwrap_or(false);
                    let old_path = args["old"].as_str().unwrap_or("").to_string();
                    let mount = mount_network_share(&kind, &server, &share, &user, &secret, &data_root(&cfg.db_path))?;
                    if save {
                        let db = lock();
                        if !users::enabled(&db, "Filesystem (remote share)")? && !users::enabled(&db, "Filesystem (local disk)")? {
                            return Err("Add a Filesystem music provider first".into());
                        }
                        let full = full_folder(&mount)?;
                        if !old_path.is_empty() && old_path != full {
                            forget(&db, &old_path)?;
                            db.execute("DELETE FROM folders WHERE path=?", [&old_path])?;
                            lib::prune(&db)?;
                        }
                        db.execute("INSERT OR IGNORE INTO folders VALUES(?)", [&full])?;
                        set_name(&db, &full, &json!({"name": name, "type":"share"}))?;
                        drop(db);
                        lib::start_scan(cfg.db_path.clone());
                    }
                    Ok(json!({"path": mount}))
                }
                "test_remote" => {
                    let remote = from_form(&lock(), &args)?;
                    providers::test(&remote)?;
                    Ok(json!({}))
                }
                "test_archive" => Ok(json!({ "songs": extras::archive_item(&field("url"))?.1.len() })),
                "home_settings" => speakers::settings(&lib::open(&cfg.db_path)?),
                "test_home" => speakers::test(&lib::open(&cfg.db_path)?, &args),
                "song_spotify" => soloist::link_get(&lib::open(&cfg.db_path)?, a_id(&args)?),
                "song_spotify_set" => { soloist::link_set(&lib::open(&cfg.db_path)?, a_id(&args)?, &field("link"))?; Ok(json!({})) }
                "lb_picks" => ops::listenbrainz_picks(&cfg.db_path, user.id),
                "apple_info" => Ok(applemusic::info(&lib::open(&cfg.db_path)?)),
                "apple_save" => { applemusic::save(&lib::open(&cfg.db_path)?, args["token"].as_str().unwrap_or(""))?; Ok(json!({})) }
                "apple_remove" => { applemusic::remove(&lib::open(&cfg.db_path)?)?; Ok(json!({})) }
                "meta_order" => Ok(json!({ "sources": providers::order_list(&lib::open(&cfg.db_path)?) })),
                "meta_order_set" => {
                    let names: Vec<String> = args["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
                    providers::save_order(&lib::open(&cfg.db_path)?, &names)?;
                    Ok(json!({ "sources": providers::order_list(&lib::open(&cfg.db_path)?) }))
                }
                "addon_list" => addons::list(&lib::open(&cfg.db_path)?),
                "addon_on" => { addons::turn_on(&lib::open(&cfg.db_path)?, &args)?; providers::sync(cfg.db_path.clone()); Ok(json!({})) }
                "addon_off" => { addons::turn_off(&lib::open(&cfg.db_path)?, args["id"].as_str().ok_or("Missing id")?)?; Ok(json!({})) }
                "soloist_save" => { soloist::save(&lib::open(&cfg.db_path)?, &args)?; Ok(json!({})) }
                "soloist_remove" => { soloist::remove(&lib::open(&cfg.db_path)?)?; Ok(json!({})) }
                "soloist_start" => { soloist::start(&lib::open(&cfg.db_path)?, &data_root(&cfg.db_path))?; Ok(json!({})) }
                "soloist_stop" => { soloist::stop(); Ok(json!({})) }
                "soloist_status" => soloist::status(&lib::open(&cfg.db_path)?, &data_root(&cfg.db_path)),
                "soloist_command" => soloist::command(&lib::open(&cfg.db_path)?, &data_root(&cfg.db_path), &args),
                "matches" => { extras::start_matching(cfg.db_path.clone()); Ok(json!({})) }
                "add_feed" => {
                    need("Podcast RSS feed").or_else(|_| need("iTunes podcast search"))?;
                    let feed = field("url").trim().to_string();
                    if !radio::web_link(&feed) { return Err("Paste the podcast's RSS feed link".into()) }
                    lock().execute("INSERT OR IGNORE INTO subs VALUES(?,?)", rusqlite::params![user.id, feed])?;
                    podcasts::start(cfg.db_path.clone(), vec![feed]);
                    Ok(json!({}))
                }
                "podcast_preview" => {
                    need("Podcast RSS feed").or_else(|_| need("iTunes podcast search"))?;
                    let feed = field("url").trim().to_string();
                    if !radio::web_link(&feed) { return Err("Paste the podcast's RSS feed link".into()) }
                    podcasts::preview(&feed)
                }
                "podcast_search" => { need("iTunes podcast search")?; meta::podcast_search(&field("term")) }
                "top_podcasts" => { need("iTunes podcast search")?; meta::top_podcasts(&field("country")) }
                "mcp_status" => Ok(json!({ "on": mcp::enabled(&lock()) })),
                "mcp_set" => { mcp::set(&lock(), args["value"].as_bool().unwrap_or(false))?; Ok(json!({})) }
                "hue_pair" => hue::pair(&args),
                "hue_save" => hue::save(&lib::open(&cfg.db_path)?, &args),
                "hue_info" => hue::info(&lib::open(&cfg.db_path)?),
                "hue_choose" => hue::choose(&lib::open(&cfg.db_path)?, &args),
                "hue_remove" => { hue::remove(&lib::open(&cfg.db_path)?)?; Ok(json!({})) }
                "hue_color" => hue::colour(&lib::open(&cfg.db_path)?, &args),
                "sound_status" => sound::status(&lib::open(&cfg.db_path)?),
                "sound_run" => { sound::start(cfg.db_path.clone(), args["again"].as_bool().unwrap_or(false))?; Ok(json!({})) }
                "sound_stop" => { sound::stop(); Ok(json!({})) }
                "sound_auto" => { sound::set_auto(&lib::open(&cfg.db_path)?, args["value"].as_bool().unwrap_or(false))?; Ok(json!({})) }
                "players" => speakers::players(&lib::open(&cfg.db_path)?),
                "player_status" => speakers::status(&lib::open(&cfg.db_path)?, &args),
                "player_control" => speakers::control(&lib::open(&cfg.db_path)?, &args),
                "player_play" => speakers::play(&lib::open(&cfg.db_path)?, &args, cfg.port, cfg.lan),
                "tunein_search" => { need("TuneIn Radio")?; providers::tunein(&field("term")) }
                "tunein_stream" => { need("TuneIn Radio")?; Ok(json!({ "url": providers::tunein_stream(&field("url"))? })) }
                "fill_genres" => { need("MusicBrainz")?; providers::fill_genres(cfg.db_path.clone()); Ok(json!({})) }
                "refresh_feeds" => {
                    let feeds = podcasts::feeds(&lock())?;
                    podcasts::start(cfg.db_path.clone(), feeds);
                    Ok(json!({}))
                }
                "radio_search" => { need("RadioBrowser")?; radio::search(&args) }
                "add_station" => {
                    if !radio::web_link(field("url").trim()) { return Err("Paste a stream link starting with http".into()) }
                    let station = json!({ "name": args["name"], "url": radio::resolve(field("url").trim())? });
                    users::action(&lock(), &user, "save_station", &station)?;
                    Ok(json!({}))
                }
                name => {
                    let run = || {
                        let db = lock();
                        if users::action(&db, &user, name, &args)? { Ok(json!({})) } else { action(&db, name, &args) }
                    };
                    lib::EDITS.fetch_add(1, Relaxed);
                    let mut result: Res<Value> = run();
                    for _ in 0..5 {
                        if !matches!(&result, Err(e) if e.to_string().contains("locked")) { break }
                        thread::sleep(std::time::Duration::from_millis(100));
                        result = run();
                    }
                    lib::EDITS.fetch_sub(1, Relaxed);
                    if result.is_ok() && (name == "scan" || name == "add_folder" || name == "update_folder") {
                        lib::start_scan(cfg.db_path.clone());
                    }
                    if result.is_ok() && (name == "add_remote" || name == "update_remote" || name == "sync_remotes") {
                        providers::sync(cfg.db_path.clone());
                    }
                    result
                }
            })();
            match result {
                Ok(v) => send_json(req, 200, v),
                Err(e) => error(req, 400, &e.to_string()),
            }
        }
        _ => Ok(req.respond(Response::empty(405))?),
    }
}

fn a_id(a: &Value) -> Res<i64> { Ok(a["id"].as_i64().ok_or("Missing id")?) }

fn data_root(db_path: &std::path::Path) -> PathBuf {
    db_path.parent().map(PathBuf::from).filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| PathBuf::from("."))
}

fn keep_fresh(db_path: PathBuf) {
    let hour = env::var("CRATE_HOUR_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(3600u64);
    thread::spawn(move || {
        let (mut music, mut feeds, mut backup, mut charts) = (std::time::Instant::now(), std::time::Instant::now(), std::time::Instant::now(), std::time::Instant::now());
        loop {
            thread::sleep(std::time::Duration::from_secs((hour / 60).clamp(1, 60)));
            let Ok(db) = lib::open(&db_path) else { continue };
            soloist::remind(&db, &data_root(&db_path));
            sound::tick(&db_path);
            if charts.elapsed().as_secs() >= (hour / 2).max(30) {
                charts = std::time::Instant::now();
                if federation::enabled(&db) { let shared: federation::Db = Arc::new(Mutex::new(db)); let _ = netcharts::sync(&shared); continue; }
            }
            let due = |key: &str, last: std::time::Instant| {
                let hours = users::setting(&db, key).ok().and_then(|h| h.parse::<u64>().ok()).unwrap_or(0);
                hours > 0 && last.elapsed().as_secs() >= hours * hour
            };
            if due("rescan_hours", music) {
                music = std::time::Instant::now();
                lib::start_scan(db_path.clone());
                if db.query_row("SELECT EXISTS(SELECT 1 FROM remotes)", [], |r| r.get(0)).unwrap_or(false) { providers::sync(db_path.clone()) }
            }
            if due("feeds_hours", feeds) {
                feeds = std::time::Instant::now();
                if let Ok(list) = podcasts::feeds(&db) { podcasts::start(db_path.clone(), list) }
            }
            if due("backup_hours", backup) {
                backup = std::time::Instant::now();
                let keep=users::setting(&db, "backup_keep").ok().and_then(|n| n.parse::<usize>().ok()).unwrap_or(7).clamp(1, 30);
                if let Err(e) = tasks::start_backup(db_path.clone(), keep) { eprintln!("Could not start scheduled backup: {e}") }
            }
        }
    });
}

fn main() -> Res<()> {
    let port: u16 = env::var("CRATE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8765);
    let db_path = match env::var_os("CRATE_DB") {
        Some(p) => PathBuf::from(p),
        None => env::current_exe()?.with_file_name("crate.db"),
    };
    let first = lib::open(&db_path)?;
    tasks::recover(&first)?;
    secrets::init(&first, &db_path)?;
    ops::init(&db_path);
    library::backfill_years(db_path.clone());
    ops::reload(&first);
    let db: Db = Arc::new(Mutex::new(first));
    let options: Value = std::fs::read_to_string("/data/options.json").ok()
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let setup_code = env::var("CRATE_PASSWORD").ok().or_else(|| options["password"].as_str().map(String::from))
        .filter(|p| !p.is_empty());
    if env::var_os("CRATE_REQUIRE_PASSWORD").is_some() && setup_code.is_none() {
        return Err("Set a password in the app's configuration first".into());
    }
    let lan = setup_code.is_some() || env::var_os("CRATE_LAN").is_some();
    let url = format!("http://127.0.0.1:{port}");
    println!("Tessera is running at {url} (Ctrl+C to stop)");
    if env::var_os("CRATE_NO_BROWSER").is_none() {
        let _ = open::that(&url);
    }
    transcode::init(&db_path);
    party::start();
    addons::init(&data_root(&db_path));
    soloist::autostart(&db.lock().unwrap_or_else(|e| e.into_inner()), &data_root(&db_path));
    keep_fresh(db_path.clone());
    let ui_dir = env::var_os("CRATE_UI_DIR").map(PathBuf::from).unwrap_or_else(|| db_path.with_file_name("ui"));
    if ui_dir.join("index.html").is_file() { println!("Serving your web page from {}", ui_dir.display()); }
    let cfg = Arc::new(Config { port, lan, setup_code, db_path, ui_dir });
    let bind = if lan { "0.0.0.0" } else { "127.0.0.1" };
    web::run((bind, port), move |req| {
        if let Err(e) = handle(req, &db, &cfg) { eprintln!("{e}"); }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn remote_art_only_fetches_public_hosts() {
        for h in ["127.0.0.1", "10.1.2.3", "192.168.0.5", "172.16.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fd00::1", "fe80::1"] {
            assert!(!super::public_host(h), "{h} should be refused");
        }
        assert!(super::public_host("93.184.216.34"));
        assert!(super::remote_art("http://example.com/a.png").is_none());
        assert!(super::remote_art("https://127.0.0.1/a.png").is_none());
        assert!(super::remote_text("http://127.0.0.1:8080/t.vtt", 1000).is_none());
        assert!(super::remote_text("http://169.254.169.254/latest", 1000).is_none());
        assert!(super::remote_text("ftp://example.com/t", 1000).is_none());
    }

    use super::*;

    #[test]
    fn upload_names_are_reduced_to_safe_supported_basenames() {
        assert_eq!(upload_name("%2e%2e%2fMy%20Song.flac").as_deref(),Some("MySong.flac"));
        assert_eq!(upload_name("not-music.txt"),None);
        assert_eq!(upload_name(""),None);
    }

    #[test]
    fn per_user_stream_permit_enforces_cap_and_releases_capacity() {
        let first=acquire_user_stream(8_765_432,1).unwrap();
        assert!(acquire_user_stream(8_765_432,1).is_none());
        assert!(acquire_user_stream(8_765_433,1).is_some());
        drop(first);
        assert!(acquire_user_stream(8_765_432,1).is_some());
    }
}
