use crate::federation::{self, Db};
use crate::library::Res;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

pub const USER_CAP: i64 = 5;
pub const NODE_CAP: i64 = 1000;
const WEEK: i64 = 604_800;
const MAX_TRACKS: usize = 500;
const CHART_SIZE: usize = 50;

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }

pub fn week_start(t: i64) -> i64 { let days = t.div_euclid(86_400); (days - (days + 3).rem_euclid(7)) * 86_400 }

pub fn user_opted_in(db: &Connection, user: i64) -> bool {
    db.query_row("SELECT value FROM user_prefs WHERE user_id=? AND key='network_charts'", [user], |r| r.get::<_, String>(0)).map(|v| v == "on").unwrap_or(false)
}
pub fn set_opt(db: &Connection, user: i64, on: bool) -> Res<()> {
    db.execute("INSERT INTO user_prefs(user_id,key,value) VALUES(?,'network_charts',?) ON CONFLICT(user_id,key) DO UPDATE SET value=excluded.value", params![user, if on { "on" } else { "off" }])?;
    Ok(())
}
pub fn min_listeners(db: &Connection) -> i64 { crate::users::setting(db, "fed_min_listeners").ok().and_then(|v| v.parse().ok()).unwrap_or(2).clamp(1, 20) }

pub fn norm(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c { '(' | '[' => depth += 1, ')' | ']' => { if depth > 0 { depth -= 1 } } _ if depth == 0 => { if c.is_alphanumeric() { out.extend(c.to_lowercase()) } } _ => {} }
    }
    out
}
fn lead_artist(a: &str) -> &str {
    let lower = a.to_lowercase();
    let cut = [",", ";", " feat", " ft.", " & ", " x ", " with "].iter().filter_map(|m| lower.find(m)).min().unwrap_or(a.len());
    a.get(..cut).unwrap_or(a)
}
pub fn song_id(isrc: &str, artist: &str, title: &str) -> String {
    let i: String = isrc.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
    if i.len() == 12 { format!("isrc:{i}") } else { format!("t:{}|{}", norm(lead_artist(artist)), norm(title)) }
}

pub fn own_report(db: &Connection, start: i64) -> Res<Value> {
    let node = federation::node(db)?;
    let min = min_listeners(db);
    let mut st = db.prepare("SELECT l.user_id, r.id, COALESCE(r.title,''), COALESCE(r.artist,''), COALESCE(r.isrc,''), COUNT(*), COALESCE(r.genre,'') \
        FROM play_log l JOIN recordings r ON r.id=l.recording_id \
        WHERE l.at>=?1 AND l.at<?2 AND l.user_id IN (SELECT user_id FROM user_prefs WHERE key='network_charts' AND value='on') \
        GROUP BY l.user_id, r.id")?;
    struct Acc { per_user: HashMap<i64, i64>, label: (i64, i64, String, String, String) }
    let mut songs: BTreeMap<String, Acc> = BTreeMap::new();
    let rows = st.query_map(params![start, start + WEEK], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?, r.get::<_, String>(6)?)))?;
    for row in rows {
        let (user, rec, title, artist, isrc, n, genre) = row?;
        if title.trim().is_empty() { continue }
        let key = song_id(&isrc, &artist, &title);
        let a = songs.entry(key).or_insert(Acc { per_user: HashMap::new(), label: (-1, 0, String::new(), String::new(), String::new()) });
        *a.per_user.entry(user).or_insert(0) += n;
        if n > a.label.0 || (n == a.label.0 && rec < a.label.1) { a.label = (n, rec, title, artist, genre) }
    }
    let mut tracks: Vec<(i64, i64, String, String, String, String)> = songs.into_iter().filter_map(|(key, a)| {
        let listeners = a.per_user.len() as i64;
        if listeners < min { return None }
        let plays: i64 = a.per_user.values().map(|n| (*n).min(USER_CAP)).sum();
        Some((plays, listeners, key, a.label.2, a.label.3, a.label.4))
    }).collect();
    tracks.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    tracks.truncate(MAX_TRACKS);
    let name = if node.name.is_empty() { "Tessera".to_string() } else { node.name.clone() };
    Ok(json!({ "node_id": node.id, "start": start, "name": name, "region": node.region,
        "tracks": tracks.iter().map(|t| json!({ "id": t.2, "title": t.3, "artist": t.4, "genre": t.5, "plays": t.0, "listeners": t.1 })).collect::<Vec<_>>() }))
}

fn clean_report(v: &Value, node_id: &str, start: i64) -> Option<Value> {
    if v["node_id"].as_str()? != node_id || v["start"].as_i64()? != start { return None }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for t in v["tracks"].as_array()?.iter().take(MAX_TRACKS) {
        let (id, title, artist) = (t["id"].as_str()?, t["title"].as_str()?, t["artist"].as_str()?);
        let (plays, listeners) = (t["plays"].as_i64()?, t["listeners"].as_i64()?);
        if id.is_empty() || id.len() > 200 || title.len() > 300 || artist.len() > 300 || !seen.insert(id.to_string()) { continue }
        if listeners < 1 || plays < 1 || plays > listeners.saturating_mul(USER_CAP) { continue }
        let genre: String = t["genre"].as_str().unwrap_or("").chars().take(60).collect();
        out.push(json!({ "id": id, "title": title, "artist": artist, "genre": genre, "plays": plays, "listeners": listeners }));
    }
    let short = |k: &str, n: usize| v[k].as_str().unwrap_or("").chars().take(n).collect::<String>();
    Some(json!({ "node_id": node_id, "start": start, "name": short("name", 60), "region": short("region", 40), "tracks": out }))
}

fn valid_start(start: i64) -> bool { start == week_start(start) && start <= week_start(now()) && start >= week_start(now()) - 12 * WEEK }

pub fn serve(db: &Connection, body: &[u8]) -> (u16, Value) {
    let start = serde_json::from_slice::<Value>(body).ok().and_then(|v| v["start"].as_i64()).unwrap_or(-1);
    if !valid_start(start) { return (400, json!({ "error": "Bad week" })) }
    match own_report(db, start) { Ok(v) => (200, v), Err(e) => (500, json!({ "error": e.to_string() })) }
}

pub fn sync(db: &Db) -> Res<usize> {
    let (node, peers) = {
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        if !federation::enabled(&c) { return Ok(0) }
        let n = federation::node(&c)?;
        let mut st = c.prepare("SELECT url,node_id FROM federation_peers WHERE status='trusted'")?;
        let peers: Vec<(String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        (n, peers)
    };
    let this = week_start(now());
    let mut got = 0;
    for (url, pid) in peers {
        for start in [this, this - WEEK] {
            let reply = federation::send(&node, &url, &pid, "/federation/v1/charts", &json!({ "start": start }));
            let c = db.lock().unwrap_or_else(|e| e.into_inner());
            match reply {
                Ok(v) => match clean_report(&v, &pid, start) {
                    Some(clean) => {
                        c.execute("INSERT INTO fed_reports(node_id,start,body,fetched) VALUES(?,?,?,?) ON CONFLICT(node_id,start) DO UPDATE SET body=excluded.body, fetched=excluded.fetched",
                            params![pid, start, clean.to_string(), now()])?;
                        got += 1;
                    }
                    None => { let _ = c.execute("UPDATE federation_peers SET last_error='Sent a chart report that did not follow the rules' WHERE node_id=?", [&pid]); }
                },
                Err(e) => { let _ = c.execute("UPDATE federation_peers SET last_error=? WHERE node_id=?", params![e.to_string(), pid]); }
            }
        }
    }
    let c = db.lock().unwrap_or_else(|e| e.into_inner());
    c.execute("DELETE FROM fed_reports WHERE start < ?", [this - 12 * WEEK])?;
    c.execute("DELETE FROM fed_reports WHERE node_id NOT IN (SELECT node_id FROM federation_peers WHERE status='trusted')", [])?;
    Ok(got)
}

struct Tally { plays: i64, listeners: i64, servers: i64, genre: String, alt_genre: String, label: (i64, String, String, String) }

fn tally(reports: &[&Value]) -> BTreeMap<String, Tally> {
    let mut out: BTreeMap<String, Tally> = BTreeMap::new();
    for rep in reports {
        let node = rep["node_id"].as_str().unwrap_or("").to_string();
        for t in rep["tracks"].as_array().cloned().unwrap_or_default() {
            let id = t["id"].as_str().unwrap_or("").to_string();
            let (plays, listeners) = (t["plays"].as_i64().unwrap_or(0), t["listeners"].as_i64().unwrap_or(0));
            let e = out.entry(id).or_insert(Tally { plays: 0, listeners: 0, servers: 0, genre: String::new(), alt_genre: String::new(), label: (-1, String::new(), String::new(), String::new()) });
            let counted = plays.min(NODE_CAP);
            e.plays += counted; e.listeners += listeners; e.servers += 1;
            if counted > e.label.0 || (counted == e.label.0 && node < e.label.1) {
                e.label = (counted, node.clone(), t["title"].as_str().unwrap_or("").to_string(), t["artist"].as_str().unwrap_or("").to_string());
                e.genre = t["genre"].as_str().unwrap_or("").to_string();
            }
            let g = t["genre"].as_str().unwrap_or("").trim();
            if !g.is_empty() && (e.alt_genre.is_empty() || g < e.alt_genre.as_str()) { e.alt_genre = g.to_string() }
        }
    }
    for e in out.values_mut() { if e.genre.trim().is_empty() { e.genre = e.alt_genre.clone() } }
    out
}
fn ranked(t: BTreeMap<String, Tally>) -> Vec<(String, Tally)> {
    let mut list: Vec<(String, Tally)> = t.into_iter().collect();
    list.sort_by(|a, b| b.1.plays.cmp(&a.1.plays).then(b.1.listeners.cmp(&a.1.listeners)).then(a.0.cmp(&b.0)));
    list
}

fn reports_for(db: &Connection, start: i64) -> Res<(Vec<Value>, i64)> {
    let mut all = vec![own_report(db, start)?];
    let mut st = db.prepare("SELECT r.body, r.fetched FROM fed_reports r JOIN federation_peers p ON p.node_id=r.node_id WHERE p.status='trusted' AND r.start=? ORDER BY p.node_id")?;
    let mut updated = 0;
    for row in st.query_map([start], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (body, at) = row?;
        if let Ok(v) = serde_json::from_str::<Value>(&body) { all.push(v); updated = updated.max(at) }
    }
    Ok((all, updated))
}

fn in_scope(db: &Connection, scope: &str, own_id: &str, reports: &[Value]) -> Res<Vec<usize>> {
    let all = || (0..reports.len()).collect::<Vec<_>>();
    Ok(match scope.split_once(':') {
        None if scope == "node" => reports.iter().enumerate().filter(|(_, r)| r["node_id"] == own_id).map(|(i, _)| i).collect(),
        Some(("region", name)) => reports.iter().enumerate().filter(|(_, r)| r["region"].as_str() == Some(name)).map(|(i, _)| i).collect(),
        Some(("group", id)) => {
            let id: i64 = id.parse().map_err(|_| "Unknown community")?;
            let me: Option<i64> = db.query_row("SELECT include_me FROM federation_groups WHERE id=?", [id], |r| r.get(0)).ok();
            let me = me.ok_or("Unknown community")? != 0;
            let mut st = db.prepare("SELECT node_id FROM federation_group_members WHERE group_id=?")?;
            let members: HashSet<String> = st.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            reports.iter().enumerate().filter(|(_, r)| { let n = r["node_id"].as_str().unwrap_or(""); members.contains(n) || (me && n == own_id) }).map(|(i, _)| i).collect()
        }
        _ => all(),
    })
}

pub fn network_chart(db: &Connection, user: i64, last: bool, scope: &str, genre: &str, rising: bool) -> Res<Value> {
    let this = week_start(now());
    let start = if last { this - WEEK } else { this };
    let own_id = federation::node(db)?.id;
    let (reports, updated) = reports_for(db, start)?;
    let picked = in_scope(db, scope, &own_id, &reports)?;
    let chosen: Vec<&Value> = picked.iter().map(|i| &reports[*i]).collect();
    let mut t = tally(&chosen);
    let mut by_genre: BTreeMap<String, i64> = BTreeMap::new();
    for x in t.values() { if !x.genre.trim().is_empty() { *by_genre.entry(x.genre.trim().to_string()).or_insert(0) += x.plays } }
    let mut genres: Vec<(String, i64)> = by_genre.into_iter().collect();
    genres.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    genres.truncate(30);
    if !genre.is_empty() { t.retain(|_, x| x.genre.trim().eq_ignore_ascii_case(genre)) }
    let mut list: Vec<(String, Tally, Option<i64>)> = ranked(t).into_iter().map(|(k, x)| (k, x, None)).collect();
    if rising {
        let (before, _) = reports_for(db, start - WEEK)?;
        let before_picked = in_scope(db, scope, &own_id, &before)?;
        let prev = tally(&before_picked.iter().map(|i| &before[*i]).collect::<Vec<_>>());
        for e in list.iter_mut() { e.2 = Some(e.1.plays - prev.get(&e.0).map(|p| p.plays).unwrap_or(0)) }
        list.retain(|e| e.2.unwrap_or(0) > 0);
        list.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.plays.cmp(&a.1.plays)).then(a.0.cmp(&b.0)));
    }
    list.truncate(CHART_SIZE);
    let wanted: HashSet<&str> = list.iter().map(|(k, _, _)| k.as_str()).collect();
    let mut mine: HashMap<String, i64> = HashMap::new();
    if !wanted.is_empty() {
        let mut st = db.prepare("SELECT r.id, COALESCE(r.title,''), COALESCE(r.artist,''), COALESCE(r.isrc,'') FROM recordings r WHERE EXISTS(SELECT 1 FROM files f WHERE f.recording_id=r.id) ORDER BY r.id DESC")?;
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))? {
            let (id, t, a, i) = row?;
            let key = song_id(&i, &a, &t);
            if wanted.contains(key.as_str()) { mine.insert(key, id); }
        }
    }
    let tracks: Vec<Value> = list.iter().enumerate().map(|(i, (k, t, d))| json!({ "rank": i + 1, "id": k, "title": t.label.2, "artist": t.label.3, "genre": t.genre,
        "plays": t.plays, "listeners": t.listeners, "servers": t.servers, "gain": d, "mine": mine.get(k) })).collect();
    let servers: Vec<Value> = chosen.iter().map(|r| json!(r["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("A server"))).collect();
    let mut regions: Vec<String> = reports.iter().filter_map(|r| r["region"].as_str().filter(|x| !x.is_empty()).map(String::from)).collect();
    regions.sort(); regions.dedup();
    let mut scopes = vec![json!({ "id": "global", "name": "Everyone" }), json!({ "id": "node", "name": "This server" })];
    scopes.extend(regions.iter().map(|r| json!({ "id": format!("region:{r}"), "name": r })));
    scopes.extend(federation::groups(db)?.iter().map(|g| json!({ "id": format!("group:{}", g["id"]), "name": g["name"] })));
    Ok(json!({ "start": start, "last": last, "complete": last, "scope": scope, "genre": genre, "rising": rising, "scopes": scopes,
        "genres": genres.iter().map(|g| json!({ "name": g.0, "plays": g.1 })).collect::<Vec<_>>(),
        "servers": servers, "tracks": tracks, "updated": updated,
        "contributing": user_opted_in(db, user), "min_listeners": min_listeners(db), "user_cap": USER_CAP }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weeks_start_on_monday() {
        let t = 1_797_150_660; // 2026-12-13T08:31:00Z, a Sunday
        let s = week_start(t);
        assert_eq!(s % WEEK, 345_600); // epoch Thursday, so Mondays are 4 days into each 7-day cycle
        assert!(s <= t && t < s + WEEK);
        assert_eq!(week_start(s), s);
        assert_eq!(week_start(s + WEEK - 1), s);
    }
    #[test]
    fn same_song_same_id() {
        assert_eq!(song_id("", "Burna Boy feat. Ed Sheeran", "Last Last (Remix)"), song_id("", "burna boy", "LAST LAST"));
        assert_eq!(song_id("gb-abc-12-34567", "x", "y"), "isrc:GBABC1234567");
        assert_ne!(song_id("", "A", "Song"), song_id("", "B", "Song"));
    }
    #[test]
    fn reports_follow_the_rules() {
        let ok = json!({ "node_id": "n", "start": 0, "tracks": [
            { "id": "a", "title": "T", "artist": "A", "plays": 10, "listeners": 2 },
            { "id": "b", "title": "T", "artist": "A", "plays": 11, "listeners": 2 },
            { "id": "c", "title": "T", "artist": "A", "plays": 1, "listeners": 0 },
            { "id": "a", "title": "T", "artist": "A", "plays": 2, "listeners": 1 } ] });
        let c = clean_report(&ok, "n", 0).unwrap();
        assert_eq!(c["tracks"].as_array().unwrap().len(), 1);
        assert!(clean_report(&ok, "other", 0).is_none());
        assert!(clean_report(&ok, "n", 1).is_none());
    }
}
