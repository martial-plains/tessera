use crate::library::Res;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{sync::{LazyLock, Mutex}, time::{Duration, Instant}};

struct Bridge { host: String, key: String, lights: Vec<String> }
static LAST: LazyLock<Mutex<Option<Instant>>> = LazyLock::new(Default::default);

fn base(host: &str) -> String { std::env::var("CRATE_HUE_URL").unwrap_or_else(|_| format!("http://{host}")) }
fn agent() -> ureq::Agent { ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).redirects(0).build() }

fn clean_host(h: &str) -> Res<String> {
    let h = h.trim().trim_start_matches("http://").trim_end_matches('/');
    if h.is_empty() || h.len() > 80 || !h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':')) { return Err("Enter the bridge's address, such as 192.168.1.20".into()) }
    Ok(h.to_string())
}

fn saved(db: &Connection) -> Option<Bridge> {
    let sealed: Option<String> = db.query_row("SELECT config FROM providers WHERE kind='plugin' AND name='Hue lights'", [], |r| r.get(0)).optional().ok().flatten();
    let v: Value = serde_json::from_str(&crate::secrets::reveal(&sealed?)).ok()?;
    Some(Bridge { host: v["host"].as_str()?.to_string(), key: v["key"].as_str()?.to_string(),
        lights: v["lights"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect() })
}

fn put(db: &Connection, b: &Bridge) -> Res<()> {
    db.execute("INSERT OR REPLACE INTO providers(kind,name,config) VALUES('plugin','Hue lights',?)",
        [crate::secrets::seal(&json!({ "host": b.host, "key": b.key, "lights": b.lights }).to_string())?])?;
    Ok(())
}

fn error_of(v: &Value) -> Option<String> {
    v.as_array()?.iter().find_map(|x| x["error"]["description"].as_str().map(String::from))
}

pub fn pair(args: &Value) -> Res<Value> {
    let host = clean_host(args["host"].as_str().unwrap_or(""))?;
    let answer: Value = agent().post(&format!("{}/api", base(&host))).send_json(json!({ "devicetype": "tessera#server" }))
        .map_err(|_| "Could not reach the bridge. Check its address")?.into_json()?;
    if let Some(key) = answer.as_array().and_then(|a| a.iter().find_map(|x| x["success"]["username"].as_str())) { return Ok(json!({ "key": key })) }
    Err(if error_of(&answer).is_some_and(|e| e.contains("link button")) { "Press the round button on the bridge, then try again".to_string() } else { "The bridge did not give a key".to_string() }.into())
}

fn all_lights(b: &Bridge) -> Res<Vec<(String, String)>> {
    let v: Value = agent().get(&format!("{}/api/{}/lights", base(&b.host), b.key)).call().map_err(|_| "Could not reach the bridge")?.into_json()?;
    if let Some(e) = error_of(&v) { return Err(e.into()) }
    let mut out: Vec<(String, String)> = v.as_object().into_iter().flatten().filter(|(_, l)| l["state"]["xy"].is_array())
        .map(|(id, l)| (id.clone(), l["name"].as_str().unwrap_or(id).to_string())).collect();
    out.sort_by_key(|(id, _)| id.parse::<u32>().unwrap_or(u32::MAX));
    Ok(out)
}

pub fn save(db: &Connection, args: &Value) -> Res<Value> {
    let host = clean_host(args["host"].as_str().unwrap_or(""))?;
    let old = saved(db);
    let mut key = args["key"].as_str().unwrap_or("").trim().to_string();
    if key.is_empty() { key = old.as_ref().filter(|o| o.host == host).map(|o| o.key.clone()).ok_or("Pair with the bridge first")? }
    if !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || key.len() > 80 { return Err("That key does not look right".into()) }
    let keep = old.filter(|o| o.host == host).map(|o| o.lights).unwrap_or_default();
    let b = Bridge { host, key, lights: keep };
    let found = all_lights(&b).map_err(|e| format!("The bridge did not accept that: {e}"))?;
    put(db, &b)?;
    Ok(json!({ "lights": found.len() }))
}

pub fn remove(db: &Connection) -> Res<()> { db.execute("DELETE FROM providers WHERE kind='plugin' AND name='Hue lights'", [])?; Ok(()) }

pub fn info(db: &Connection) -> Res<Value> {
    let Some(b) = saved(db) else { return Ok(json!({ "connected": false })) };
    let lights: Vec<Value> = all_lights(&b)?.into_iter().map(|(id, name)| json!({ "id": id, "name": name, "on": b.lights.contains(&id) })).collect();
    Ok(json!({ "connected": true, "host": b.host, "lights": lights }))
}

pub fn choose(db: &Connection, args: &Value) -> Res<Value> {
    let mut b = saved(db).ok_or("Pair with the bridge first")?;
    let known = all_lights(&b)?;
    let wanted: Vec<String> = args["lights"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    b.lights = known.into_iter().map(|(id, _)| id).filter(|id| wanted.contains(id)).collect();
    put(db, &b)?;
    info(db)
}

pub fn enabled(db: &Connection) -> bool { saved(db).is_some_and(|b| !b.lights.is_empty()) }

fn xy(rgb: [f64; 3]) -> (f64, f64, u8) {
    let lin = |c: f64| { let c = c / 255.0; if c > 0.04045 { ((c + 0.055) / 1.055).powf(2.4) } else { c / 12.92 } };
    let (r, g, b) = (lin(rgb[0]), lin(rgb[1]), lin(rgb[2]));
    let (x, y, z) = (r * 0.664511 + g * 0.154324 + b * 0.162028, r * 0.283881 + g * 0.668433 + b * 0.047685, r * 0.000088 + g * 0.072310 + b * 0.986039);
    let sum = x + y + z;
    let (cx, cy) = if sum <= 0.0 { (0.3127, 0.3290) } else { (x / sum, y / sum) };
    let bri = (y.sqrt() * 254.0).clamp(30.0, 254.0) as u8;
    ((cx * 10000.0).round() / 10000.0, (cy * 10000.0).round() / 10000.0, bri)
}

pub fn colour(db: &Connection, args: &Value) -> Res<Value> {
    let Some(b) = saved(db).filter(|b| !b.lights.is_empty()) else { return Ok(json!({ "sent": 0 })) };
    let rgb: Vec<f64> = args["rgb"].as_array().into_iter().flatten().filter_map(|x| x.as_f64()).collect();
    if rgb.len() != 3 || rgb.iter().any(|c| !(0.0..=255.0).contains(c)) { return Err("Give the colour as three numbers from 0 to 255".into()) }
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) { return Ok(json!({ "sent": 0 })) }
        *last = Some(Instant::now());
    }
    let (x, y, bri) = xy([rgb[0], rgb[1], rgb[2]]);
    let mut sent = 0;
    for id in &b.lights {
        let body = json!({ "on": true, "xy": [x, y], "bri": bri, "transitiontime": 20 });
        if agent().put(&format!("{}/api/{}/lights/{id}/state", base(&b.host), b.key)).send_json(body).is_ok() { sent += 1 }
    }
    Ok(json!({ "sent": sent }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn red_is_red_and_hosts_are_checked() {
        let (x, y, _) = xy([255.0, 0.0, 0.0]);
        assert!(x > 0.6 && y < 0.36);
        assert!(clean_host("192.168.1.20").is_ok());
        for bad in ["", "a b", "x/../y", "host;rm"] { assert!(clean_host(bad).is_err(), "{bad}") }
    }
}
