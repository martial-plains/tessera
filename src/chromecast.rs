use crate::library::Res;
use rustls::{ClientConfig, ClientConnection, StreamOwned, pki_types::{CertificateDer, ServerName, UnixTime}};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::{DigitallySignedStruct, Error as TlsError, SignatureScheme};
use serde_json::{json, Value};
use std::{env, io::{Read, Write}, net::{IpAddr, SocketAddr, TcpStream, UdpSocket}, sync::{Arc, LazyLock, Mutex}, time::{Duration, Instant}};

#[derive(Clone)]
pub struct Device { pub id: String, pub name: String, pub ip: IpAddr, pub port: u16 }

static FOUND: LazyLock<Mutex<(Instant, Vec<Device>)>> = LazyLock::new(|| Mutex::new((Instant::now() - Duration::from_secs(3600), Vec::new())));
static EXTRA: LazyLock<Mutex<Vec<String>>> = LazyLock::new(Default::default);
const MEDIA_APP: &str = "CC1AD845";
const NS_CONNECT: &str = "urn:x-cast:com.google.cast.tp.connection";
const NS_BEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const NS_RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const NS_MEDIA: &str = "urn:x-cast:com.google.cast.media";

pub fn set_addresses(text: &str) {
    *EXTRA.lock().unwrap_or_else(|e| e.into_inner()) = text.split(',').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).0 = Instant::now() - Duration::from_secs(3600);
}

fn mdns_target() -> String { env::var("CRATE_MDNS_ADDR").unwrap_or_else(|_| "224.0.0.251:5353".into()) }

fn dns_name(buf: &[u8], mut at: usize) -> Option<(String, usize)> {
    let (mut out, mut end, mut jumped, mut hops) = (String::new(), 0usize, false, 0);
    loop {
        let len = *buf.get(at)? as usize;
        if len == 0 { if !jumped { end = at + 1 } break }
        if len & 0xC0 == 0xC0 {
            let to = ((len & 0x3F) << 8) | *buf.get(at + 1)? as usize;
            if !jumped { end = at + 2; jumped = true }
            hops += 1; if hops > 16 { return None }
            at = to; continue;
        }
        let label = buf.get(at + 1..at + 1 + len)?;
        if !out.is_empty() { out.push('.') }
        out.push_str(&String::from_utf8_lossy(label));
        at += 1 + len;
    }
    Some((out, end))
}

#[derive(Default)]
struct Seen { port: u16, target: String, name: String, id: String }

fn parse_dns(buf: &[u8], from: IpAddr, out: &mut Vec<(String, Seen, Option<IpAddr>)>) {
    let be = |i: usize| -> Option<usize> { Some(((*buf.get(i)? as usize) << 8) | *buf.get(i + 1)? as usize) };
    let (Some(qd), Some(an), Some(ns), Some(ar)) = (be(4), be(6), be(8), be(10)) else { return };
    let mut at = 12;
    for _ in 0..qd { let Some((_, e)) = dns_name(buf, at) else { return }; at = e + 4 }
    let (mut instances, mut addresses): (Vec<(String, Seen)>, Vec<(String, IpAddr)>) = (Vec::new(), Vec::new());
    for _ in 0..an + ns + ar {
        let Some((name, e)) = dns_name(buf, at) else { break };
        let (Some(kind), Some(len)) = (be(e), be(e + 8)) else { break };
        let data = e + 10;
        if data + len > buf.len() { break }
        match kind {
            12 if name.ends_with("_googlecast._tcp.local") => if let Some((inst, _)) = dns_name(buf, data) { if !instances.iter().any(|(n, _)| *n == inst) { instances.push((inst, Seen::default())) } },
            33 => if let (Some(port), Some((target, _))) = (be(data + 4), dns_name(buf, data + 6)) {
                if let Some(slot) = instances.iter_mut().find(|(n, _)| *n == name) { slot.1.port = port as u16; slot.1.target = target } else { instances.push((name.clone(), Seen { port: port as u16, target, ..Default::default() })) }
            },
            16 => {
                let (mut i, mut fields) = (data, Vec::new());
                while i < data + len { let l = buf[i] as usize; if i + 1 + l > data + len { break } fields.push(String::from_utf8_lossy(&buf[i + 1..i + 1 + l]).to_string()); i += 1 + l }
                let fname = fields.iter().find_map(|f| f.strip_prefix("fn=")).unwrap_or("").to_string();
                let fid = fields.iter().find_map(|f| f.strip_prefix("id=")).unwrap_or("").to_string();
                if let Some(slot) = instances.iter_mut().find(|(n, _)| *n == name) { slot.1.name = fname; slot.1.id = fid } else { instances.push((name.clone(), Seen { name: fname, id: fid, ..Default::default() })) }
            }
            1 if len == 4 => addresses.push((name, IpAddr::from([buf[data], buf[data + 1], buf[data + 2], buf[data + 3]]))),
            _ => {}
        }
        at = data + len;
    }
    for (inst, seen) in instances {
        if seen.port == 0 { continue }
        let ip = addresses.iter().find(|(n, _)| *n == seen.target).map(|(_, ip)| *ip).or(Some(from));
        out.push((inst, seen, ip));
    }
}

fn search_mdns() -> Vec<Device> {
    let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else { return Vec::new() };
    let _ = socket.set_read_timeout(Some(Duration::from_millis(300)));
    let mut query = vec![0u8; 12];
    query[5] = 1;
    for label in ["_googlecast", "_tcp", "local"] { query.push(label.len() as u8); query.extend(label.as_bytes()) }
    query.extend([0, 0, 12, 0, 1]);
    if socket.send_to(&query, mdns_target()).is_err() { return Vec::new() }
    let (start, mut seen, mut buf) = (Instant::now(), Vec::new(), [0u8; 4096]);
    while start.elapsed() < Duration::from_millis(1800) {
        let Ok((n, from)) = socket.recv_from(&mut buf) else { continue };
        parse_dns(&buf[..n], from.ip(), &mut seen);
    }
    let mut out: Vec<Device> = Vec::new();
    for (inst, s, ip) in seen {
        let Some(ip) = ip else { continue };
        let name = if s.name.is_empty() { inst.split("._googlecast").next().unwrap_or(&inst).to_string() } else { s.name };
        if !out.iter().any(|d| d.ip == ip && d.port == s.port) { out.push(Device { id: format!("cast:{ip}:{}", s.port), name, ip, port: s.port }) }
    }
    out
}

pub fn devices(force: bool) -> Vec<Device> {
    {
        let known = FOUND.lock().unwrap_or_else(|e| e.into_inner());
        if !force && known.0.elapsed() < Duration::from_secs(60) { return known.1.clone() }
    }
    let mut list = search_mdns();
    for text in EXTRA.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        let (host, port) = text.rsplit_once(':').and_then(|(h, p)| p.parse::<u16>().ok().map(|p| (h.to_string(), p))).unwrap_or((text.clone(), 8009));
        let Ok(ip) = host.parse::<IpAddr>() else { continue };
        if !list.iter().any(|d| d.ip == ip && d.port == port) { list.push(Device { id: format!("cast:{ip}:{port}"), name: ip.to_string(), ip, port }) }
    }
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = (Instant::now(), list.clone());
    list
}

pub fn find(id: &str) -> Res<Device> {
    if let Some(d) = devices(false).into_iter().find(|d| d.id == id) { return Ok(d) }
    devices(true).into_iter().find(|d| d.id == id).ok_or_else(|| "That speaker is not answering on the network".into())
}

pub fn listing() -> Vec<Value> {
    devices(false).into_iter().map(|d| json!({ "entity": d.id, "name": d.name, "music_assistant": false, "kind": "Chromecast" })).collect()
}

#[derive(Debug)]
struct NoCheck;
impl ServerCertVerifier for NoCheck {
    fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, TlsError> { Ok(ServerCertVerified::assertion()) }
    fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, TlsError> { Ok(HandshakeSignatureValid::assertion()) }
    fn verify_tls13_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, TlsError> { Ok(HandshakeSignatureValid::assertion()) }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256, SignatureScheme::ECDSA_NISTP384_SHA384, SignatureScheme::RSA_PSS_SHA256, SignatureScheme::RSA_PSS_SHA384, SignatureScheme::RSA_PSS_SHA512,
             SignatureScheme::RSA_PKCS1_SHA256, SignatureScheme::RSA_PKCS1_SHA384, SignatureScheme::RSA_PKCS1_SHA512, SignatureScheme::ED25519]
    }
}

fn varint(mut n: u64, out: &mut Vec<u8>) { loop { let b = (n & 0x7F) as u8; n >>= 7; if n == 0 { out.push(b); break } out.push(b | 0x80) } }
fn field(tag: u8, data: &[u8], out: &mut Vec<u8>) { out.push(tag); varint(data.len() as u64, out); out.extend(data) }

fn encode(source: &str, dest: &str, ns: &str, payload: &str) -> Vec<u8> {
    let mut m = vec![0x08, 0x00];
    field(0x12, source.as_bytes(), &mut m); field(0x1a, dest.as_bytes(), &mut m); field(0x22, ns.as_bytes(), &mut m);
    m.extend([0x28, 0x00]); field(0x32, payload.as_bytes(), &mut m);
    let mut framed = (m.len() as u32).to_be_bytes().to_vec();
    framed.extend(m);
    framed
}

struct Message { source: String, ns: String, payload: Value }

fn decode(buf: &[u8]) -> Option<Message> {
    let (mut i, mut source, mut ns, mut text) = (0, String::new(), String::new(), String::new());
    let read = |i: &mut usize| -> Option<u64> { let (mut n, mut shift) = (0u64, 0); loop { let b = *buf.get(*i)?; *i += 1; n |= ((b & 0x7F) as u64) << shift; if b & 0x80 == 0 { return Some(n) } shift += 7; if shift > 63 { return None } } };
    while i < buf.len() {
        let key = read(&mut i)?;
        match key & 7 {
            0 => { read(&mut i)?; }
            2 => {
                let len = read(&mut i)? as usize;
                let data = buf.get(i..i + len)?; i += len;
                let s = String::from_utf8_lossy(data).to_string();
                match key >> 3 { 2 => source = s, 4 => ns = s, 6 => text = s, _ => {} }
            }
            _ => return None,
        }
    }
    Some(Message { source, ns, payload: serde_json::from_str(&text).unwrap_or(Value::Null) })
}

struct Link { tls: StreamOwned<ClientConnection, TcpStream>, id: i64 }

impl Link {
    #[allow(deprecated)]
    fn open(d: &Device) -> Res<Link> {
        let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions()?
            .dangerous().with_custom_certificate_verifier(Arc::new(NoCheck)).with_no_client_auth();
        let tcp = TcpStream::connect_timeout(&SocketAddr::new(d.ip, d.port), Duration::from_secs(4)).map_err(|_| "The speaker is not answering")?;
        tcp.set_read_timeout(Some(Duration::from_millis(500)))?; tcp.set_write_timeout(Some(Duration::from_secs(4)))?;
        let tls = StreamOwned::new(ClientConnection::new(Arc::new(config), ServerName::IpAddress(d.ip.into()))?, tcp);
        let mut link = Link { tls, id: 0 };
        link.send(NS_CONNECT, "receiver-0", json!({ "type": "CONNECT" }))?;
        Ok(link)
    }
    fn send(&mut self, ns: &str, to: &str, payload: Value) -> Res<()> {
        self.tls.write_all(&encode("sender-tessera", to, ns, &payload.to_string()))?; self.tls.flush()?; Ok(())
    }
    fn ask(&mut self, ns: &str, to: &str, mut payload: Value) -> Res<i64> {
        self.id += 1; payload["requestId"] = json!(self.id);
        self.send(ns, to, payload)?; Ok(self.id)
    }
    fn next(&mut self, until: Instant) -> Option<Message> {
        while Instant::now() < until {
            let mut head = [0u8; 4];
            match read_full(&mut self.tls, &mut head, until) { Some(true) => {} _ => continue }
            let len = u32::from_be_bytes(head) as usize;
            if len == 0 || len > 1 << 20 { return None }
            let mut body = vec![0u8; len];
            if read_full(&mut self.tls, &mut body, until + Duration::from_secs(2)) != Some(true) { return None }
            let m = decode(&body)?;
            if m.ns == NS_BEAT { if m.payload["type"] == "PING" { let _ = self.send(NS_BEAT, &m.source, json!({ "type": "PONG" })); } continue }
            return Some(m);
        }
        None
    }
    fn reply(&mut self, id: i64, wait: u64) -> Option<Message> {
        let until = Instant::now() + Duration::from_secs(wait);
        while let Some(m) = self.next(until) { if m.payload["requestId"] == id { return Some(m) } }
        None
    }
    fn receiver(&mut self) -> Res<Value> {
        let id = self.ask(NS_RECEIVER, "receiver-0", json!({ "type": "GET_STATUS" }))?;
        Ok(self.reply(id, 5).ok_or("The speaker did not answer")?.payload["status"].clone())
    }
}

fn read_full(tls: &mut StreamOwned<ClientConnection, TcpStream>, buf: &mut [u8], until: Instant) -> Option<bool> {
    let mut got = 0;
    while got < buf.len() {
        match tls.read(&mut buf[got..]) {
            Ok(0) => return None,
            Ok(n) => got += n,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => { if Instant::now() >= until { return Some(false) } }
            Err(_) => return None,
        }
    }
    Some(true)
}

fn media_app(status: &Value) -> Option<(String, String)> {
    status["applications"].as_array()?.iter().find(|a| a["appId"] == MEDIA_APP).map(|a| (a["transportId"].as_str().unwrap_or("").to_string(), a["sessionId"].as_str().unwrap_or("").to_string()))
}

fn volume(status: &Value) -> Option<f64> { status["volume"]["level"].as_f64() }

struct Session { link: Link, transport: String, session: String, volume: Option<f64> }

fn session(d: &Device, launch: bool) -> Res<Option<Session>> {
    let mut link = Link::open(d)?;
    let mut status = link.receiver()?;
    let mut app = media_app(&status);
    if app.is_none() && launch {
        let id = link.ask(NS_RECEIVER, "receiver-0", json!({ "type": "LAUNCH", "appId": MEDIA_APP }))?;
        let until = Instant::now() + Duration::from_secs(10);
        while let Some(m) = link.next(until) {
            if m.payload["requestId"] == id || m.payload["type"] == "RECEIVER_STATUS" { if let Some(a) = media_app(&m.payload["status"]) { app = Some(a); status = m.payload["status"].clone(); break } }
        }
    }
    let Some((transport, session)) = app else { return Ok(None) };
    link.send(NS_CONNECT, &transport, json!({ "type": "CONNECT" }))?;
    Ok(Some(Session { volume: volume(&status), link, transport, session }))
}

impl Session {
    fn media(&mut self) -> Option<(i64, String, f64)> {
        let id = self.link.ask(NS_MEDIA, &self.transport.clone(), json!({ "type": "GET_STATUS" })).ok()?;
        let m = self.link.reply(id, 4)?;
        let s = m.payload["status"].as_array()?.first()?.clone();
        Some((s["mediaSessionId"].as_i64()?, s["playerState"].as_str().unwrap_or("IDLE").to_string(), s["currentTime"].as_f64().unwrap_or(0.0)))
    }
    fn command(&mut self, kind: &str, extra: Value) -> Res<()> {
        let (media, _, _) = self.media().ok_or("Nothing is playing on that speaker")?;
        let mut body = json!({ "type": kind, "mediaSessionId": media });
        if let Value::Object(o) = extra { for (k, v) in o { body[k] = v } }
        let transport = self.transport.clone();
        let id = self.link.ask(NS_MEDIA, &transport, body)?;
        self.link.reply(id, 4).ok_or("The speaker did not answer")?; Ok(())
    }
}

pub fn status(id: &str) -> Res<Value> {
    let d = find(id)?;
    let Some(mut s) = session(&d, false)? else { return Ok(json!({ "state": "idle", "position": Value::Null, "updated": Value::Null, "volume": Value::Null })) };
    let (state, position) = match s.media() { Some((_, st, pos)) => (match st.as_str() { "PLAYING" => "playing", "PAUSED" => "paused", "BUFFERING" => "buffering", _ => "idle" }, Some(pos)), None => ("idle", None) };
    Ok(json!({ "state": state, "position": position, "updated": Value::Null, "volume": s.volume }))
}

pub fn control(id: &str, action: &str, value: f64) -> Res<Value> {
    let d = find(id)?;
    match action {
        "play" | "pause" | "stop" | "seek" => {
            let mut s = session(&d, false)?.ok_or("Nothing is playing on that speaker")?;
            match action {
                "play" => s.command("PLAY", json!({}))?,
                "pause" => s.command("PAUSE", json!({}))?,
                "stop" => s.command("STOP", json!({}))?,
                _ => s.command("SEEK", json!({ "currentTime": value.max(0.0) }))?,
            }
        }
        "volume" => {
            let mut link = Link::open(&d)?;
            let rid = link.ask(NS_RECEIVER, "receiver-0", json!({ "type": "SET_VOLUME", "volume": { "level": value.clamp(0.0, 1.0) } }))?;
            link.reply(rid, 4).ok_or("The speaker did not answer")?;
        }
        _ => return Err("Unknown speaker action".into()),
    }
    Ok(json!({}))
}

pub fn play(id: &str, url: &str, title: &str, mime: &str) -> Res<Value> {
    let d = find(id)?;
    let mut s = session(&d, true)?.ok_or("The speaker would not start its player")?;
    let transport = s.transport.clone();
    let rid = s.link.ask(NS_MEDIA, &transport, json!({ "type": "LOAD", "sessionId": s.session, "autoplay": true, "currentTime": 0,
        "media": { "contentId": url, "contentType": mime, "streamType": "BUFFERED", "metadata": { "metadataType": 3, "title": title } } }))?;
    let until = Instant::now() + Duration::from_secs(10);
    while let Some(m) = s.link.next(until) {
        if m.payload["requestId"] == rid || m.payload["type"] == "LOAD_FAILED" || m.payload["type"] == "LOAD_CANCELLED" {
            if m.payload["type"] == "LOAD_FAILED" || m.payload["type"] == "LOAD_CANCELLED" { return Err("The speaker could not play that".into()) }
            return Ok(json!({}));
        }
        if m.payload["type"] == "MEDIA_STATUS" && m.ns == NS_MEDIA { return Ok(json!({})) }
    }
    Err("The speaker did not answer".into())
}
