use crate::library::Res;
use serde_json::{json, Value};
use std::{collections::HashMap, net::UdpSocket, sync::{LazyLock, Mutex}, time::{Duration, Instant}};

struct Ticket { url: String, user: String, secret: String, made: Instant }
static TICKETS: LazyLock<Mutex<HashMap<String, Ticket>>> = LazyLock::new(Default::default);
static PINS: LazyLock<Mutex<HashMap<String, (String, String, Instant)>>> = LazyLock::new(Default::default);
static PLEX_FOUND: LazyLock<Mutex<HashMap<String, (String, Vec<(String, Vec<String>, String)>, Instant)>>> = LazyLock::new(Default::default);

fn agent(redirects: u32) -> ureq::Agent { ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).redirects(redirects).build() }

fn random_name() -> String {
    let mut bytes = [0u8; 18];
    getrandom::getrandom(&mut bytes).ok();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn issue(url: &str, user: &str, secret: &str) -> String {
    let mut all = TICKETS.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|_, t| t.made.elapsed() < Duration::from_secs(900));
    let name = random_name();
    all.insert(name.clone(), Ticket { url: url.into(), user: user.into(), secret: secret.into(), made: Instant::now() });
    name
}

pub fn redeem(name: &str) -> Option<(String, String, String)> {
    let all = TICKETS.lock().unwrap_or_else(|e| e.into_inner());
    let t = all.get(name)?;
    (t.made.elapsed() < Duration::from_secs(900)).then(|| (t.url.clone(), t.user.clone(), t.secret.clone()))
}

pub fn tidy_address(text: &str) -> String {
    let mut t = text.trim().to_string();
    if !t.contains("://") && !t.is_empty() { t = format!("http://{t}") }
    for cut in ["/web", "/#", "?", "/index.html"] { if let Some(i) = t.find(cut).filter(|i| *i > t.find("://").map_or(0, |s| s + 3)) { t.truncate(i) } }
    t.trim_end_matches('/').to_string()
}

fn why(e: ureq::Error, what: &str) -> String {
    match e {
        ureq::Error::Status(401 | 403, _) => format!("{what} refused the sign-in"),
        ureq::Error::Status(404, _) => format!("{what} is not at that address. Check the address and port"),
        ureq::Error::Status(code, _) => format!("{what} answered with error {code}"),
        ureq::Error::Transport(t) => match t.kind() {
            ureq::ErrorKind::Dns => "That address could not be found. Check the spelling".into(),
            ureq::ErrorKind::ConnectionFailed => "Nothing is listening at that address. Check the port and that the server is running".into(),
            ureq::ErrorKind::Io => "The connection was cut off. If the server uses https, start the address with https://".into(),
            _ => "Could not reach that address".into(),
        },
    }
}

fn jf_auth() -> String { "MediaBrowser Client=\"Tessera\", Device=\"Tessera\", DeviceId=\"tessera-server\", Version=\"0.4\"".into() }

pub fn jellyfin_probe(address: &str) -> Res<(String, String)> {
    let start = tidy_address(address);
    if start.is_empty() { return Err("Enter the Jellyfin address, such as 192.168.1.10:8096".into()) }
    let response = match agent(4).get(&format!("{start}/System/Info/Public")).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(404 | 405, _)) => return Ok((start, "Jellyfin".into())),
        Err(e) => return Err(why(e, "Jellyfin").into()),
    };
    let landed = response.get_url().to_string();
    let info: Value = response.into_json().map_err(|_| "That address answered, but it does not look like Jellyfin")?;
    if info["ServerName"].is_null() && info["Id"].is_null() { return Err("That address answered, but it does not look like Jellyfin".into()) }
    let base = landed.strip_suffix("/System/Info/Public").unwrap_or(&start).trim_end_matches('/').to_string();
    Ok((base, info["ServerName"].as_str().unwrap_or("Jellyfin").to_string()))
}

fn discovery_target() -> String { std::env::var("CRATE_JF_DISCOVERY_ADDR").unwrap_or_else(|_| "255.255.255.255:7359".into()) }

pub fn jellyfin_find() -> Vec<Value> {
    let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else { return Vec::new() };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(300)));
    if socket.send_to(b"who is JellyfinServer?", discovery_target()).is_err() { return Vec::new() }
    let (start, mut out, mut buf) = (Instant::now(), Vec::<Value>::new(), [0u8; 2048]);
    while start.elapsed() < Duration::from_millis(1500) {
        let Ok((n, _)) = socket.recv_from(&mut buf) else { continue };
        let Ok(v) = serde_json::from_slice::<Value>(&buf[..n]) else { continue };
        let (Some(addr), name) = (v["Address"].as_str(), v["Name"].as_str().unwrap_or("Jellyfin")) else { continue };
        if (addr.starts_with("http://") || addr.starts_with("https://")) && !out.iter().any(|o| o["url"] == addr) { out.push(json!({ "url": addr, "name": name })) }
    }
    out
}

pub fn quick_start(address: &str) -> Res<Value> {
    let (base, _) = jellyfin_probe(address)?;
    let r: Value = agent(0).post(&format!("{base}/QuickConnect/Initiate")).set("Authorization", &jf_auth()).set("X-Emby-Authorization", &jf_auth())
        .call().map_err(|e| match e { ureq::Error::Status(401 | 403 | 404, _) => "Quick Connect is switched off on that server. An admin can turn it on in the Jellyfin dashboard, under General".to_string(), other => why(other, "Jellyfin") })?
        .into_json().map_err(|_| "Jellyfin gave no code")?;
    let (code, secret) = (r["Code"].as_str().ok_or("Jellyfin gave no code")?, r["Secret"].as_str().ok_or("Jellyfin gave no code")?);
    PINS.lock().unwrap_or_else(|e| e.into_inner()).insert(code.to_string(), (base.clone(), secret.to_string(), Instant::now()));
    Ok(json!({ "code": code, "url": base }))
}

pub fn quick_check(code: &str) -> Res<Value> {
    let (base, secret) = {
        let mut pins = PINS.lock().unwrap_or_else(|e| e.into_inner());
        pins.retain(|_, p| p.2.elapsed() < Duration::from_secs(600));
        let p = pins.get(code).ok_or("That code has expired. Start again")?;
        (p.0.clone(), p.1.clone())
    };
    let state: Value = agent(0).get(&format!("{base}/QuickConnect/Connect")).query("secret", &secret).set("Authorization", &jf_auth()).call().map_err(|e| why(e, "Jellyfin"))?.into_json()?;
    if state["Authenticated"] != true { return Ok(json!({ "done": false })) }
    let signed: Value = agent(0).post(&format!("{base}/Users/AuthenticateWithQuickConnect")).set("Authorization", &jf_auth()).set("X-Emby-Authorization", &jf_auth())
        .send_json(json!({ "Secret": secret })).map_err(|e| why(e, "Jellyfin"))?.into_json()?;
    let token = signed["AccessToken"].as_str().ok_or("Jellyfin gave no session")?;
    PINS.lock().unwrap_or_else(|e| e.into_inner()).remove(code);
    Ok(json!({ "done": true, "ticket": issue(&base, "", token), "who": signed["User"]["Name"] }))
}

fn plex_tv() -> String { std::env::var("CRATE_PLEX_TV_URL").unwrap_or_else(|_| "https://plex.tv".into()) }

fn plex_headers(r: ureq::Request, client: &str) -> ureq::Request {
    r.set("Accept", "application/json").set("X-Plex-Product", "Tessera").set("X-Plex-Client-Identifier", client)
        .set("X-Plex-Device-Name", "Tessera").set("X-Plex-Version", "0.4")
}

pub fn plex_start(client: &str) -> Res<Value> {
    let pin: Value = plex_headers(agent(0).post(&format!("{}/api/v2/pins", plex_tv())).query("strong", "true"), client).call()
        .map_err(|e| match e { ureq::Error::Transport(_) => "Could not reach plex.tv from this server".to_string(), other => why(other, "plex.tv") })?.into_json()?;
    let (id, code) = (pin["id"].as_i64().ok_or("plex.tv gave no code")?, pin["code"].as_str().ok_or("plex.tv gave no code")?);
    let key = id.to_string();
    PINS.lock().unwrap_or_else(|e| e.into_inner()).insert(key.clone(), (code.to_string(), client.to_string(), Instant::now()));
    let link = format!("https://app.plex.tv/auth#?clientID={client}&code={code}&context%5Bdevice%5D%5Bproduct%5D=Tessera");
    Ok(json!({ "id": key, "link": link }))
}

fn plex_servers(token: &str, client: &str) -> Res<Vec<(String, Vec<String>, String)>> {
    let list: Value = plex_headers(agent(0).get(&format!("{}/api/v2/resources", plex_tv())).query("includeHttps", "1").query("includeRelay", "1"), client)
        .set("X-Plex-Token", token).call().map_err(|e| why(e, "plex.tv"))?.into_json()?;
    let mut out = Vec::new();
    for r in list.as_array().into_iter().flatten() {
        if !r["provides"].as_str().unwrap_or("").split(',').any(|p| p == "server") { continue }
        let mut conns: Vec<&Value> = r["connections"].as_array().into_iter().flatten().filter(|c| c["uri"].as_str().is_some_and(|u| u.starts_with("http"))).collect();
        conns.sort_by_key(|c| (c["relay"] == true, c["local"] != true));
        let uris: Vec<String> = conns.iter().filter_map(|c| c["uri"].as_str().map(String::from)).collect();
        if uris.is_empty() { continue }
        out.push((r["name"].as_str().unwrap_or("Plex").to_string(), uris, r["accessToken"].as_str().unwrap_or(token).to_string()));
    }
    Ok(out)
}

pub fn plex_check(id: &str) -> Res<Value> {
    let (code, client) = {
        let pins = PINS.lock().unwrap_or_else(|e| e.into_inner());
        let p = pins.get(id).ok_or("That sign-in has expired. Start again")?;
        if p.2.elapsed() > Duration::from_secs(900) { return Err("That sign-in has expired. Start again".into()) }
        (p.0.clone(), p.1.clone())
    };
    let state: Value = plex_headers(agent(0).get(&format!("{}/api/v2/pins/{id}", plex_tv())).query("code", &code), &client).call().map_err(|e| why(e, "plex.tv"))?.into_json()?;
    let Some(token) = state["authToken"].as_str().filter(|t| !t.is_empty()) else { return Ok(json!({ "done": false })) };
    let found = plex_servers(token, &client)?;
    PINS.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    let names: Vec<Value> = found.iter().enumerate().map(|(i, (n, _, _))| json!({ "index": i, "name": n })).collect();
    PLEX_FOUND.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), (client, found, Instant::now()));
    Ok(json!({ "done": true, "servers": names }))
}

pub fn plex_pick(id: &str, index: usize) -> Res<Value> {
    let (name, uris, token) = {
        let all = PLEX_FOUND.lock().unwrap_or_else(|e| e.into_inner());
        let (_, found, made) = all.get(id).ok_or("That sign-in has expired. Start again")?;
        if made.elapsed() > Duration::from_secs(900) { return Err("That sign-in has expired. Start again".into()) }
        found.get(index).cloned().ok_or("Choose one of the servers")?
    };
    for uri in &uris {
        let ok = agent(0).get(&format!("{}/identity", uri.trim_end_matches('/'))).set("Accept", "application/json").set("X-Plex-Token", &token).timeout(Duration::from_secs(4)).call().is_ok();
        if ok {
            PLEX_FOUND.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
            return Ok(json!({ "ticket": issue(uri.trim_end_matches('/'), "", &token), "url": uri, "name": name }));
        }
    }
    Err("That server did not answer at any of its addresses. Check that it is on, and that remote access or the network allows this computer".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_are_tidied() {
        assert_eq!(tidy_address("192.168.1.10:8096"), "http://192.168.1.10:8096");
        assert_eq!(tidy_address("  https://jf.example.com/web/index.html#!/home.html "), "https://jf.example.com");
        assert_eq!(tidy_address("http://nas:8096/"), "http://nas:8096");
        assert_eq!(tidy_address(""), "");
    }
    #[test]
    fn tickets_are_found_by_name() {
        let t = issue("http://x", "", "tok");
        assert_eq!(redeem(&t), Some(("http://x".into(), "".into(), "tok".into())));
        assert_eq!(redeem("nope"), None);
    }
}
