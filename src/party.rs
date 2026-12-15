use crate::library::Res;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    sync::{atomic::{AtomicU64, Ordering}, mpsc::{channel, Receiver, RecvTimeoutError, Sender}, Mutex, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const LEAD_MS: i64 = 450;
const NEXT_LEAD_MS: i64 = 900;
const MAX_QUEUE: usize = 300;
const MAX_MEMBERS: usize = 24;
const OFFLINE_AFTER_MS: i64 = 30_000;
const EMPTY_ROOM_MS: i64 = 600_000;

pub fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64 }

#[derive(Clone)]
struct Item { file: i64, song: i64, title: String, artist: String, dur: f64, by: String }

struct Member { id: i64, name: String, last_seen: i64, drift: i64, streams: usize, joined: i64 }

struct Sub { id: u64, user: i64, tx: Sender<String> }

struct Room {
    code: String, name: String, host: i64,
    guests_add: bool, guests_control: bool, skip_votes: bool,
    queue: Vec<Item>, index: usize, playing: bool, pos: f64, ref_ms: i64,
    members: Vec<Member>, chat: Vec<Value>, history: Vec<Value>, votes: HashSet<i64>,
    reacts: HashMap<String, u32>, react_key: (usize, i64),
    subs: Vec<Sub>, dirty: bool, last_broadcast: i64, empty_since: i64, created: i64,
}

static ROOMS: Mutex<Option<HashMap<String, Room>>> = Mutex::new(None);
static NEXT_SUB: AtomicU64 = AtomicU64::new(1);
static STARTED: OnceLock<()> = OnceLock::new();

fn rooms() -> std::sync::MutexGuard<'static, Option<HashMap<String, Room>>> {
    let mut g = ROOMS.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() { *g = Some(HashMap::new()) }
    g
}

fn expected_pos(r: &Room, at: i64) -> f64 {
    if r.playing { r.pos + (at - r.ref_ms) as f64 / 1000.0 } else { r.pos }
}

fn song_key(r: &Room) -> (usize, i64) { (r.index, r.queue.get(r.index).map(|i| i.file).unwrap_or(-1)) }

fn snapshot(r: &Room) -> Value {
    let now = now_ms();
    let online = |m: &Member| m.streams > 0 || now - m.last_seen < OFFLINE_AFTER_MS;
    json!({
        "code": r.code, "name": r.name, "host": r.host,
        "guests_add": r.guests_add, "guests_control": r.guests_control, "skip_votes": r.skip_votes,
        "queue": r.queue.iter().map(|i| json!({"file": i.file, "song": i.song, "title": i.title, "artist": i.artist, "dur": i.dur, "by": i.by})).collect::<Vec<_>>(),
        "index": r.index, "playing": r.playing, "pos": r.pos, "ref": r.ref_ms, "now": now,
        "members": r.members.iter().map(|m| json!({"id": m.id, "name": m.name, "drift": m.drift, "online": online(m), "host": m.id == r.host})).collect::<Vec<_>>(),
        "votes": r.votes.len(), "history": r.history, "chat": r.chat,
        "reactions": if r.react_key == song_key(r) { json!(r.reacts) } else { json!({}) },
    })
}

fn push(r: &mut Room, event: Value) {
    let text = event.to_string();
    r.subs.retain(|s| s.tx.send(text.clone()).is_ok());
}

fn broadcast(r: &mut Room) {
    r.dirty = false;
    r.last_broadcast = now_ms();
    let state = snapshot(r);
    push(r, json!({"type": "state", "room": state}));
}

fn code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut bytes = [0u8; 6];
    let _ = getrandom::getrandom(&mut bytes);
    bytes.iter().map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char).collect()
}

fn find_user_room(g: &HashMap<String, Room>, user: i64) -> Option<String> {
    g.values().find(|r| r.members.iter().any(|m| m.id == user)).map(|r| r.code.clone())
}

fn system(r: &mut Room, text: String) {
    let line = json!({"ts": now_ms(), "name": "", "text": text, "system": true});
    r.chat.push(line.clone());
    if r.chat.len() > 200 { r.chat.remove(0); }
    push(r, json!({"type": "chat", "line": line}));
}

fn drop_member(g: &mut HashMap<String, Room>, code: &str, user: i64) {
    let Some(r) = g.get_mut(code) else { return };
    let name = r.members.iter().find(|m| m.id == user).map(|m| m.name.clone()).unwrap_or_default();
    r.members.retain(|m| m.id != user);
    r.votes.remove(&user);
    r.subs.retain(|s| s.user != user);
    if r.members.is_empty() { r.empty_since = now_ms(); r.playing = false; }
    else {
        if r.host == user {
            if let Some(next) = r.members.iter().min_by_key(|m| m.joined) { r.host = next.id; let n = next.name.clone(); system(r, format!("{n} is now the host")); }
        }
        system(r, format!("{name} left"));
    }
    broadcast(r);
}

fn go_to(r: &mut Room, index: usize, play: bool) {
    r.votes.clear();
    if index >= r.queue.len() {
        r.playing = false; r.pos = 0.0; r.ref_ms = now_ms(); r.index = r.queue.len().saturating_sub(1);
        return;
    }
    r.index = index; r.pos = 0.0; r.playing = play; r.ref_ms = now_ms() + NEXT_LEAD_MS;
}

fn finished(r: &mut Room) {
    if let Some(i) = r.queue.get(r.index) {
        let line = json!({"title": i.title, "artist": i.artist, "by": i.by, "at": now_ms()});
        r.history.push(line);
        if r.history.len() > 50 { r.history.remove(0); }
    }
}

fn advance(r: &mut Room) {
    finished(r);
    let next = r.index + 1;
    if next < r.queue.len() { go_to(r, next, true) } else { r.playing = false; r.pos = r.queue.get(r.index).map_or(0.0, |i| i.dur); r.ref_ms = now_ms(); r.votes.clear(); }
}

pub fn start() {
    if STARTED.set(()).is_err() { return }
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_millis(250));
        let now = now_ms();
        let mut g = rooms();
        let Some(all) = g.as_mut() else { continue };
        let codes: Vec<String> = all.keys().cloned().collect();
        for c in codes {
            let mut gone: Vec<i64> = Vec::new();
            let mut remove_room = false;
            if let Some(r) = all.get_mut(&c) {
                if r.playing {
                    if let Some(item) = r.queue.get(r.index) {
                        if item.dur > 0.0 && now >= r.ref_ms + ((item.dur - r.pos) * 1000.0) as i64 + 300 {
                            advance(r); broadcast(r);
                        }
                    }
                }
                for m in &r.members { if m.streams == 0 && now - m.last_seen > OFFLINE_AFTER_MS { gone.push(m.id) } }
                if r.dirty && now - r.last_broadcast > 1500 { broadcast(r) }
                if r.members.is_empty() && r.empty_since > 0 && now - r.empty_since > EMPTY_ROOM_MS { remove_room = true }
            }
            for u in gone { drop_member(all, &c, u) }
            if remove_room { all.remove(&c); }
        }
    });
}

pub struct Stream { rx: Receiver<String>, buf: Vec<u8>, pos: usize, room: String, user: i64, sub: u64, first: bool }

impl Read for Stream {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.buf.len() {
            let text = if self.first { self.first = false; "retry: 2000\n\n".to_string() } else {
                match self.rx.recv_timeout(Duration::from_secs(8)) {
                    Ok(msg) => format!("data: {msg}\n\n"),
                    Err(RecvTimeoutError::Timeout) => {
                        touch(&self.room, self.user);
                        ": ping\n\n".to_string()
                    }
                    Err(RecvTimeoutError::Disconnected) => return Ok(0),
                }
            };
            self.buf = text.into_bytes(); self.pos = 0;
        }
        let n = (self.buf.len() - self.pos).min(out.len());
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let mut g = rooms();
        if let Some(r) = g.as_mut().and_then(|a| a.get_mut(&self.room)) {
            r.subs.retain(|s| s.id != self.sub);
            if let Some(m) = r.members.iter_mut().find(|m| m.id == self.user) { m.streams = m.streams.saturating_sub(1); m.last_seen = now_ms(); }
            r.dirty = true;
        }
    }
}

fn touch(code: &str, user: i64) {
    let mut g = rooms();
    if let Some(m) = g.as_mut().and_then(|a| a.get_mut(code)).and_then(|r| r.members.iter_mut().find(|m| m.id == user)) { m.last_seen = now_ms() }
}

pub fn open_stream(code: &str, user: i64) -> Res<Stream> {
    let mut g = rooms();
    let r = g.as_mut().and_then(|a| a.get_mut(code)).ok_or("That party has ended")?;
    if !r.members.iter().any(|m| m.id == user) { return Err("Join the party first".into()) }
    let (tx, rx) = channel();
    let sub = NEXT_SUB.fetch_add(1, Ordering::Relaxed);
    let first = json!({"type": "state", "room": snapshot(r)}).to_string();
    let _ = tx.send(first);
    r.subs.push(Sub { id: sub, user, tx });
    if let Some(m) = r.members.iter_mut().find(|m| m.id == user) { m.streams += 1; m.last_seen = now_ms() }
    r.dirty = true;
    Ok(Stream { rx, buf: Vec::new(), pos: 0, room: code.to_string(), user, sub, first: true })
}

pub fn view(code: &str, user: i64) -> Res<Value> {
    let g = rooms();
    let r = g.as_ref().and_then(|a| a.get(&code.to_uppercase())).ok_or("That party has ended or the code is wrong")?;
    if !r.members.iter().any(|m| m.id == user) { return Err("Join the party first".into()) }
    Ok(snapshot(r))
}

pub fn mine(user: i64) -> Value {
    let g = rooms();
    match g.as_ref().and_then(|a| find_user_room(a, user).and_then(|c| a.get(&c))) { Some(r) => snapshot(r), None => Value::Null }
}

fn text(a: &Value, k: &str, max: usize) -> String { a[k].as_str().unwrap_or("").trim().chars().take(max).collect() }

pub fn act(db: &Connection, user: i64, name: &str, who: &str, a: &Value) -> Res<Value> {
    let mut guard = rooms();
    let g = guard.as_mut().ok_or("Parties are not ready")?;
    let now = now_ms();

    if name == "party_create" {
        if let Some(old) = find_user_room(g, user) { drop_member(g, &old, user) }
        if g.values().filter(|r| r.host == user).count() >= 3 { return Err("You already host three parties".into()) }
        let mut c = code();
        while g.contains_key(&c) { c = code() }
        let title = { let t = text(a, "name", 40); if t.is_empty() { format!("{who}'s party") } else { t } };
        let mut r = Room { code: c.clone(), name: title, host: user, guests_add: a["guests_add"].as_bool().unwrap_or(true), guests_control: a["guests_control"].as_bool().unwrap_or(false),
            skip_votes: a["skip_votes"].as_bool().unwrap_or(true), queue: vec![], index: 0, playing: false, pos: 0.0, ref_ms: now,
            members: vec![Member { id: user, name: who.to_string(), last_seen: now, drift: 0, streams: 0, joined: now }],
            chat: vec![], history: vec![], votes: HashSet::new(), reacts: HashMap::new(), react_key: (0, -1), subs: vec![], dirty: false, last_broadcast: now, empty_since: 0, created: now };
        system(&mut r, format!("{who} started the party"));
        let snap = snapshot(&r);
        g.insert(c, r);
        return Ok(snap);
    }
    if name == "party_join" {
        let c = text(a, "code", 12).to_uppercase();
        if let Some(old) = find_user_room(g, user) { if old != c { drop_member(g, &old, user) } }
        let r = g.get_mut(&c).ok_or("That party has ended or the code is wrong")?;
        if r.members.iter().any(|m| m.id == user) { return Ok(snapshot(r)) }
        if r.members.len() >= MAX_MEMBERS { return Err("That party is full".into()) }
        r.members.push(Member { id: user, name: who.to_string(), last_seen: now, drift: 0, streams: 0, joined: now });
        r.empty_since = 0;
        system(r, format!("{who} joined"));
        broadcast(r);
        return Ok(snapshot(r));
    }

    let c = find_user_room(g, user).ok_or("You are not in a party")?;
    let r = g.get_mut(&c).ok_or("That party has ended")?;
    let is_host = r.host == user;
    let can_control = is_host || r.guests_control;
    let denied = || -> Res<Value> { Err("Only the host can do that".into()) };
    match name {
        "party_leave" => { drop_member(g, &c, user); return Ok(json!({"left": true})) }
        "party_close" => {
            if !is_host { return denied() }
            push(r, json!({"type": "closed"}));
            g.remove(&c);
            return Ok(json!({"closed": true}));
        }
        "party_sync" => {
            if let Some(m) = r.members.iter_mut().find(|m| m.id == user) { m.drift = a["ms"].as_i64().unwrap_or(0).clamp(-60_000, 60_000); m.last_seen = now }
            r.dirty = true;
            return Ok(json!({"ok": true}));
        }
        "party_chat" => {
            let t = text(a, "text", 300);
            if t.is_empty() { return Err("Write a message first".into()) }
            let line = json!({"ts": now, "name": who, "text": t, "user": user});
            r.chat.push(line.clone());
            if r.chat.len() > 200 { r.chat.remove(0); }
            push(r, json!({"type": "chat", "line": line}));
            return Ok(json!({"ok": true}));
        }
        "party_react" => {
            let e = text(a, "emoji", 12);
            let legacy = ["fire", "dance", "applause", "heart", "wow"].contains(&e.as_str());
            let emoji_like = !e.is_empty() && !e.chars().any(|c| c.is_alphanumeric() || c.is_whitespace() || c.is_control() || c == '<' || c == '>' || c == '&' || c == '"' || c == '\'');
            if !legacy && !emoji_like { return Err("That is not an emoji".into()) }
            let key = song_key(r);
            if r.react_key != key { r.reacts.clear(); r.react_key = key }
            *r.reacts.entry(e.clone()).or_insert(0) += 1;
            if r.reacts.len() > 200 { r.reacts.retain(|_, n| *n > 1) }
            let counts = json!(r.reacts);
            push(r, json!({"type": "react", "name": who, "emoji": e, "user": user, "counts": counts}));
            return Ok(json!({"ok": true}));
        }
        "party_vote_skip" => {
            if !r.skip_votes && !can_control { return Err("Skip votes are off in this party".into()) }
            if r.queue.is_empty() { return Ok(json!({"ok": true})) }
            r.votes.insert(user);
            let online = r.members.iter().filter(|m| m.streams > 0).count().max(1);
            if can_control && is_host || r.votes.len() * 2 > online { advance(r); }
            broadcast(r);
            return Ok(json!({"ok": true}));
        }
        "party_ended" => {
            if r.playing && a["index"].as_u64().map(|i| i as usize) == Some(r.index) { advance(r); broadcast(r); }
            return Ok(json!({"ok": true}));
        }
        "party_set" => {
            if !is_host { return denied() }
            if let Some(v) = a["guests_add"].as_bool() { r.guests_add = v }
            if let Some(v) = a["guests_control"].as_bool() { r.guests_control = v }
            if let Some(v) = a["skip_votes"].as_bool() { r.skip_votes = v }
            if let Some(n) = a["name"].as_str().map(|n| n.trim().chars().take(40).collect::<String>()).filter(|n| !n.is_empty()) { r.name = n }
            broadcast(r);
            return Ok(snapshot(r));
        }
        "party_host" => {
            if !is_host { return denied() }
            let to = a["user"].as_i64().ok_or("Choose who becomes host")?;
            let n = r.members.iter().find(|m| m.id == to).map(|m| m.name.clone()).ok_or("They are not in this party")?;
            r.host = to; system(r, format!("{n} is now the host")); broadcast(r);
            return Ok(snapshot(r));
        }
        "party_add" => {
            if !(is_host || r.guests_add) { return Err("The host has turned off adding songs".into()) }
            let items = a["items"].as_array().ok_or("Choose some songs")?;
            let was_empty = r.queue.is_empty();
            for it in items.iter().take(100) {
                if r.queue.len() >= MAX_QUEUE { return Err("The queue is full".into()) }
                let file = it["file"].as_i64().ok_or("Missing song")?;
                let shared: Option<i64> = db.query_row("SELECT id FROM files WHERE id=? AND owner_id IS NULL", [file], |r| r.get(0)).optional()?;
                if shared.is_none() { return Err("Only songs in the shared Collection can be added to a party".into()) }
                r.queue.push(Item { file, song: it["song"].as_i64().unwrap_or(0), title: text(it, "title", 120), artist: text(it, "artist", 120),
                    dur: it["dur"].as_f64().unwrap_or(0.0).clamp(0.0, 36_000.0), by: who.to_string() });
            }
            if was_empty && !r.queue.is_empty() { r.index = 0; r.pos = 0.0; r.playing = true; r.ref_ms = now + NEXT_LEAD_MS }
            broadcast(r);
            return Ok(json!({"ok": true}));
        }
        _ => {}
    }
    if !can_control { return Err("Only the host can control playback in this party".into()) }
    match name {
        "party_play" => {
            if r.queue.is_empty() { return Err("Add a song first".into()) }
            if !r.playing {
                if r.pos >= r.queue[r.index].dur - 1.0 && r.queue[r.index].dur > 0.0 { r.pos = 0.0 }
                r.playing = true; r.ref_ms = now + LEAD_MS;
            }
        }
        "party_pause" => { r.pos = expected_pos(r, now).max(0.0); r.playing = false; r.ref_ms = now; }
        "party_seek" => {
            let p = a["pos"].as_f64().ok_or("Missing position")?.max(0.0);
            r.pos = if r.queue.get(r.index).is_some_and(|i| i.dur > 0.0) { p.min(r.queue[r.index].dur) } else { p };
            r.ref_ms = if r.playing { now + LEAD_MS } else { now };
        }
        "party_next" => { if r.queue.is_empty() { return Ok(json!({"ok": true})) } advance(r) }
        "party_prev" => {
            if expected_pos(r, now) > 4.0 || r.index == 0 { r.pos = 0.0; r.ref_ms = if r.playing { now + LEAD_MS } else { now } } else { let i = r.index - 1; go_to(r, i, true) }
        }
        "party_jump" => { let i = a["index"].as_u64().ok_or("Missing song")? as usize; if i < r.queue.len() { go_to(r, i, true) } }
        "party_remove" => {
            let i = a["index"].as_u64().ok_or("Missing song")? as usize;
            if i < r.queue.len() {
                r.queue.remove(i);
                if i < r.index { r.index -= 1 }
                else if i == r.index { r.pos = 0.0; r.ref_ms = now + NEXT_LEAD_MS; if r.index >= r.queue.len() { r.playing = false; r.index = r.queue.len().saturating_sub(1) } }
            }
        }
        "party_move" => {
            let (from, to) = (a["from"].as_u64().unwrap_or(9999) as usize, a["to"].as_u64().unwrap_or(9999) as usize);
            if from < r.queue.len() && to < r.queue.len() && from != to {
                let it = r.queue.remove(from); r.queue.insert(to, it);
                if r.index == from { r.index = to } else if from < r.index && to >= r.index { r.index -= 1 } else if from > r.index && to <= r.index { r.index += 1 }
            }
        }
        _ => return Err("Unknown party action".into()),
    }
    broadcast(r);
    Ok(snapshot(r))
}
