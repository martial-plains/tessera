use crate::library::Res;
use serde_json::{json, Value};
use std::{collections::HashMap, env, net::UdpSocket, sync::{LazyLock, Mutex}, time::{Duration, Instant}};

#[derive(Clone)]
pub struct Device { pub id: String, pub name: String, pub host: String, pub transport: String, pub render: String }

static FOUND: LazyLock<Mutex<(Instant, Vec<Device>)>> = LazyLock::new(|| Mutex::new((Instant::now() - Duration::from_secs(3600), Vec::new())));
const TRANSPORT: &str = "urn:schemas-upnp-org:service:AVTransport:1";
const RENDER: &str = "urn:schemas-upnp-org:service:RenderingControl:1";

fn agent() -> ureq::Agent { ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).user_agent("Tessera/0.4 UPnP/1.0").build() }

fn ssdp_target() -> String { env::var("CRATE_SSDP_ADDR").unwrap_or_else(|_| "239.255.255.250:1900".into()) }

pub fn devices(force: bool) -> Vec<Device> {
    {
        let known = FOUND.lock().unwrap_or_else(|e| e.into_inner());
        if !force && known.0.elapsed() < Duration::from_secs(60) { return known.1.clone() }
    }
    let list = search().unwrap_or_default();
    *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = (Instant::now(), list.clone());
    list
}

fn search() -> Res<Vec<Device>> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_read_timeout(Some(Duration::from_millis(300)))?;
    let query = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n";
    let target = ssdp_target();
    socket.send_to(query.as_bytes(), &target)?;
    let (start, mut places, mut buf) = (Instant::now(), Vec::<String>::new(), [0u8; 2048]);
    while start.elapsed() < Duration::from_millis(1800) {
        let Ok((n, _)) = socket.recv_from(&mut buf) else { continue };
        let text = String::from_utf8_lossy(&buf[..n]);
        for line in text.lines() {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("location") && !places.contains(&v.trim().to_string()) { places.push(v.trim().to_string()) }
            }
        }
    }
    let mut out: Vec<Device> = places.iter().filter_map(|l| describe(l)).collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out.dedup_by(|a, b| a.id == b.id);
    Ok(out)
}

fn origin(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("http", url));
    format!("{scheme}://{}", rest.split('/').next().unwrap_or(""))
}

fn resolve(base: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") { path.to_string() }
    else if path.starts_with('/') { format!("{}{path}", origin(base)) }
    else { format!("{}/{path}", base.trim_end_matches('/')) }
}

fn describe(location: &str) -> Option<Device> {
    if !location.starts_with("http://") { return None }
    let xml = agent().get(location).call().ok()?.into_string().ok()?;
    let doc = roxmltree::Document::parse(&xml).ok()?;
    let text = |node: roxmltree::Node, tag: &str| node.children().find(|c| c.has_tag_name(tag)).and_then(|c| c.text()).unwrap_or("").trim().to_string();
    let device = doc.descendants().find(|n| n.has_tag_name("device") && text(*n, "deviceType").contains("MediaRenderer"))?;
    let base = doc.descendants().find(|n| n.has_tag_name("URLBase")).and_then(|n| n.text()).map(str::trim).filter(|b| !b.is_empty()).unwrap_or(location);
    let mut transport = String::new();
    let mut render = String::new();
    for service in device.descendants().filter(|n| n.has_tag_name("service")) {
        let (kind, control) = (text(service, "serviceType"), text(service, "controlURL"));
        if kind.starts_with("urn:schemas-upnp-org:service:AVTransport") { transport = resolve(base, &control) }
        if kind.starts_with("urn:schemas-upnp-org:service:RenderingControl") { render = resolve(base, &control) }
    }
    if transport.is_empty() { return None }
    let udn = text(device, "UDN");
    let id: String = udn.trim_start_matches("uuid:").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if id.is_empty() { return None }
    let host = origin(location).split("://").nth(1).unwrap_or("").to_string();
    Some(Device { id: format!("dlna:{id}"), name: Some(text(device, "friendlyName")).filter(|n| !n.is_empty()).unwrap_or_else(|| host.clone()), host, transport, render })
}

pub fn find(id: &str) -> Res<Device> {
    if let Some(d) = devices(false).into_iter().find(|d| d.id == id) { return Ok(d) }
    devices(true).into_iter().find(|d| d.id == id).ok_or_else(|| "That speaker is not answering on the network".into())
}

pub fn listing() -> Vec<Value> {
    devices(false).into_iter().map(|d| json!({ "entity": d.id, "name": d.name, "music_assistant": false, "kind": "DLNA" })).collect()
}

fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

fn soap(url: &str, service: &str, action: &str, args: &[(&str, String)]) -> Res<String> {
    let inner: String = args.iter().map(|(k, v)| format!("<{k}>{}</{k}>", escape(v))).collect();
    let body = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
        <s:Body><u:{action} xmlns:u=\"{service}\">{inner}</u:{action}></s:Body></s:Envelope>");
    match agent().post(url).set("Content-Type", "text/xml; charset=\"utf-8\"").set("SOAPACTION", &format!("\"{service}#{action}\"")).send_string(&body) {
        Ok(r) => Ok(r.into_string().unwrap_or_default()),
        Err(ureq::Error::Status(code, _)) => Err(format!("The speaker refused ({code})").into()),
        Err(_) => Err("The speaker is not answering".into()),
    }
}

fn pick(xml: &str, tag: &str) -> String {
    roxmltree::Document::parse(xml).ok().and_then(|d| d.descendants().find(|n| n.has_tag_name(tag)).and_then(|n| n.text().map(|t| t.trim().to_string()))).unwrap_or_default()
}

fn seconds(t: &str) -> Option<f64> {
    let mut total = 0.0;
    for part in t.split(':') { total = total * 60.0 + part.parse::<f64>().ok()? }
    Some(total)
}

pub fn status(id: &str) -> Res<Value> {
    let d = find(id)?;
    let info = soap(&d.transport, TRANSPORT, "GetTransportInfo", &[("InstanceID", "0".into())])?;
    let state = match pick(&info, "CurrentTransportState").as_str() { "PLAYING" => "playing", "PAUSED_PLAYBACK" | "PAUSED_RECORDING" => "paused", "TRANSITIONING" => "buffering", _ => "idle" };
    let position = soap(&d.transport, TRANSPORT, "GetPositionInfo", &[("InstanceID", "0".into())]).ok().and_then(|x| seconds(&pick(&x, "RelTime")));
    let volume = (!d.render.is_empty()).then(|| soap(&d.render, RENDER, "GetVolume", &[("InstanceID", "0".into()), ("Channel", "Master".into())]).ok()
        .and_then(|x| pick(&x, "CurrentVolume").parse::<f64>().ok()).map(|v| v / 100.0)).flatten();
    Ok(json!({ "state": state, "position": position, "updated": Value::Null, "volume": volume }))
}

pub fn control(id: &str, action: &str, value: f64) -> Res<Value> {
    let d = find(id)?;
    let zero = || ("InstanceID", "0".to_string());
    match action {
        "play" => { soap(&d.transport, TRANSPORT, "Play", &[zero(), ("Speed", "1".into())])?; }
        "pause" => { soap(&d.transport, TRANSPORT, "Pause", &[zero()])?; }
        "stop" => { soap(&d.transport, TRANSPORT, "Stop", &[zero()])?; }
        "seek" => {
            let s = value.max(0.0) as u64;
            soap(&d.transport, TRANSPORT, "Seek", &[zero(), ("Unit", "REL_TIME".into()), ("Target", format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60))])?;
        }
        "volume" => {
            if d.render.is_empty() { return Err("This speaker has no volume control".into()) }
            soap(&d.render, RENDER, "SetVolume", &[zero(), ("Channel", "Master".into()), ("DesiredVolume", ((value.clamp(0.0, 1.0) * 100.0).round() as u32).to_string())])?;
        }
        _ => return Err("Unknown speaker action".into()),
    }
    Ok(json!({}))
}

pub fn play(id: &str, url: &str, title: &str, mime: &str) -> Res<Value> {
    let d = find(id)?;
    let didl = format!("<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\">\
        <item id=\"0\" parentID=\"-1\" restricted=\"1\"><dc:title>{}</dc:title><upnp:class>object.item.audioItem.musicTrack</upnp:class>\
        <res protocolInfo=\"http-get:*:{mime}:*\">{}</res></item></DIDL-Lite>", escape(title), escape(url));
    soap(&d.transport, TRANSPORT, "SetAVTransportURI", &[("InstanceID", "0".into()), ("CurrentURI", url.into()), ("CurrentURIMetaData", didl)])?;
    soap(&d.transport, TRANSPORT, "Play", &[("InstanceID", "0".into()), ("Speed", "1".into())])?;
    Ok(json!({}))
}

#[allow(dead_code)]
pub fn names() -> HashMap<String, String> { devices(false).into_iter().map(|d| (d.id, d.name)).collect() }
