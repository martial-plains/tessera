use crate::library::Res;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{collections::HashMap, net::UdpSocket, sync::{LazyLock, Mutex}, time::{Duration, Instant}};

struct Home { url: String, token: String, reach: String }

fn home(db: &Connection) -> Res<Home> {
    let saved: Option<String> = db.query_row("SELECT config FROM providers WHERE kind='player' AND name='Home Assistant'", [], |r| r.get(0)).optional()?;
    let saved = crate::secrets::reveal(&saved.ok_or("Add Home Assistant under player providers first")?);
    let v: Value = serde_json::from_str(&saved).map_err(|_| "Enter the Home Assistant token again in Settings")?;
    let text = |k: &str| v[k].as_str().unwrap_or("").trim().trim_end_matches('/').to_string();
    Ok(Home { url: text("url"), token: text("token"), reach: text("reach") })
}

fn from_form(db: &Connection, a: &Value) -> Res<Home> {
    let text = |k: &str| a[k].as_str().unwrap_or("").trim().trim_end_matches('/').to_string();
    let (url, mut token) = (text("url"), text("token"));
    if !crate::radio::web_link(&url) { return Err("Enter an address starting with http".into()) }
    if token.is_empty() {
        let old = home(db).map_err(|_| "Enter the access token")?;
        if old.url != url { return Err("Enter the token again for the new address".into()) }
        token = old.token;
    }
    Ok(Home { url, token, reach: text("reach") })
}

pub fn save(db: &Connection, a: &Value) -> Res<()> {
    let h = from_form(db, a)?;
    db.execute("INSERT OR REPLACE INTO providers(kind,name,config) VALUES('player','Home Assistant',?)",
        [crate::secrets::seal(&json!({ "url": h.url, "token": h.token, "reach": h.reach }).to_string())?])?;
    Ok(())
}

pub fn settings(db: &Connection) -> Res<Value> {
    let h = home(db)?;
    Ok(json!({ "url": h.url, "reach": h.reach }))
}

pub fn test(db: &Connection, a: &Value) -> Res<Value> {
    let states = from_form(db, a)?.get("/api/states")?;
    let found = states.as_array().into_iter().flatten().filter(|s| s["entity_id"].as_str().is_some_and(|e| e.starts_with("media_player.")) && s["state"] != "unavailable").count();
    Ok(json!({ "speakers": found }))
}

impl Home {
    fn request(&self, method: &str, path: &str) -> ureq::Request {
        ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).redirects(0).build()
            .request(method, &format!("{}{path}", self.url)).set("Authorization", &format!("Bearer {}", self.token))
    }
    fn get(&self, path: &str) -> Res<Value> {
        Ok(self.request("GET", path).call().map_err(explain)?.into_json()?)
    }
    fn service(&self, name: &str, data: Value) -> Res<()> {
        self.request("POST", &format!("/api/services/media_player/{name}")).send_json(data).map_err(explain)?;
        Ok(())
    }
}

fn explain(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(401, _) => "Home Assistant refused the token".into(),
        ureq::Error::Status(code, _) => format!("Home Assistant answered with error {code}"),
        _ => "Could not reach Home Assistant".into(),
    }
}

fn entity(value: &Value) -> Res<&str> {
    value.as_str().filter(|e| e.starts_with("media_player.") && e.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .ok_or_else(|| "Pick a speaker".into())
}

pub fn players(db: &Connection) -> Res<Value> {
    let mut list: Vec<Value> = match home(db) { Ok(h) => ha_players(&h)?, Err(_) => Vec::new() };
    if dlna_on(db) { list.extend(crate::dlna::listing()) }
    if cast_on(db) { list.extend(crate::chromecast::listing()) }
    Ok(json!({ "players": list }))
}

fn ha_players(h: &Home) -> Res<Vec<Value>> {
    let states = h.get("/api/states")?;
    let mut list: Vec<Value> = states.as_array().into_iter().flatten().filter_map(|s| {
        let id = s["entity_id"].as_str().filter(|e| e.starts_with("media_player."))?;
        if s["state"] == "unavailable" { return None }
        let a = &s["attributes"];
        Some(json!({ "entity": id, "name": a["friendly_name"].as_str().unwrap_or(id),
            "music_assistant": a["app_id"] == "music_assistant" || !a["mass_player_type"].is_null() }))
    }).collect();
    list.sort_by_key(|p| (p["music_assistant"] != true, p["name"].as_str().unwrap_or("").to_lowercase()));
    Ok(list)
}

fn direct(args: &Value) -> Option<&str> { args["entity"].as_str().filter(|e| e.starts_with("dlna:") || e.starts_with("cast:")) }

pub fn cast_on(db: &Connection) -> bool {
    let saved: Option<String> = db.query_row("SELECT config FROM providers WHERE kind='player' AND name='Chromecast'", [], |r| r.get(0)).optional().ok().flatten();
    match saved { Some(c) => { crate::chromecast::set_addresses(&crate::secrets::reveal(&c)); true } None => false }
}

pub fn dlna_on(db: &Connection) -> bool {
    db.query_row("SELECT 1 FROM providers WHERE kind='player' AND name='DLNA'", [], |_| Ok(())).is_ok()
}
fn need(db: &Connection, id: &str) -> Res<()> {
    let on = if id.starts_with("cast:") { cast_on(db) } else { dlna_on(db) };
    if on { Ok(()) } else { Err(format!("Add {} under Players first", if id.starts_with("cast:") { "Chromecast" } else { "DLNA" }).into()) }
}
fn route<T>(id: &str, dlna: impl FnOnce(&str) -> Res<T>, cast: impl FnOnce(&str) -> Res<T>) -> Res<T> { if id.starts_with("cast:") { cast(id) } else { dlna(id) } }

pub fn status(db: &Connection, args: &Value) -> Res<Value> {
    if let Some(id) = direct(args) { need(db, id)?; return route(id, crate::dlna::status, crate::chromecast::status) }
    let s = home(db)?.get(&format!("/api/states/{}", entity(&args["entity"])?))?;
    let a = &s["attributes"];
    Ok(json!({ "state": s["state"], "position": a["media_position"], "updated": a["media_position_updated_at"],
               "volume": a["volume_level"] }))
}

pub fn control(db: &Connection, args: &Value) -> Res<Value> {
    if let Some(id) = direct(args) {
        need(db, id)?;
        let (action, value) = (args["action"].as_str().unwrap_or(""), args["value"].as_f64().unwrap_or(0.0));
        return route(id, |i| crate::dlna::control(i, action, value), |i| crate::chromecast::control(i, action, value));
    }
    let (home, id) = (home(db)?, entity(&args["entity"])?);
    let number = args["value"].as_f64().unwrap_or(0.0);
    match args["action"].as_str().unwrap_or("") {
        "play" => home.service("media_play", json!({ "entity_id": id }))?,
        "pause" => home.service("media_pause", json!({ "entity_id": id }))?,
        "stop" => home.service("media_stop", json!({ "entity_id": id }))?,
        "seek" => home.service("media_seek", json!({ "entity_id": id, "seek_position": number.max(0.0) }))?,
        "volume" => home.service("volume_set", json!({ "entity_id": id, "volume_level": number.clamp(0.0, 1.0) }))?,
        _ => return Err("Unknown speaker action".into()),
    }
    Ok(json!({}))
}

type Links = HashMap<String, (String, Instant)>;
static LINKS: LazyLock<Mutex<Links>> = LazyLock::new(Default::default);
const LIFE: Duration = Duration::from_secs(12 * 3600);

pub fn linked(token: &str) -> Option<String> {
    let links = LINKS.lock().unwrap_or_else(|e| e.into_inner());
    links.get(token).filter(|(_, made)| made.elapsed() < LIFE).map(|(src, _)| src.clone())
}

fn link(src: &str) -> Res<String> {
    let mut bytes = [0u8; 24];
    getrandom::getrandom(&mut bytes).map_err(|e| e.to_string())?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let mut links = LINKS.lock().unwrap_or_else(|e| e.into_inner());
    links.retain(|_, (_, made)| made.elapsed() < LIFE);
    links.insert(token.clone(), (src.to_string(), Instant::now()));
    Ok(token)
}

fn own_address(home_url: &str, port: u16) -> Res<String> {
    let rest = home_url.split("://").nth(1).unwrap_or(home_url).split('/').next().unwrap_or("");
    let target = if rest.contains(':') { rest.to_string() } else { format!("{rest}:8123") };
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.connect(target).map_err(|_| "Could not find this computer's network address")?;
    Ok(format!("http://{}:{port}", socket.local_addr()?.ip()))
}

pub fn play(db: &Connection, args: &Value, port: u16, lan: bool) -> Res<Value> {
    let dlna = direct(args).map(str::to_string);
    if let Some(d) = &dlna { need(db, d)? }
    let (home, id) = if dlna.is_some() { (None, "") } else { (Some(home(db)?), entity(&args["entity"])?) };
    let src = args["src"].as_str().unwrap_or("");
    let local = src.strip_prefix("/audio/").is_some_and(|n| n.parse::<i64>().is_ok())
        || src.strip_prefix("/ambient/").is_some_and(|n| n.chars().all(|c| c.is_ascii_lowercase() || c == '.'));
    let url = if local {
        if !lan { return Err("Speakers cannot reach Tessera yet. Start it with CRATE_PASSWORD set (see the README).".into()) }
        let base = match (&home, &dlna) {
            (Some(h), _) if !h.reach.is_empty() => h.reach.clone(),
            (Some(h), _) => own_address(&h.url, port)?,
            (None, Some(d)) if d.starts_with("cast:") => own_address(&crate::chromecast::find(d)?.ip.to_string(), port)?,
            (None, Some(d)) => own_address(&crate::dlna::find(d)?.host, port)?,
            _ => return Err("Pick a speaker".into()),
        };
        let extension = args["format"].as_str().unwrap_or("mp3").chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
        format!("{base}/cast/{}/track.{extension}", link(src)?)
    } else if crate::radio::web_link(src) {
        src.to_string()
    } else {
        return Err("That cannot be sent to a speaker".into());
    };
    let title = args["title"].as_str().unwrap_or("Tessera");
    if let Some(d) = dlna {
        let mime = match url.rsplit('.').next().unwrap_or("") { "flac" => "audio/flac", "wav" => "audio/wav", "ogg" | "opus" => "audio/ogg", "m4a" | "aac" => "audio/mp4", _ => "audio/mpeg" };
        return route(&d, |i| crate::dlna::play(i, &url, title, mime), |i| crate::chromecast::play(i, &url, title, mime));
    }
    home.ok_or("Pick a speaker")?.service("play_media", json!({ "entity_id": id, "media_content_id": url, "media_content_type": "music",
        "extra": { "title": title } }))?;
    Ok(json!({}))
}
