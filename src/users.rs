use crate::library::{self as lib, Res};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct User {
    pub id: i64,
    pub admin: bool,
    pub two_factor_enabled: bool,
    pub two_factor_setup_required: bool,
}

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS users(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT UNIQUE COLLATE NOCASE, hash TEXT, admin INTEGER,
  library_quota INTEGER NOT NULL DEFAULT 0, stream_limit INTEGER NOT NULL DEFAULT 0, storage_quota INTEGER NOT NULL DEFAULT 0,
  totp_secret TEXT NOT NULL DEFAULT '', totp_pending TEXT NOT NULL DEFAULT '', totp_enabled INTEGER NOT NULL DEFAULT 0,
  role_id INTEGER REFERENCES roles(id) ON DELETE SET NULL);
CREATE TABLE IF NOT EXISTS roles(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE COLLATE NOCASE,
  permissions TEXT NOT NULL DEFAULT '[]');
CREATE TABLE IF NOT EXISTS sessions(token TEXT PRIMARY KEY, user_id INTEGER, made INTEGER);
CREATE TABLE IF NOT EXISTS federation_groups(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, include_me INTEGER NOT NULL DEFAULT 1);
CREATE TABLE IF NOT EXISTS federation_group_members(group_id INTEGER NOT NULL, node_id TEXT NOT NULL, PRIMARY KEY(group_id,node_id));
CREATE TABLE IF NOT EXISTS fed_follows(user_id INTEGER NOT NULL, node_id TEXT NOT NULL, name TEXT NOT NULL, added INTEGER NOT NULL, PRIMARY KEY(user_id,node_id,name));
CREATE TABLE IF NOT EXISTS fed_followers(user_id INTEGER NOT NULL, node_id TEXT NOT NULL, name TEXT NOT NULL, added INTEGER NOT NULL, PRIMARY KEY(user_id,node_id,name));
CREATE TABLE IF NOT EXISTS user_prefs(user_id INTEGER NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY(user_id,key));
CREATE TABLE IF NOT EXISTS fed_reports(node_id TEXT NOT NULL, start INTEGER NOT NULL, body TEXT NOT NULL, fetched INTEGER NOT NULL, PRIMARY KEY(node_id,start));
CREATE TABLE IF NOT EXISTS federation_node(id INTEGER PRIMARY KEY CHECK(id=1), secret TEXT NOT NULL, name TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '', url TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS federation_peers(id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL UNIQUE, node_id TEXT NOT NULL UNIQUE, name TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '',
  public_key TEXT NOT NULL, protocol INTEGER NOT NULL DEFAULT 1, status TEXT NOT NULL, added INTEGER NOT NULL, last_seen INTEGER, last_error TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS api_tokens(id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL, hash TEXT NOT NULL UNIQUE, scope TEXT NOT NULL DEFAULT 'full', created INTEGER NOT NULL,
  expires INTEGER NOT NULL DEFAULT 0, last_used INTEGER NOT NULL DEFAULT 0, last_ip TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS user_songs(user_id INTEGER, recording_id INTEGER, in_library INTEGER DEFAULT 0,
  favourite INTEGER DEFAULT 0, disliked INTEGER DEFAULT 0, plays INTEGER DEFAULT 0, pinned INTEGER,
  PRIMARY KEY(user_id, recording_id));
CREATE TABLE IF NOT EXISTS user_moods(user_id INTEGER, recording_id INTEGER, mood TEXT, UNIQUE(user_id, recording_id, mood));
CREATE TABLE IF NOT EXISTS user_stations(user_id INTEGER, url TEXT, name TEXT, detail TEXT, PRIMARY KEY(user_id, url));
CREATE TABLE IF NOT EXISTS subs(user_id INTEGER, url TEXT, PRIMARY KEY(user_id, url));
CREATE TABLE IF NOT EXISTS progress(user_id INTEGER, episode_id INTEGER, position REAL, played INTEGER, PRIMARY KEY(user_id, episode_id));
CREATE TABLE IF NOT EXISTS playback_state(user_id INTEGER PRIMARY KEY, device_id TEXT NOT NULL, state TEXT NOT NULL,
  updated INTEGER NOT NULL, command_id INTEGER NOT NULL DEFAULT 0, command TEXT);
CREATE TABLE IF NOT EXISTS providers(kind TEXT, name TEXT, PRIMARY KEY(kind, name));
CREATE TABLE IF NOT EXISTS server(key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE IF NOT EXISTS lyrics(recording_id INTEGER PRIMARY KEY, synced TEXT, plain TEXT);
CREATE TABLE IF NOT EXISTS audit_log(id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL,
  actor_id INTEGER, actor TEXT, action TEXT NOT NULL, target TEXT, detail TEXT);
CREATE TABLE IF NOT EXISTS announcements(id INTEGER PRIMARY KEY AUTOINCREMENT, text TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'info', active INTEGER NOT NULL DEFAULT 1,
  created INTEGER NOT NULL, expires INTEGER);
CREATE TABLE IF NOT EXISTS login_events(id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL,
  username TEXT NOT NULL, success INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS recommendation_exclusions(id INTEGER PRIMARY KEY, kind TEXT NOT NULL,
  value TEXT NOT NULL, UNIQUE(kind,value));
CREATE TABLE IF NOT EXISTS delivery_failures(id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL,
  path TEXT NOT NULL, detail TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS user_downloads(user_id INTEGER NOT NULL, file_id INTEGER NOT NULL,
  recording_id INTEGER NOT NULL, bytes INTEGER NOT NULL DEFAULT 0, downloaded_at INTEGER NOT NULL,
  PRIMARY KEY(user_id,file_id));
";

pub const DETAILS: [&str; 6] = ["display", "gender", "birthday", "email", "country", "about"];

const SERVER: [(&str, &str, &[&str]); 29] = [
    ("members_parties", "on", &["on", "off"]),
    ("transcode_profiles", "aac256,aac128,opus96", &[]),
    ("transcode_cache_gb", "10", &[]),
    ("transcode_paused", "off", &["on", "off"]),
    ("name", "Tessera", &[]),
    ("show_names", "off", &["on", "off"]),
    ("session_days", "90", &["1", "7", "30", "90"]),
    ("members_speakers", "on", &["on", "off"]),
    ("members_podcasts", "on", &["on", "off"]),
    ("members_stations", "on", &["on", "off"]),
    ("rescan_hours", "0", &["0", "1", "6", "24"]),
    ("feeds_hours", "0", &["0", "1", "6", "24"]),
    ("backup_hours", "0", &["0", "24", "168"]),
    ("backup_keep", "7", &["1", "3", "5", "7", "14", "30"]),
    ("login_lockout", "off", &["on","off"]),
    ("featured_album", "", &[]),
    ("featured_artist", "", &[]),
    ("featured_playlist", "", &[]),
    ("recommendation_weight_history", "70", &[]),
    ("recommendation_weight_familiarity", "50", &[]),
    ("recommendation_discovery", "50", &[]),
    ("explicit_content", "off", &["on","off"]),
    ("home_sections", "", &[]),
    ("require_2fa", "off", &["on", "off"]),
    ("api_enabled", "on", &["on", "off"]),
    ("federation", "off", &["on", "off"]),
    ("fed_min_listeners", "2", &["1", "2", "3", "5"]),
    ("fed_share_catalog", "off", &["on", "off"]),
    ("fed_share_audio", "off", &["on", "off"]),
];

pub fn setting(db: &Connection, key: &str) -> Res<String> {
    let saved: Option<String> = db.query_row("SELECT value FROM server WHERE key=?", [key], |r| r.get(0)).optional()?;
    Ok(saved.unwrap_or_else(|| SERVER.iter().find(|s| s.0 == key).map_or("", |s| s.1).to_string()))
}
pub fn settings(db: &Connection) -> Res<Value> {
    let mut all = serde_json::Map::new();
    for (key, _, _) in SERVER { all.insert(key.into(), json!(setting(db, key)?)); }
    Ok(Value::Object(all))
}

pub fn playback(db: &Connection, u: &User) -> Res<Value> {
    let row: Option<(String, String, i64, i64, Option<String>)> = db.query_row(
        "SELECT device_id,state,updated,command_id,command FROM playback_state WHERE user_id=?",
        [u.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional()?;
    let Some((device, state, updated, command_id, command)) = row else { return Ok(json!({})) };
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    Ok(json!({
        "device": device,
        "state": serde_json::from_str::<Value>(&state)?,
        "updated": updated,
        "active": now - updated <= 30,
        "command_id": command_id,
        "command": command.and_then(|v| serde_json::from_str::<Value>(&v).ok())
    }))
}

pub fn sync_playback(db: &Connection, u: &User, a: &Value) -> Res<Value> {
    let device = a["device"].as_str().ok_or("Missing device")?;
    if device.is_empty() || device.len() > 80 || !device.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err("Invalid device".into());
    }
    let state = a.get("state").filter(|v| v.is_object()).ok_or("Missing playback state")?;
    let encoded = serde_json::to_string(state)?;
    if encoded.len() > 60_000 { return Err("Playback state is too large".into()) }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    let tx = db.unchecked_transaction()?;
    let owner: Option<(String, i64)> = db.query_row(
        "SELECT device_id,updated FROM playback_state WHERE user_id=?",
        [u.id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let accepted = a["claim"].as_bool() == Some(true)
        || owner.as_ref().is_none_or(|(current, updated)| current == device || now - updated > 30);
    if accepted {
        db.execute(
            "INSERT INTO playback_state(user_id,device_id,state,updated,command_id,command) VALUES(?,?,?, ?,0,NULL)
             ON CONFLICT(user_id) DO UPDATE SET device_id=excluded.device_id,state=excluded.state,updated=excluded.updated,
               command=CASE WHEN playback_state.device_id=excluded.device_id THEN playback_state.command ELSE NULL END",
            params![u.id, device, encoded, now])?;
        if let Some(ack) = a["command_ack"].as_i64() {
            db.execute("UPDATE playback_state SET command=NULL WHERE user_id=? AND device_id=? AND command_id=?",
                params![u.id, device, ack])?;
        }
    }
    tx.commit()?;
    let mut current = playback(db, u)?;
    current["accepted"] = json!(accepted);
    Ok(current)
}

pub fn playback_command(db: &Connection, u: &User, a: &Value) -> Res<Value> {
    let device = a["device"].as_str().ok_or("Missing device")?;
    let command = a["command"].as_str().ok_or("Missing command")?;
    if !["play", "pause", "toggle", "seek", "next", "previous", "stop"].contains(&command) {
        return Err("Unknown playback command".into());
    }
    let value = a["value"].as_f64();
    if command == "seek" && !value.is_some_and(|v| v.is_finite() && (0.0..=86400.0).contains(&v)) {
        return Err("Invalid seek position".into());
    }
    let encoded = serde_json::to_string(&json!({"action": command, "value": value}))?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    let changed = db.execute(
        "UPDATE playback_state SET command_id=command_id+1,command=? WHERE user_id=? AND device_id=? AND updated>=?",
        params![encoded, u.id, device, now - 30])?;
    if changed == 0 { return Err("The active player is no longer available".into()) }
    playback(db, u)
}

fn token() -> Res<String> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn count(db: &Connection) -> Res<i64> {
    Ok(db.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?)
}

fn check_username(name: &str) -> Res<()> {
    let fine = |c: char| c.is_alphanumeric() || "._-".contains(c);
    if !(2..=30).contains(&name.chars().count()) || !name.chars().all(fine) {
        return Err("A username is 2 to 30 letters or numbers, with no spaces (. _ - are fine)".into());
    }
    Ok(())
}

fn check_password(password: &str) -> Res<()> {
    if password.chars().count() < 6 { return Err("Use a password of at least 6 characters".into()) }
    Ok(())
}

pub fn create(db: &Connection, username: &str, password: &str, admin: bool, details: &Value) -> Res<i64> {
    let username = username.trim();
    check_username(username)?;
    check_password(password)?;
    let tx = db.unchecked_transaction()?;
    db.execute("INSERT INTO users(name,hash,admin,display) VALUES(?1,?2,?3,?1)",
        params![username, password_auth::generate_hash(password), admin]).map_err(|_| "That username is already taken")?;
    let id = db.last_insert_rowid();
    describe(db, id, details)?;
    tx.commit()?;
    Ok(id)
}

fn describe(db: &Connection, id: i64, a: &Value) -> Res<()> {
    for column in DETAILS {
        let Some(value) = a[if column == "display" { "name" } else { column }].as_str() else { continue };
        let value = value.trim();
        let limit = if column == "about" { 500 } else { 80 };
        if value.chars().count() > limit { return Err(format!("Keep that under {limit} characters").into()) }
        if column == "birthday" && !value.is_empty() {
            let real: bool = db.query_row("SELECT IFNULL(date(?1)=?1 AND ?1 BETWEEN '1900-01-01' AND date('now'), 0)", [value], |r| r.get(0))?;
            if !real { return Err("Enter a real birthday".into()) }
        }
        db.execute(&format!("UPDATE users SET {column}=? WHERE id=?"), params![value, id])?;
    }
    db.execute("UPDATE users SET display=name WHERE id=? AND display=''", [id])?;
    Ok(())
}

pub fn adopt(db: &Connection, id: i64) -> Res<()> {
    let tx = db.unchecked_transaction()?;
    db.execute("INSERT OR IGNORE INTO user_songs(user_id,recording_id,in_library,plays,pinned) \
        SELECT ?1,id,in_library,plays,pinned FROM recordings WHERE in_library=1 OR plays>0 OR pinned IS NOT NULL", [id])?;
    db.execute("UPDATE playlists SET user_id=?1 WHERE user_id IS NULL", [id])?;
    db.execute("INSERT OR IGNORE INTO user_stations(user_id,url,name,detail) SELECT ?1,url,name,detail FROM stations", [id])?;
    db.execute("INSERT OR IGNORE INTO subs SELECT ?1,url FROM feeds", [id])?;
    db.execute("INSERT OR IGNORE INTO progress(user_id,episode_id,position,played) SELECT ?1,id,position,played FROM episodes WHERE position>0 OR played=1", [id])?;
    db.execute("UPDATE recordings SET in_library=0", [])?;
    tx.commit()?;
    Ok(())
}

pub fn sign_in(db: &Connection, name: &str, password: &str, code: &str) -> Res<String> {
    let name=name.trim();
    if setting(db,"login_lockout")?.as_str()=="on" {
        let now=SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
        let failed=db.query_row("SELECT COUNT(*) FROM login_events WHERE username=? AND success=0 AND at>=?",
            params![name,now-900],|r|r.get::<_,i64>(0))?;
        if failed>=5 { return Err("Too many failed sign-in attempts. Try again later.".into()) }
    }
    let found: Option<(i64, String, String, bool)> = db.query_row(
        "SELECT id,hash,totp_secret,totp_enabled FROM users WHERE name=?", [name],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
    let now=SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    let password_ok=matches!(&found,Some((_,hash,_,_)) if password_auth::verify_password(password,hash).is_ok());
    let code_ok=found.as_ref().is_some_and(|(_,_,secret,enabled)| !enabled || crate::totp::current(&crate::secrets::reveal(secret),code));
    let success=password_ok&&code_ok;
    db.execute("INSERT INTO login_events(at,username,success) VALUES(?,?,?)",
        params![now,name,if success{1}else{0}])?;
    let _=db.execute("DELETE FROM login_events WHERE at<?",[now-30*86400])?;
    match found {
        Some((id,_,_,_)) if success=>session(db,id),
        Some((_,_,_,true)) if password_ok=>Err("That two-factor authentication code is invalid".into()),
        _=>Err("That username and password do not match".into())
    }
}

pub fn session(db: &Connection, id: i64) -> Res<String> {
    let t = token()?;
    db.execute("INSERT INTO sessions VALUES(?,?,strftime('%s','now'))", params![t, id])?;
    Ok(t)
}

pub fn current(db: &Connection, token: &str) -> Res<Option<User>> {
    let lasts = setting(db, "session_days")?.parse::<i64>().unwrap_or(90) * 86400;
    let found = db.query_row("SELECT u.id,u.admin,u.totp_enabled FROM sessions s JOIN users u ON u.id=s.user_id \
        WHERE s.token=? AND s.made > strftime('%s','now') - ?", params![token, lasts],
        |r| Ok((r.get::<_,i64>(0)?,r.get::<_,bool>(1)?,r.get::<_,bool>(2)?))).optional()?;
    let required = setting(db,"require_2fa")? == "on";
    Ok(found.map(|(id,admin,two_factor_enabled)| User {
        id, admin, two_factor_enabled, two_factor_setup_required: required && !two_factor_enabled,
    }))
}

pub fn begin_two_factor(db: &Connection, user: &User, password: &str) -> Res<Value> {
    if user.two_factor_enabled { return Err("Two-factor authentication is already enabled".into()) }
    let (username,hash):(String,String)=db.query_row("SELECT name,hash FROM users WHERE id=?",[user.id],
        |r|Ok((r.get(0)?,r.get(1)?)))?;
    password_auth::verify_password(password,&hash).map_err(|_|"Your current password is wrong")?;
    let secret=crate::totp::secret()?;
    db.execute("UPDATE users SET totp_pending=? WHERE id=?",
        params![crate::secrets::seal(&secret)?,user.id])?;
    Ok(json!({"secret":secret,"uri":crate::totp::uri(&username,&secret)}))
}

pub fn confirm_two_factor(db: &Connection, user: &User, code: &str) -> Res<()> {
    let pending:String=db.query_row("SELECT totp_pending FROM users WHERE id=?",[user.id],|r|r.get(0))?;
    let secret=crate::secrets::reveal(&pending);
    if secret.is_empty() || !crate::totp::current(&secret,code) {
        return Err("That code did not match. Check your authenticator and try again.".into());
    }
    db.execute("UPDATE users SET totp_secret=totp_pending,totp_pending='',totp_enabled=1 WHERE id=?",[user.id])?;
    Ok(())
}

pub fn disable_two_factor(db: &Connection, user: &User, password: &str, code: &str) -> Res<()> {
    if setting(db,"require_2fa")? == "on" { return Err("An administrator requires two-factor authentication".into()) }
    let (hash,secret,enabled):(String,String,bool)=db.query_row(
        "SELECT hash,totp_secret,totp_enabled FROM users WHERE id=?",[user.id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    password_auth::verify_password(password,&hash).map_err(|_|"Your current password is wrong")?;
    if !enabled || !crate::totp::current(&crate::secrets::reveal(&secret),code) {
        return Err("That two-factor authentication code is invalid".into());
    }
    db.execute("UPDATE users SET totp_secret='',totp_pending='',totp_enabled=0 WHERE id=?",[user.id])?;
    Ok(())
}

pub fn reset_two_factor(db: &Connection, target: i64) -> Res<()> {
    let changed=db.execute("UPDATE users SET totp_secret='',totp_pending='',totp_enabled=0 WHERE id=?",[target])?;
    if changed==0 { return Err("User not found".into()) }
    db.execute("DELETE FROM sessions WHERE user_id=?",[target])?;
    db.execute("DELETE FROM api_tokens WHERE user_id=?",[target])?;
    Ok(())
}

pub fn admin_only(action: &str) -> bool {
    ["add_folder", "remove_folder", "scan", "add_archive", "add_archive_all", "remove_item", "matches", "merge", "split",
     "add_user", "remove_user", "provider", "add_remote", "remove_remote", "sync_remotes", "fill_genres", "set_role",
     "update_folder", "update_remote", "name_source", "update_home", "song_spotify_set", "apple_save", "apple_remove", "meta_order", "meta_order_set", "mcp_status", "mcp_set", "hue_pair", "hue_save", "hue_info", "hue_choose", "hue_remove", "sound_status", "sound_run", "sound_stop", "sound_auto", "addon_list", "addon_on", "addon_off", "soloist_save", "soloist_remove", "soloist_start", "soloist_stop", "test_folder", "test_remote", "jf_find", "jf_quick_start", "jf_quick_check", "plex_start", "plex_check", "plex_pick", "test_archive", "test_home", "home_settings",
     "server_setting", "transcode_cancel", "transcode_clear", "transcode_forget", "reset_password", "sign_out_others", "server_info",
     "admin_session_revoke","admin_announcement","admin_audit","admin_integrations","metadata_update","metadata_batch","art_refresh",
     "admin_role_save","admin_role_delete","admin_user_role",
     "meta_decide","genre_merge","genre_undo","genre_ignore","genre_unignore_all","admin_library_health","admin_diagnostics","admin_invites","admin_invite_create","admin_invite_revoke","admin_webhooks","admin_webhook_add","admin_webhook_delete","admin_webhook_toggle","admin_webhook_test","admin_lastfm_keys","admin_ip_allow",
     "admin_set_curation","admin_set_home_layout","admin_user_limits","admin_two_factor_reset","admin_set_recommendation","admin_recommendation_exclude","admin_recommendation_unexclude","admin_clear_failed_logins","admin_federation","admin_federation_peer_add","admin_federation_peer_accept","admin_federation_peer_check","admin_federation_peer_block","admin_federation_peer_remove","admin_federation_charts_sync","admin_federation_group_save","admin_federation_group_delete"].contains(&action)
}

pub const ROLE_PERMISSIONS: [(&str, &str); 8] = [
    ("library", "Music library"),
    ("users", "Users and roles"),
    ("analytics", "Analytics and overview"),
    ("editorial", "Editorial and recommendations"),
    ("streaming", "Streaming monitor"),
    ("security", "Security and audit"),
    ("automation", "Server tasks and health"),
    ("integrations", "Integrations"),
];

pub fn permission_for_action(action: &str) -> Option<&'static str> {
    Some(match action {
        "add_folder"|"remove_folder"|"scan"|"add_archive"|"add_archive_all"|"remove_item"|
        "matches"|"merge"|"split"|"song_spotify_set"|"provider"|"add_remote"|"remove_remote"|"sync_remotes"|
        "fill_genres"|"update_folder"|"update_remote"|"name_source"|"update_home"|
        "test_folder"|"test_remote"|"jf_find"|"jf_quick_start"|"jf_quick_check"|"plex_start"|"plex_check"|"plex_pick"|"test_archive"|"test_home"|"home_settings"|
        "metadata_update"|"metadata_batch"|"art_refresh"|"meta_decide"|"genre_merge"|"genre_undo"|"genre_ignore"|"genre_unignore_all" => "library",
        "add_user"|"remove_user"|"reset_password"|"admin_user_limits"|"admin_invites"|"admin_invite_create"|"admin_invite_revoke" => "users",
        "apple_save"|"apple_remove"|"meta_order"|"meta_order_set"|"mcp_status"|"mcp_set"|"hue_pair"|"hue_save"|"hue_info"|"hue_choose"|"hue_remove"|"sound_status"|"sound_run"|"sound_stop"|"sound_auto"|"addon_list"|"addon_on"|"addon_off"|"soloist_save"|"soloist_remove"|"soloist_start"|"soloist_stop"|"admin_webhooks"|"admin_webhook_add"|"admin_webhook_delete"|"admin_webhook_toggle"|"admin_webhook_test"|"admin_lastfm_keys" => "integrations",
        "admin_ip_allow" => "security",
        "admin_library_health" => "library",
        "admin_diagnostics" => "automation",
        "admin_role_save"|"admin_role_delete"|"admin_user_role" => "users",
        "admin_announcement" => "editorial",
        "admin_overview"|"admin_analytics" => "analytics",
        "admin_set_curation"|"admin_set_home_layout"|"admin_set_recommendation"|
        "admin_recommendation_exclude"|"admin_recommendation_unexclude" => "editorial",
        "admin_streaming"|"admin_transcoding"|"transcode_cancel"|"transcode_clear"|"transcode_forget" => "streaming",
        "admin_session_revoke"|"admin_two_factor_reset"|"admin_audit"|
        "admin_clear_failed_logins"|"admin_security" => "security",
        "admin_federation"|"admin_federation_peer_add"|"admin_federation_peer_accept"|"admin_federation_peer_check"|"admin_federation_peer_block"|"admin_federation_peer_remove"|"admin_federation_charts_sync"|"admin_federation_group_save"|"admin_federation_group_delete" => "integrations",
        "task_run"|"task_cancel"|"task_clear"|"admin_health"|"tasks"|
        "archive_import"|"admin_backup" => "automation",
        "admin_integrations" => "integrations",
        _ => return None,
    })
}

pub fn can(db: &Connection, user: &User, permission: &str) -> Res<bool> {
    if user.admin { return Ok(true) }
    let role: Option<String> = db.query_row(
        "SELECT r.permissions FROM users u JOIN roles r ON r.id=u.role_id WHERE u.id=?",
        [user.id], |r| r.get(0)).optional()?;
    let Some(role) = role else { return Ok(false) };
    let permissions: Vec<String> = serde_json::from_str(&role)?;
    Ok(permissions.iter().any(|p| p == permission))
}

pub fn role_list(db: &Connection) -> Res<Value> {
    let mut roles = Vec::new();
    for mut role in lib::rows(db, "SELECT id,name,permissions FROM roles ORDER BY name COLLATE NOCASE")? {
        let permissions = serde_json::from_str(role["permissions"].as_str().unwrap_or("[]"))?;
        role.insert("permissions".into(), permissions);
        roles.push(Value::Object(role));
    }
    let permissions = ROLE_PERMISSIONS.iter().map(|(key,label)| json!({"key":key,"label":label})).collect::<Vec<_>>();
    Ok(json!({"roles":roles,"permissions":permissions}))
}

pub fn save_role(db: &Connection, actor: &User, id: Option<i64>, name: &str, permissions: &[String]) -> Res<()> {
    let name = name.trim();
    if name.is_empty() || name.len() > 60 { return Err("Role names must be 1–60 characters".into()) }
    if permissions.len() > ROLE_PERMISSIONS.len() || permissions.iter().any(|p| !ROLE_PERMISSIONS.iter().any(|(key,_)| key == p)) {
        return Err("Role contains an unknown permission".into())
    }
    let mut allowed = Vec::new();
    if !actor.admin {
        for (key,_) in ROLE_PERMISSIONS {
            if can(db, actor, key)? { allowed.push(key); }
        }
    }
    if !actor.admin && permissions.iter().any(|p| !allowed.contains(&p.as_str())) {
        return Err("You cannot grant permissions that you do not have".into())
    }
    if let Some(id) = id {
        let current: String = db.query_row("SELECT permissions FROM roles WHERE id=?", [id], |r| r.get(0))?;
        for permission in serde_json::from_str::<Vec<String>>(&current)? {
            if !actor.admin && !can(db,actor,&permission)? {
                return Err("You cannot edit a role with permissions you do not have".into())
            }
        }
    }
    let encoded = serde_json::to_string(permissions)?;
    if let Some(id) = id {
        db.execute("UPDATE roles SET name=?,permissions=? WHERE id=?", params![name,encoded,id])?;
        if db.changes() == 0 { return Err("Role not found".into()) }
    } else {
        db.execute("INSERT INTO roles(name,permissions) VALUES(?,?)", params![name,encoded])?;
    }
    Ok(())
}

pub fn assign_role(db: &Connection, actor: &User, target: i64, role: Option<i64>) -> Res<()> {
    if target == actor.id { return Err("You cannot change your own role".into()) }
    if !actor.admin {
        let current: Option<String> = db.query_row(
            "SELECT r.permissions FROM users u JOIN roles r ON r.id=u.role_id WHERE u.id=?",
            [target], |r| r.get(0)).optional()?;
        if let Some(current) = current {
            for permission in serde_json::from_str::<Vec<String>>(&current)? {
                if !can(db,actor,&permission)? {
                    return Err("You cannot change a user whose role has permissions you do not have".into())
                }
            }
        }
        if let Some(role_id) = role {
            let permissions: String = db.query_row("SELECT permissions FROM roles WHERE id=?", [role_id], |r| r.get(0))?;
            let assigned: Vec<String> = serde_json::from_str(&permissions)?;
            for permission in assigned {
                if !can(db, actor, &permission)? {
                    return Err("You cannot assign a role with permissions you do not have".into())
                }
            }
        }
    }
    let changed = db.execute("UPDATE users SET role_id=? WHERE id=? AND admin=0", params![role,target])?;
    if changed == 0 { return Err("User not found or cannot change a built-in administrator".into()) }
    Ok(())
}

pub fn delete_role(db: &Connection, actor: &User, id: i64) -> Res<()> {
    let permissions: String = db.query_row("SELECT permissions FROM roles WHERE id=?", [id], |r| r.get(0))?;
    for permission in serde_json::from_str::<Vec<String>>(&permissions)? {
        if !actor.admin && !can(db,actor,&permission)? {
            return Err("You cannot delete a role with permissions you do not have".into())
        }
    }
    db.execute("UPDATE users SET role_id=NULL WHERE role_id=?", [id])?;
    let changed = db.execute("DELETE FROM roles WHERE id=?", [id])?;
    if changed == 0 { return Err("Role not found".into()) }
    Ok(())
}

pub fn enabled(db: &Connection, name: &str) -> Res<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM providers WHERE name=?)", [name], |r| r.get(0))?)
}

fn owns(db: &Connection, u: &User, playlist: i64) -> Res<()> {
    let ok: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM playlists WHERE id=? AND user_id=?)", [playlist, u.id], |r| r.get(0))?;
    if ok { return Ok(()) }
    let shared: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM playlist_collaborators WHERE playlist_id=? AND user_id=?)", [playlist, u.id], |r| r.get(0))?;
    if shared { Ok(()) } else { Err("That playlist is not yours".into()) }
}
pub fn notify(db:&Connection, user_id:i64, kind:&str, text:&str, link:&str)->Res<()>{
    db.execute("INSERT INTO notifications(user_id,kind,text,created,seen,link) VALUES(?,?,?,strftime('%s','now'),0,?)", params![user_id,kind,text,link])?;
    Ok(())
}

fn clean_remote(v: &Value) -> Res<String> {
    let s = |k: &str, n: usize| v[k].as_str().unwrap_or("").trim().chars().take(n).collect::<String>();
    let src = s("src", 80);
    let parts: Vec<&str> = src.split('/').collect();
    let ok = parts.len() == 4 && parts[0].is_empty() && parts[1] == "fedaudio" && parts[2].len() == 16 && parts[2].chars().all(|c| c.is_ascii_hexdigit())
        && !parts[3].is_empty() && parts[3].chars().all(|c| c.is_ascii_digit());
    if !ok { return Err("That is not a song on a connected server".into()) }
    let title = s("title", 300);
    if title.is_empty() { return Err("Missing title".into()) }
    Ok(json!({ "title": title, "artist": s("artist", 300), "album": s("album", 300), "server": s("server", 120), "format": s("format", 8),
        "seconds": v["seconds"].as_f64().unwrap_or(0.0).clamp(0.0, 86400.0), "src": src }).to_string())
}

fn snapshot_playlist(db:&Connection, playlist_id:i64)->Res<()>{
    let ids:Vec<Value>=db.prepare("SELECT recording_id,remote FROM entries WHERE playlist_id=? ORDER BY IFNULL(position,id),id")?
        .query_map([playlist_id],|r| Ok((r.get::<_,Option<i64>>(0)?,r.get::<_,Option<String>>(1)?)))?.collect::<Result<Vec<_>,_>>()?
        .into_iter().map(|(id,remote)| match (id,remote) { (Some(i),_)=>json!(i), (None,Some(t))=>serde_json::from_str(&t).unwrap_or(Value::Null), _=>Value::Null }).filter(|v| !v.is_null()).collect();
    let snapshot=serde_json::to_string(&ids)?;
    db.execute("INSERT INTO playlist_versions(playlist_id,saved,snapshot) VALUES(?,strftime('%s','now'),?)", params![playlist_id,snapshot])?;
    db.execute("DELETE FROM playlist_versions WHERE playlist_id=? AND id NOT IN (SELECT id FROM playlist_versions WHERE playlist_id=? ORDER BY saved DESC,id DESC LIMIT 20)", params![playlist_id,playlist_id])?;
    Ok(())
}
fn sync_smart_playlist(db:&Connection, user_id:i64, playlist_id:i64)->Res<()>{
    let rules:Option<String>=db.query_row("SELECT smart_rules FROM playlists WHERE id=? AND user_id=?",[playlist_id,user_id],|r| r.get(0)).optional()?.flatten();
    let Some(rules)=rules else { return Ok(()) };
    let rules:Value=serde_json::from_str(&rules).unwrap_or(json!({}));
    let all=crate::recommend::filtered_songs_for_user(db,user_id,&rules)?;
    let wanted:Vec<i64>=all.into_iter().take(500).collect();
    snapshot_playlist(db,playlist_id)?;
    db.execute("DELETE FROM entries WHERE playlist_id=?", [playlist_id])?;
    for (i,rid) in wanted.iter().enumerate() { db.execute("INSERT INTO entries(playlist_id,recording_id,position) VALUES(?,?,?)", params![playlist_id,rid,(i as i64)+1])?; }
    db.execute("UPDATE playlists SET updated=strftime('%s','now') WHERE id=?",[playlist_id])?;
    Ok(())
}
pub fn action(db: &Connection, u: &User, name: &str, a: &Value) -> Res<bool> {
    let int = |k: &str| a[k].as_i64().ok_or_else(|| format!("Missing {k}"));
    let text = |k: &str| a[k].as_str().ok_or_else(|| format!("Missing {k}"));
    let on = a["value"].as_bool().unwrap_or(false);
    let row = |id: i64| db.execute("INSERT OR IGNORE INTO user_songs(user_id,recording_id) VALUES(?,?)", [u.id, id]);
    match name {
        "library" | "favourite" | "disliked" | "pin" | "played" | "skipped" => {
            let id = int("id")?;
            row(id)?;
            if (name == "library" || name == "favourite") && on {
                library_capacity(db, u, id)?;
            }
            let sql = match name {
                "library" => "UPDATE user_songs SET in_library=?1, favourite=favourite AND ?1 WHERE user_id=?2 AND recording_id=?3",
                "favourite" => "UPDATE user_songs SET favourite=?1, in_library=in_library OR ?1, disliked=disliked AND NOT ?1 WHERE user_id=?2 AND recording_id=?3",
                "disliked" => "UPDATE user_songs SET disliked=?1, favourite=favourite AND NOT ?1 WHERE user_id=?2 AND recording_id=?3",
                "skipped" => "UPDATE user_songs SET skips=skips+?1 WHERE user_id=?2 AND recording_id=?3",
                "pin" => "UPDATE user_songs SET pinned=?1 WHERE user_id=?2 AND recording_id=?3",
                _ => "UPDATE user_songs SET plays=plays+?1, last_played=strftime('%s','now') WHERE user_id=?2 AND recording_id=?3",
            };
            let value = match name { "pin" => a["value"].as_i64(), "played" | "skipped" => Some(1), _ => Some(i64::from(on)) };
            db.execute(sql, params![value, u.id, id])?;
            if name == "played" { crate::ops::played(db, u.id, id); }
            lib::prune(db)?;
        }
        "scrobble_remote" => { crate::ops::played_external(db, u.id, text("title")?, a["artist"].as_str().unwrap_or(""), a["album"].as_str().unwrap_or("")); }
        "new_playlist" => {
            let n = text("name")?.trim();
            if n.is_empty() { return Err("Give the playlist a name".into()) }
            let folder = a["folder"].as_str().unwrap_or("").trim();
            let description = a["description"].as_str().unwrap_or("").trim();
            let smart = a["smart_rules"].as_str().filter(|s| !s.trim().is_empty());
            db.execute("INSERT INTO playlists(name,user_id,description,smart_rules,folder,updated) VALUES(?,?,?,?,?,strftime('%s','now'))", params![n, u.id, description, smart, folder])?;
            let id = db.last_insert_rowid();
            if let Some(song) = a["song"].as_i64() {
                db.execute("INSERT INTO entries(playlist_id,recording_id) VALUES(?,?)", [id, song])?;
            }
            for song in a["songs"].as_array().into_iter().flatten().filter_map(Value::as_i64).take(500) {
                db.execute("INSERT INTO entries(playlist_id,recording_id) VALUES(?,?)", [id, song])?;
            }
            if smart.is_some() { sync_smart_playlist(db, u.id, id)?; }
        }
        "delete_playlist" => {
            owns(db, u, int("id")?)?;
            let id=int("id")?;
            db.execute("DELETE FROM entries WHERE playlist_id=?", [id])?;
            db.execute("DELETE FROM playlist_versions WHERE playlist_id=?", [id])?;
            db.execute("DELETE FROM playlist_collaborators WHERE playlist_id=?", [id])?;
            db.execute("DELETE FROM playlists WHERE id=?", [id])?;
            lib::prune(db)?;
        }
        "rename_playlist" => {
            let (id, n) = (int("id")?, text("name")?.trim());
            owns(db, u, id)?;
            if n.is_empty() { return Err("Give the playlist a name".into()) }
            db.execute("UPDATE playlists SET name=?,updated=strftime('%s','now') WHERE id=?", params![n, id])?;
        }
        "save_playlist_details" => {
            let id=int("id")?; owns(db,u,id)?;
            let n=text("name")?.trim(); if n.is_empty(){return Err("Give the playlist a name".into())}
            let description=a["description"].as_str().unwrap_or("").trim();
            let folder=a["folder"].as_str().unwrap_or("").trim();
            let is_public=a["is_public"].as_bool().unwrap_or(false);
            let smart=a.get("smart_rules").and_then(|v| v.as_str()).map(str::trim).filter(|s|!s.is_empty()).map(str::to_string);
            if smart.as_ref().is_some_and(|s| serde_json::from_str::<Value>(s).is_err()) { return Err("Smart playlist rules are not valid JSON".into()) }
            let share = if is_public || a["share"].as_bool().unwrap_or(false) {
                db.query_row("SELECT share_code FROM playlists WHERE id=?", [id], |r| r.get::<_,Option<String>>(0))?.filter(|s|!s.is_empty()).unwrap_or_else(|| token().unwrap_or_else(|_| format!("{id:x}")))
            } else { String::new() };
            db.execute("UPDATE playlists SET name=?,description=?,folder=?,is_public=?,share_code=?,smart_rules=?,updated=strftime('%s','now') WHERE id=?",
                params![n,description,folder,is_public as i64, if share.is_empty(){None}else{Some(share.clone())}, smart, id])?;
            if let Some(rules)=smart { let _=rules; sync_smart_playlist(db,u.id,id)?; }
        }
        "playlist_snapshot" => {
            let id=int("id")?; owns(db,u,id)?;
            snapshot_playlist(db,id)?;
        }
        "playlist_restore" => {
            let (id,version)= (int("id")?, int("version")?); owns(db,u,id)?;
            let snapshot:String=db.query_row("SELECT snapshot FROM playlist_versions WHERE id=? AND playlist_id=?",[version,id],|r| r.get(0))?;
            let ids:Vec<Value>=serde_json::from_str(&snapshot)?;
            db.execute("DELETE FROM entries WHERE playlist_id=?", [id])?;
            for item in ids {
                if let Some(rid)=item.as_i64() { db.execute("INSERT INTO entries(playlist_id,recording_id) VALUES(?,?)",[id,rid])?; }
                else if let Ok(r)=clean_remote(&item) { db.execute("INSERT INTO entries(playlist_id,remote) VALUES(?,?)",params![id,r])?; }
            }
            db.execute("UPDATE playlists SET updated=strftime('%s','now') WHERE id=?", [id])?;
        }
        "playlist_duplicate" => {
            let id=int("id")?; owns(db,u,id)?;
            let (name,description,folder,smart):(String,String,String,Option<String>)=db.query_row("SELECT name,IFNULL(description,''),IFNULL(folder,''),smart_rules FROM playlists WHERE id=?",[id],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
            db.execute("INSERT INTO playlists(name,user_id,description,folder,smart_rules,updated) VALUES(?,?,?,?,?,strftime('%s','now'))", params![format!("{name} copy"),u.id,description,folder,smart])?;
            let new_id=db.last_insert_rowid();
            db.execute("INSERT INTO entries(playlist_id,recording_id,position,remote) SELECT ?1,recording_id,position,remote FROM entries WHERE playlist_id=?2 ORDER BY IFNULL(position,id),id",[new_id,id])?;
        }
        "playlist_move" => {
            let (list, entry, by) = (int("playlist")?, int("entry")?, int("by")?);
            owns(db, u, list)?;
            let mut order: Vec<(i64, i64)> = db.prepare("SELECT id, IFNULL(position,id) FROM entries WHERE playlist_id=? ORDER BY 2, id")?
                .query_map([list], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            let at = order.iter().position(|e| e.0 == entry).ok_or("That song is not in the playlist")?;
            let to = (at as i64).saturating_add(by).clamp(0, order.len() as i64 - 1) as usize;
            let places: Vec<i64> = order.iter().map(|e| e.1).collect();
            let moving = order.remove(at);
            order.insert(to, moving);
            for (e, place) in order.iter().zip(places) { db.execute("UPDATE entries SET position=? WHERE id=?", [place, e.0])?; }
        }
        "playlist_add" => {
            owns(db, u, int("playlist")?)?;
            snapshot_playlist(db,int("playlist")?)?;
            db.execute("INSERT INTO entries(playlist_id,recording_id) VALUES(?,?)", [int("playlist")?, int("id")?])?;
            db.execute("UPDATE playlists SET updated=strftime('%s','now') WHERE id=?",[int("playlist")?])?;
        }
        "playlist_add_remote" => {
            let list = int("playlist")?; owns(db, u, list)?;
            let smart: Option<String> = db.query_row("SELECT smart_rules FROM playlists WHERE id=?", [list], |r| r.get(0))?;
            if smart.is_some_and(|s| !s.is_empty()) { return Err("A smart playlist fills itself, so you cannot add songs by hand".into()) }
            let text = clean_remote(a)?;
            let src = serde_json::from_str::<Value>(&text)?["src"].as_str().unwrap_or("").to_string();
            let have: i64 = db.query_row("SELECT COUNT(*) FROM entries WHERE playlist_id=? AND remote IS NOT NULL", [list], |r| r.get(0))?;
            if have >= 500 { return Err("A playlist can hold 500 songs from other servers".into()) }
            let dupe: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM entries WHERE playlist_id=? AND remote LIKE ?)", params![list, format!("%\"src\":\"{src}\"%")], |r| r.get(0))?;
            if dupe { return Err("That song is already in this playlist".into()) }
            snapshot_playlist(db, list)?;
            db.execute("INSERT INTO entries(playlist_id,remote) VALUES(?,?)", params![list, text])?;
            db.execute("UPDATE playlists SET updated=strftime('%s','now') WHERE id=?", [list])?;
        }
        "playlist_remove" => {
            if let Some(pid)=db.query_row("SELECT playlist_id FROM entries WHERE id=? AND playlist_id IN (SELECT id FROM playlists WHERE user_id=?)", params![int("entry")?,u.id], |r| r.get::<_,i64>(0)).optional()? { snapshot_playlist(db,pid)?; }
            db.execute("DELETE FROM entries WHERE id=? AND playlist_id IN (SELECT id FROM playlists WHERE user_id=?)", [int("entry")?, u.id])?;
            lib::prune(db)?;
        }
        "mood" => {
            let mood = text("mood")?.trim().to_lowercase();
            if mood.is_empty() { return Err("Type a mood".into()) }
            let sql = if a["on"].as_bool() == Some(false) { "DELETE FROM user_moods WHERE user_id=? AND recording_id=? AND mood=?" }
                      else { "INSERT OR IGNORE INTO user_moods VALUES(?,?,?)" };
            db.execute(sql, params![u.id, int("id")?, mood])?;
        }
        "save_station" => {
            let (n, url) = (text("name")?.trim(), text("url")?);
            if !url.starts_with("https://") && !url.starts_with("http://") { return Err("Paste a stream link starting with http".into()) }
            db.execute("INSERT OR REPLACE INTO user_stations(user_id,url,name,detail,logo) VALUES(?,?,?,?,?)",
                params![u.id, url, if n.is_empty() { url } else { n }, a["detail"].as_str().unwrap_or(""),
                    a["logo"].as_str().filter(|l| l.starts_with("https://")).unwrap_or("")])?;
        }
        "remove_station" => { db.execute("DELETE FROM user_stations WHERE user_id=? AND url=?", params![u.id, text("url")?])?; }
        "remove_feed" => { db.execute("DELETE FROM subs WHERE user_id=? AND url=?", params![u.id, text("url")?])?; }
        "episode" => {
            db.execute("INSERT OR REPLACE INTO progress(user_id,episode_id,position,played,at) VALUES(?,?,?,?,strftime('%s','now'))", params![u.id, int("id")?,
                a["position"].as_f64().unwrap_or(0.0), a["played"].as_bool().unwrap_or(false)])?;
        }
        "layout" => {
            let value = a["value"].as_object().ok_or("Missing value")?;
            let text = serde_json::to_string(value)?;
            if text.len() > 20_000 { return Err("Too many pins. Remove some first".into()) }
            db.execute("UPDATE users SET layout=? WHERE id=?", params![text, u.id])?;
        }
        "follow" => {
            let id=int("id")?;
            if id==u.id { return Err("You cannot follow yourself".into()) }
            let on=a["on"].as_bool().unwrap_or(true);
            if on {
                db.execute("INSERT OR IGNORE INTO follows(follower_id,user_id) VALUES(?,?)", params![u.id,id])?;
                let me:String=db.query_row("SELECT IIF(display='',name,display) FROM users WHERE id=?",[u.id],|r| r.get(0)).unwrap_or_else(|_| "Someone".into());
                notify(db,id,"follow",&format!("{me} started following you"),"#/social")?;
            } else { db.execute("DELETE FROM follows WHERE follower_id=? AND user_id=?", params![u.id,id])?; }
        }
        "notification_read" => {
            if a["all"].as_bool().unwrap_or(false) { db.execute("UPDATE notifications SET seen=1 WHERE user_id=?", [u.id])?; }
            else { db.execute("UPDATE notifications SET seen=1 WHERE user_id=? AND id=?", params![u.id,int("id")?])?; }
        }
        "journal_save" => {
            let title=text("title")?.trim().to_string(); if title.is_empty() { return Err("Give the entry a title".into()) }
            let body=a["body"].as_str().unwrap_or("").trim().to_string();
            let kind=a["kind"].as_str().unwrap_or("note").trim().to_string();
            let ref_id=a["ref_id"].as_str().unwrap_or("").trim().to_string();
            if let Some(id)=a["id"].as_i64() {
                db.execute("UPDATE listening_journal SET title=?,body=?,kind=?,ref_id=? WHERE id=? AND user_id=?", params![title,body,kind,ref_id,id,u.id])?;
            } else {
                db.execute("INSERT INTO listening_journal(user_id,created,kind,ref_id,title,body) VALUES(?,strftime('%s','now'),?,?,?,?)", params![u.id,kind,ref_id,title,body])?;
            }
        }
        "journal_delete" => { db.execute("DELETE FROM listening_journal WHERE id=? AND user_id=?", params![int("id")?,u.id])?; }
        "playlist_share" => {
            let id=int("id")?; owns(db,u,id)?;
            let share_code = db.query_row("SELECT share_code FROM playlists WHERE id=?", [id], |r| r.get::<_,Option<String>>(0))?.filter(|s|!s.is_empty()).unwrap_or_else(|| token().unwrap_or_else(|_| format!("{id:x}")));
            let is_public = a["is_public"].as_bool().unwrap_or(true);
            db.execute("UPDATE playlists SET share_code=?,is_public=?,updated=strftime('%s','now') WHERE id=?", params![share_code,is_public as i64,id])?;
        }
        "playlist_collaborator_add" => {
            let id=int("id")?; owns(db,u,id)?;
            let other=int("user_id")?;
            db.execute("INSERT OR REPLACE INTO playlist_collaborators(playlist_id,user_id,role) VALUES(?,?,?)", params![id,other,a["role"].as_str().unwrap_or("edit")])?;
            let name:String=db.query_row("SELECT name FROM playlists WHERE id=?",[id],|r| r.get(0))?;
            notify(db,other,"playlist",&format!("You were added to playlist \"{}\"",name), &format!("#/playlist/{id}"))?;
        }
        "playlist_collaborator_remove" => {
            let id=int("id")?; owns(db,u,id)?;
            db.execute("DELETE FROM playlist_collaborators WHERE playlist_id=? AND user_id=?", params![id,int("user_id")?])?;
        }
        "playlist_import_shared" => {
            let source=int("id")?;
            let (name,description,folder,smart):(String,String,String,Option<String>)=db.query_row("SELECT name,IFNULL(description,''),IFNULL(folder,''),smart_rules FROM playlists WHERE id=? AND is_public=1",[source],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
            db.execute("INSERT INTO playlists(name,user_id,description,folder,smart_rules,updated) VALUES(?,?,?,?,?,strftime('%s','now'))", params![format!("{name} (shared copy)"),u.id,description,folder,smart])?;
            let new_id=db.last_insert_rowid();
            db.execute("INSERT INTO entries(playlist_id,recording_id,position) SELECT ?1,recording_id,position FROM entries WHERE playlist_id=?2 AND recording_id IS NOT NULL ORDER BY IFNULL(position,id),id",[new_id,source])?;
        }
        "playlist_sync_smart" => { let id=int("id")?; owns(db,u,id)?; sync_smart_playlist(db,u.id,id)?; }
        "change_password" => {
            let (old, new) = (text("old")?, text("new")?);
            let hash: String = db.query_row("SELECT hash FROM users WHERE id=?", [u.id], |r| r.get(0))?;
            password_auth::verify_password(old, &hash).map_err(|_| "Your current password is wrong")?;
            check_password(new)?;
            db.execute("UPDATE users SET hash=? WHERE id=?", params![password_auth::generate_hash(new), u.id])?;
        }
        "profile" => {
            let id = a["id"].as_i64().unwrap_or(u.id);
            if id != u.id && !u.admin { return Err("You can only edit your own profile".into()) }
            let tx = db.unchecked_transaction()?;
            if let Some(new) = a["username"].as_str().map(str::trim) {
                let old: String = db.query_row("SELECT name FROM users WHERE id=?", [id], |r| r.get(0))?;
                if new != old {
                    check_username(new)?;
                    db.execute("UPDATE users SET name=? WHERE id=?", params![new, id]).map_err(|_| "That username is already taken")?;
                }
            }
            describe(db, id, a)?;
            tx.commit()?;
        }
        "set_role" => {
            let id = int("id")?;
            if id == u.id { return Err("You cannot change your own role".into()) }
            db.execute("UPDATE users SET admin=? WHERE id=?", params![a["admin"].as_bool().ok_or("Missing admin")?, id])?;
        }
        "admin_user_limits" => {
            let id = int("id")?;
            let library_quota = a["library_quota"].as_i64().ok_or("Missing library quota")?;
            let stream_limit = a["stream_limit"].as_i64().ok_or("Missing stream limit")?;
            let storage_quota = a["storage_quota"].as_i64().ok_or("Missing storage quota")?;
            if id == u.id { return Err("You cannot change your own account limits".into()) }
            let is_admin: bool = db.query_row("SELECT admin FROM users WHERE id=?", [id], |r| r.get(0)).optional()?.ok_or("User not found")?;
            if is_admin && !u.admin { return Err("Only a built-in administrator can change administrator limits".into()) }
            if !(0..=1_000_000).contains(&library_quota) || !(0..=100).contains(&stream_limit) || storage_quota < 0 {
                return Err("Limits must be non-negative and within the supported range".into());
            }
            let changed = db.execute("UPDATE users SET library_quota=?,stream_limit=?,storage_quota=? WHERE id=?",
                params![library_quota, stream_limit, storage_quota, id])?;
            if changed == 0 { return Err("User not found".into()) }
        }
        "server_setting" => {
            let (key, value) = (text("key")?, text("value")?.trim());
            if key == "home_sections" { return Err("Use the homepage layout controls".into()) }
            let (_, usual, allowed) = SERVER.iter().find(|s| s.0 == key).ok_or("Unknown setting")?;
            if !allowed.is_empty() && !allowed.contains(&value) { return Err("That is not one of the choices".into()) }
            let value: String = if value.is_empty() { usual.to_string() } else { value.chars().take(40).collect() };
            db.execute("INSERT OR REPLACE INTO server VALUES(?,?)", params![key, value])?;
        }
        "reset_password" => {
            let (id, new) = (int("id")?, text("password")?);
            if id == u.id { return Err("Change your own password under Your profile".into()) }
            let is_admin: bool = db.query_row("SELECT admin FROM users WHERE id=?", [id], |r| r.get(0)).optional()?.ok_or("User not found")?;
            if is_admin && !u.admin { return Err("Only a built-in administrator can reset an administrator password".into()) }
            check_password(new)?;
            db.execute("UPDATE users SET hash=? WHERE id=?", params![password_auth::generate_hash(new), id])?;
            db.execute("DELETE FROM sessions WHERE user_id=?", [id])?;
        }
        "transcode_cancel" => { crate::transcode::cancel(int("id")?.max(0) as u64); }
        "transcode_clear" => { crate::transcode::clear(); }
        "transcode_forget" => { crate::transcode::forget_failures(); }
        "sign_out_others" => { db.execute("DELETE FROM sessions WHERE user_id<>?", [u.id])?; }
        "add_user" => {
            let admin = a["admin"].as_bool().unwrap_or(false);
            if admin && !u.admin { return Err("Only a built-in administrator can create another administrator".into()) }
            create(db, text("username")?, text("password")?, admin, a)?;
        }
        "remove_user" => {
            let id = int("id")?;
            if id == u.id { return Err("You cannot remove yourself".into()) }
            let is_admin: bool = db.query_row("SELECT admin FROM users WHERE id=?", [id], |r| r.get(0)).optional()?.ok_or("User not found")?;
            if is_admin && !u.admin { return Err("Only a built-in administrator can remove an administrator".into()) }
            lib::delete_user_uploads(db,id)?;
            crate::social::forget_user(db, id);
            db.execute("DELETE FROM entries WHERE playlist_id IN (SELECT id FROM playlists WHERE user_id=?)", [id])?;
            db.execute("DELETE FROM playlist_versions WHERE playlist_id IN (SELECT id FROM playlists WHERE user_id=?)", [id])?;
            db.execute("DELETE FROM playlist_collaborators WHERE playlist_id IN (SELECT id FROM playlists WHERE user_id=?) OR user_id=?", [id])?;
            db.execute("DELETE FROM follows WHERE follower_id=? OR user_id=?", params![id,id])?;
            db.execute("DELETE FROM notifications WHERE user_id=?", [id])?;
            db.execute("DELETE FROM listening_journal WHERE user_id=?", [id])?;
            for table in ["playlists", "sessions", "user_songs", "user_moods", "user_stations", "subs", "progress", "user_downloads"] {
                db.execute(&format!("DELETE FROM {table} WHERE user_id=?"), [id])?;
            }
            db.execute("DELETE FROM users WHERE id=?", [id])?;
            lib::prune(db)?;
        }
        "provider" => {
            if on {
                db.execute("INSERT OR REPLACE INTO providers(kind,name,config) VALUES(?,?,?)",
                    params![text("kind")?, text("provider")?, crate::secrets::seal(a["key"].as_str().unwrap_or("").trim())?])?;
                db.execute("DELETE FROM art_cache WHERE kind=''", [])?;
                db.execute("DELETE FROM artist_info WHERE bio=''", [])?;
            } else {
                db.execute("DELETE FROM providers WHERE kind=? AND name=?", [text("kind")?, text("provider")?])?;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn library_capacity(db: &Connection, u: &User, recording: i64) -> Res<()> {
    let quota = db.query_row("SELECT library_quota FROM users WHERE id=?", [u.id], |r| r.get::<_, i64>(0))?;
    if quota <= 0 { return Ok(()) }
    let existing = db.query_row("SELECT EXISTS(SELECT 1 FROM user_songs WHERE user_id=? AND recording_id=? AND in_library=1)",
        params![u.id, recording], |r| r.get::<_, bool>(0))?;
    if existing { return Ok(()) }
    let count = db.query_row("SELECT COUNT(*) FROM user_songs WHERE user_id=? AND in_library=1", [u.id], |r| r.get::<_, i64>(0))?;
    if count >= quota { return Err(format!("Your personal library limit is {quota} songs. Remove a song or ask an admin to raise it.").into()) }
    Ok(())
}

const PEOPLE: &str = "SELECT u.id, u.name AS username, IIF(u.display='', u.name, u.display) AS name, u.admin, \
    u.role_id, r.name AS role_name, u.gender, u.birthday, u.email, u.country, u.about, \
    u.library_quota,u.stream_limit,u.storage_quota FROM users u LEFT JOIN roles r ON r.id=u.role_id";

pub fn state(db: &Connection, u: &User) -> Res<Value> {
    let uid = u.id;
    let mut profile=lib::rows(db,&format!("{PEOPLE} WHERE u.id={uid}"))?.pop().ok_or("User not found")?;
    profile.insert("two_factor_enabled".into(),json!(u.two_factor_enabled));
    profile.insert("two_factor_setup_required".into(),json!(u.two_factor_setup_required));
    let role_permissions: Vec<String> = db.query_row(
        "SELECT r.permissions FROM users u JOIN roles r ON r.id=u.role_id WHERE u.id=?",
        [uid], |r| r.get::<_,String>(0)).optional()?
        .map(|encoded| serde_json::from_str(&encoded)).transpose()?.unwrap_or_default();
    profile.insert("permissions".into(),json!(role_permissions));
    profile.insert("downloads".into(),json!(lib::rows(db,&format!(
        "SELECT d.file_id,d.recording_id,d.bytes,d.downloaded_at,r.title,r.artist,r.album \
         FROM user_downloads d JOIN recordings r ON r.id=d.recording_id WHERE d.user_id={uid} ORDER BY d.downloaded_at DESC"))?));
    let (storage_quota,storage_used)=lib::user_storage(db,uid)?;
    profile.insert("storage_quota".into(),json!(storage_quota));
    profile.insert("storage_used".into(),json!(storage_used));
    profile.insert("uploads".into(),json!(lib::rows(db,&format!(
        "SELECT f.id,r.title,r.artist,r.album,f.bytes FROM files f JOIN recordings r ON r.id=f.recording_id WHERE f.owner_id={uid} ORDER BY r.title COLLATE NOCASE"))?));
    let mut mine = HashMap::new();
    for r in lib::rows(db, &format!("SELECT * FROM user_songs WHERE user_id={uid}"))? {
        mine.insert(r["recording_id"].as_i64().unwrap_or(0), r);
    }
    let mut moods: HashMap<i64, Vec<Value>> = HashMap::new();
    for r in lib::rows(db, &format!("SELECT * FROM user_moods WHERE user_id={uid}"))? {
        moods.entry(r["recording_id"].as_i64().unwrap_or(0)).or_default().push(r["mood"].clone());
    }
    let mut songs = lib::songs_for_user(db, uid)?;
    let kinds: HashMap<String, String> = db.prepare("SELECT 'remote:'||id, CASE WHEN kind='Add-on' THEN 'addon:'||user ELSE kind END FROM remotes")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for s in &mut songs {
        for v in s["versions"].as_array_mut().into_iter().flatten() {
            let folder = v["folder"].as_str().unwrap_or("");
            v["source"] = json!(match kinds.get(folder) {
                Some(k) if k == "WebDAV" => "WebDAV",
                Some(k) if k == "SMB share" => "Network share",
                Some(k) if k == "Bandcamp" => "Bandcamp",
                Some(k) if k == "Subsonic" => "Subsonic",
                Some(k) if k == "Jellyfin" => "Jellyfin",
                Some(k) if k.starts_with("addon:") => &k[6..],
                Some(_) => "Plex",
                None if folder.starts_with("archive.org:") => "Internet Archive",
                None => "your drive",
            });
        }
        let id = s["id"].as_i64().unwrap_or(0);
        for key in ["in_library", "favourite", "disliked", "plays", "pinned", "last_played"] {
            s[key] = mine.get(&id).and_then(|m| m.get(key)).cloned().unwrap_or(Value::Null);
        }
        if let (Some(list), Some(own)) = (s["moods"].as_array_mut(), moods.remove(&id)) { list.extend(own) }
        if !u.admin && !can(db,u,"library")? {
            for v in s["versions"].as_array_mut().into_iter().flatten() { v["path"] = json!(""); v["folder"] = json!(""); }
        }
    }
    let entries = lib::rows(db, "SELECT * FROM entries ORDER BY IFNULL(position,id), id")?;
    let playlists: Vec<Value> = lib::rows(db, &format!("SELECT id,name,IFNULL(description,'') description,IFNULL(folder,'') folder,IFNULL(is_public,0) is_public,IFNULL(share_code,'') share_code,smart_rules,IFNULL(updated,0) updated FROM playlists WHERE user_id={uid} ORDER BY folder COLLATE NOCASE, name COLLATE NOCASE"))?
        .into_iter().map(|mut p| {
            let pid=p["id"].as_i64().unwrap_or(0);
            let own: Vec<Value> = entries.iter().filter(|e| e["playlist_id"] == p["id"]).cloned().map(Value::Object).collect();
            let versions=lib::rows(db,&format!("SELECT id,saved FROM playlist_versions WHERE playlist_id={pid} ORDER BY saved DESC, id DESC LIMIT 20")).unwrap_or_default();
            let collaborators=lib::rows(db,&format!("SELECT c.user_id,c.role,IIF(u.display='',u.name,u.display) name FROM playlist_collaborators c JOIN users u ON u.id=c.user_id WHERE c.playlist_id={pid} ORDER BY name COLLATE NOCASE")).unwrap_or_default();
            p.insert("entries".into(), Value::Array(own));
            p.insert("versions".into(), Value::Array(versions.into_iter().map(Value::Object).collect()));
            p.insert("collaborators".into(), Value::Array(collaborators.into_iter().map(Value::Object).collect()));
            Value::Object(p)
        }).collect();
    let shared_playlists: Vec<Value> = lib::rows(db, &format!("SELECT p.id,p.name,IFNULL(p.description,'') description,IFNULL(p.folder,'') folder,IFNULL(p.share_code,'') share_code,u.name owner FROM playlists p JOIN users u ON u.id=p.user_id WHERE p.is_public=1 AND p.user_id<>{uid} ORDER BY p.updated DESC LIMIT 30")).unwrap_or_default().into_iter().map(Value::Object).collect();
    let notifications = lib::rows(db,&format!("SELECT id,kind,text,created,seen,link FROM notifications WHERE user_id={uid} ORDER BY created DESC LIMIT 50")).unwrap_or_default();
    let follows = lib::rows(db,&format!("SELECT f.user_id,IIF(u.display='',u.name,u.display) name FROM follows f JOIN users u ON u.id=f.user_id WHERE f.follower_id={uid} ORDER BY name COLLATE NOCASE")).unwrap_or_default();
    let journal = lib::rows(db,&format!("SELECT id,created,kind,ref_id,title,body FROM listening_journal WHERE user_id={uid} ORDER BY created DESC LIMIT 100")).unwrap_or_default();
    let profiles = lib::rows(db,&format!("SELECT id,IIF(display='',name,display) name,about,admin FROM users WHERE id<>{uid} ORDER BY name COLLATE NOCASE LIMIT 100")).unwrap_or_default();
    let library_admin = can(db,u,"library")?;
    let user_admin = can(db,u,"users")?;
    let items: Vec<_> = if library_admin { lib::rows(db, "SELECT folder FROM items")? } else { vec![] };
    Ok(json!({
        "user": profile,
        "layout": db.query_row("SELECT layout FROM users WHERE id=?", [uid], |r| r.get::<_, Option<String>>(0))?
            .and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_else(|| json!({})),
        "songs": songs, "playlists": playlists,
        "shared_playlists": shared_playlists, "notifications": notifications, "follows": follows,
        "journal": journal, "profiles": profiles,
        "stations": lib::rows(db, &format!("SELECT url,name,detail,logo FROM user_stations WHERE user_id={uid} ORDER BY name COLLATE NOCASE"))?,
        "server": settings(db)?,
        "providers": lib::rows(db, "SELECT kind,name FROM providers")?,
        "folders": if library_admin { lib::folders(db)? } else { vec![] },
        "items": items,
        "remotes": if library_admin { lib::rows(db, "SELECT id,kind,url,user FROM remotes")? } else { vec![] },
        "names": if library_admin { lib::rows(db, "SELECT source,name,type FROM names")? } else { vec![] },
        "users": if user_admin { lib::rows(db, &format!("{PEOPLE} ORDER BY u.id"))? } else { vec![] },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playback_db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(SCHEMA).unwrap();
        db
    }

    #[test]
    fn playback_owner_can_be_claimed_and_commands_are_routed_to_it() {
        let db = playback_db();
        let user = User { id: 7, admin: false, two_factor_enabled:false, two_factor_setup_required:false };
        let first = json!({"device":"phone_1","state":{"player":{"t":12}}});
        assert_eq!(sync_playback(&db, &user, &first).unwrap()["accepted"], true);

        let second = json!({"device":"laptop_2","state":{"player":{"t":20}}});
        assert_eq!(sync_playback(&db, &user, &second).unwrap()["accepted"], false);
        assert!(playback_command(&db, &user, &json!({
            "device":"laptop_2","command":"pause"
        })).is_err());

        let claim = json!({"device":"laptop_2","claim":true,"state":{"player":{"t":20}}});
        assert_eq!(sync_playback(&db, &user, &claim).unwrap()["device"], "laptop_2");
        let command = playback_command(&db, &user, &json!({
            "device":"laptop_2","command":"seek","value":33.5
        })).unwrap();
        assert_eq!(command["command"]["action"], "seek");
        assert_eq!(command["command"]["value"], 33.5);
    }

    #[test]
    fn playback_rejects_invalid_device_and_commands() {
        let db = playback_db();
        let user = User { id: 9, admin: false, two_factor_enabled:false, two_factor_setup_required:false };
        assert!(sync_playback(&db, &user, &json!({
            "device":"bad device","state":{}
        })).is_err());
        assert!(playback_command(&db, &user, &json!({
            "device":"missing","command":"execute"
        })).is_err());
    }

    #[test]
    fn personal_library_limit_blocks_only_new_additions() {
        let db = playback_db();
        db.execute("INSERT INTO users(id,name,hash,admin,library_quota) VALUES(7,'member','',0,1)", []).unwrap();
        db.execute("INSERT INTO user_songs(user_id,recording_id,in_library) VALUES(7,11,1)", []).unwrap();
        let user = User { id: 7, admin: false, two_factor_enabled:false, two_factor_setup_required:false };
        assert!(library_capacity(&db, &user, 11).is_ok());
        assert!(library_capacity(&db, &user, 12).unwrap_err().to_string().contains("limit is 1"));
        db.execute("UPDATE users SET library_quota=0 WHERE id=7", []).unwrap();
        assert!(library_capacity(&db, &user, 12).is_ok());
    }

    #[test]
    fn custom_roles_enforce_permissions_and_prevent_delegation_escalation() {
        let db=playback_db();
        db.execute("INSERT INTO users(id,name,hash,admin) VALUES(1,'owner','',1),(2,'manager','',0),(3,'member','',0)",[]).unwrap();
        let owner=User{id:1,admin:true,two_factor_enabled:false,two_factor_setup_required:false};
        let manager=User{id:2,admin:false,two_factor_enabled:false,two_factor_setup_required:false};
        let role_permissions=vec!["users".to_string()];
        save_role(&db,&owner,None,"User manager",&role_permissions).unwrap();
        let role_id=db.last_insert_rowid();
        assign_role(&db,&owner,2,Some(role_id)).unwrap();
        save_role(&db,&owner,None,"Security manager",&["security".to_string()]).unwrap();
        let security_role=db.last_insert_rowid();
        assign_role(&db,&owner,3,Some(security_role)).unwrap();
        assert!(can(&db,&manager,"users").unwrap());
        assert!(!can(&db,&manager,"security").unwrap());
        assert!(save_role(&db,&manager,None,"Escalation", &["security".to_string()]).is_err());
        assert!(assign_role(&db,&manager,3,None).is_err());
        assert!(assign_role(&db,&manager,2,None).is_err());
        assert!(save_role(&db,&manager,Some(security_role),"Weakened role",&[]).is_err());
        assert!(delete_role(&db,&manager,security_role).is_err());
        assert!(permission_for_action("set_role").is_none());
        assert_eq!(permission_for_action("admin_user_role"),Some("users"));
    }

    #[test]
    fn failed_login_lockout_blocks_correct_password_until_window_expires() {
        let db = playback_db();
        db.execute("INSERT INTO users(id,name,hash,admin) VALUES(1,'member',?1,0)",
            [password_auth::generate_hash("correct-password")]).unwrap();
        db.execute("INSERT INTO server(key,value) VALUES('login_lockout','on')", []).unwrap();
        for _ in 0..5 { assert!(sign_in(&db, "member", "wrong-password", "").is_err()); }
        assert!(sign_in(&db, "member", "correct-password", "").unwrap_err().to_string().contains("Too many failed"));
    }

    #[test]
    fn two_factor_setup_is_confirmed_and_then_required_at_sign_in() {
        let path=std::env::temp_dir().join(format!("crate-totp-test-{}.db",std::process::id()));
        let _=std::fs::remove_file(&path);
        let db=lib::open(&path).unwrap();
        crate::secrets::init(&db,&path).unwrap();
        db.execute("INSERT INTO users(id,name,hash,admin) VALUES(1,'member',?1,0)",
            [password_auth::generate_hash("correct-password")]).unwrap();
        let user=User{id:1,admin:false,two_factor_enabled:false,two_factor_setup_required:false};
        let unenrolled_token=sign_in(&db,"member","correct-password","").unwrap();
        db.execute("INSERT INTO server(key,value) VALUES('require_2fa','on')",[]).unwrap();
        assert!(current(&db,&unenrolled_token).unwrap().unwrap().two_factor_setup_required);
        let setup=begin_two_factor(&db,&user,"correct-password").unwrap();
        assert!(setup["uri"].as_str().unwrap().starts_with("otpauth://totp/Tessera%3Amember?"));
        let code=crate::totp::code(setup["secret"].as_str().unwrap()).unwrap();
        assert!(confirm_two_factor(&db,&user,"000000").is_err());
        confirm_two_factor(&db,&user,&code).unwrap();
        assert!(sign_in(&db,"member","correct-password","").is_err());
        let token=sign_in(&db,"member","correct-password",&crate::totp::code(setup["secret"].as_str().unwrap()).unwrap()).unwrap();
        let signed_in=current(&db,&token).unwrap().unwrap();
        assert!(signed_in.two_factor_enabled);
        assert!(!signed_in.two_factor_setup_required);
        drop(db);
        let _=std::fs::remove_file(&path);
        let _=std::fs::remove_file(path.with_extension("db-wal"));
        let _=std::fs::remove_file(path.with_extension("db-shm"));
        let _=std::fs::remove_file(path.with_extension("db.key"));
    }
}

pub const TOKEN_PREFIX: &str = "tsr_";

fn token_hash(token: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }

pub fn api_enabled(db: &Connection) -> bool { setting(db, "api_enabled").map(|v| v != "off").unwrap_or(true) }

pub fn token_create(db: &Connection, user: i64, name: &str, scope: &str, days: i64) -> Res<Value> {
    let name: String = name.trim().chars().take(60).collect();
    if name.is_empty() { return Err("Give the token a name, such as the app it is for".into()) }
    if !["full", "read"].contains(&scope) { return Err("A token can be full or read-only".into()) }
    if !(0..=3650).contains(&days) { return Err("Choose between 0 (never expires) and 3650 days".into()) }
    let held: i64 = db.query_row("SELECT COUNT(*) FROM api_tokens WHERE user_id=?", [user], |r| r.get(0))?;
    if held >= 25 { return Err("You have 25 tokens already. Remove one you no longer use first".into()) }
    let secret = format!("{TOKEN_PREFIX}{}", token()?);
    let expires = if days == 0 { 0 } else { now() + days * 86400 };
    db.execute("INSERT INTO api_tokens(user_id,name,hash,scope,created,expires) VALUES(?,?,?,?,?,?)",
        params![user, name, token_hash(&secret), scope, now(), expires])?;
    Ok(json!({ "id": db.last_insert_rowid(), "token": secret, "name": name, "scope": scope, "expires": expires }))
}

pub fn token_list(db: &Connection, user: i64) -> Res<Value> {
    let mut stmt = db.prepare("SELECT id,name,scope,created,expires,last_used,last_ip FROM api_tokens WHERE user_id=? ORDER BY id DESC")?;
    let rows = stmt.query_map([user], |r| Ok(json!({
        "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "scope": r.get::<_, String>(2)?, "created": r.get::<_, i64>(3)?,
        "expires": r.get::<_, i64>(4)?, "last_used": r.get::<_, i64>(5)?, "last_ip": r.get::<_, String>(6)? })))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({ "tokens": rows }))
}

pub fn token_revoke(db: &Connection, user: i64, id: i64) -> Res<()> {
    if db.execute("DELETE FROM api_tokens WHERE id=? AND user_id=?", params![id, user])? == 0 { return Err("Token not found".into()) }
    Ok(())
}

pub fn token_revoke_secret(db: &Connection, secret: &str) -> Res<()> {
    db.execute("DELETE FROM api_tokens WHERE hash=?", [token_hash(secret)])?;
    Ok(())
}

pub fn token_revoke_all(db: &Connection, user: i64) -> Res<i64> {
    Ok(db.execute("DELETE FROM api_tokens WHERE user_id=?", [user])? as i64)
}

pub fn token_user(db: &Connection, secret: &str, ip: &str) -> Res<Option<(User, String)>> {
    if !secret.starts_with(TOKEN_PREFIX) { return Ok(None) }
    let found = db.query_row("SELECT t.id,t.scope,t.expires,t.last_used,u.id,u.admin,u.totp_enabled FROM api_tokens t JOIN users u ON u.id=t.user_id WHERE t.hash=?",
        [token_hash(secret)], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?,
            r.get::<_, i64>(4)?, r.get::<_, bool>(5)?, r.get::<_, bool>(6)?))).optional()?;
    let Some((id, scope, expires, last_used, user, admin, two)) = found else { return Ok(None) };
    let t = now();
    if expires != 0 && expires < t { return Ok(None) }
    if t - last_used >= 60 { let _ = db.execute("UPDATE api_tokens SET last_used=?,last_ip=? WHERE id=?", params![t, ip, id]); }
    let required = setting(db, "require_2fa")? == "on";
    Ok(Some((User { id: user, admin, two_factor_enabled: two, two_factor_setup_required: required && !two }, scope)))
}

pub fn app_login(db: &Connection, username: &str, password: &str, code: &str, name: &str, scope: &str, days: i64) -> Res<Value> {
    let session_token = sign_in(db, username, password, code)?;
    let id: i64 = db.query_row("SELECT user_id FROM sessions WHERE token=?", [&session_token], |r| r.get(0))?;
    db.execute("DELETE FROM sessions WHERE token=?", [&session_token])?;
    token_create(db, id, if name.trim().is_empty() { "App" } else { name }, scope, days)
}

#[cfg(test)]
mod token_tests {
    use super::*;
    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(SCHEMA).unwrap();
        c.execute("INSERT INTO users(name,hash,admin) VALUES('alex','x',1)", []).unwrap();
        c
    }
    #[test]
    fn tokens_are_shown_once_and_found_by_hash() {
        let c = db();
        let id = 1i64;
        let made = token_create(&c, id, "Phone", "full", 0).unwrap();
        let secret = made["token"].as_str().unwrap().to_string();
        assert!(secret.starts_with("tsr_"));
        let stored: String = c.query_row("SELECT hash FROM api_tokens", [], |r| r.get(0)).unwrap();
        assert_ne!(stored, secret);
        let (u, scope) = token_user(&c, &secret, "127.0.0.1").unwrap().unwrap();
        assert_eq!((u.id, scope.as_str()), (id, "full"));
        assert!(token_user(&c, "tsr_nope", "").unwrap().is_none());
        assert!(token_user(&c, "not-a-token", "").unwrap().is_none());
        token_revoke(&c, id, made["id"].as_i64().unwrap()).unwrap();
        assert!(token_user(&c, &secret, "").unwrap().is_none());
    }
    #[test]
    fn expired_tokens_and_bad_requests_are_refused() {
        let c = db();
        let id = 1i64;
        assert!(token_create(&c, id, "  ", "full", 0).is_err());
        assert!(token_create(&c, id, "x", "admin", 0).is_err());
        assert!(token_create(&c, id, "x", "full", 99999).is_err());
        let made = token_create(&c, id, "Old", "read", 1).unwrap();
        c.execute("UPDATE api_tokens SET expires=1", []).unwrap();
        assert!(token_user(&c, made["token"].as_str().unwrap(), "").unwrap().is_none());
    }
}
