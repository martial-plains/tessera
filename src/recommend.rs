use crate::library::{self as lib, Res};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const STATION_LENGTH: usize = 200;

#[derive(Default, Clone)]
pub struct Song {
    pub id: i64,
    pub artist: String,
    pub genres: Vec<String>,
    pub moods: Vec<String>,
    pub plays: i64,
    pub skips: i64,
    pub favourite: bool,
    pub in_library: bool,
    pub disliked: bool,
    pub idle: Option<f64>,
}

#[derive(Default)]
struct Taste { artists: HashMap<String, f64>, genres: HashMap<String, f64>, moods: HashMap<String, f64> }

fn liking(s: &Song) -> f64 {
    let recent = match s.idle { Some(d) if d < 14.0 => 1.5, Some(d) if d < 60.0 => 1.2, _ => 1.0 };
    (1.0 + s.plays as f64).ln() * recent + if s.favourite { 3.0 } else { 0.0 } + if s.in_library { 0.5 } else { 0.0 }
        - 0.7 * s.skips as f64
}

fn taste(songs: &[Song]) -> Taste {
    let mut t = Taste::default();
    for s in songs {
        let w = if s.disliked { -2.0 } else { liking(s) };
        if w == 0.0 { continue }
        if !s.artist.is_empty() { *t.artists.entry(s.artist.clone()).or_default() += w }
        for g in &s.genres { *t.genres.entry(g.clone()).or_default() += w }
        for m in &s.moods { *t.moods.entry(m.clone()).or_default() += w }
    }
    for map in [&mut t.artists, &mut t.genres, &mut t.moods] {
        let top = map.values().cloned().fold(0.0, f64::max);
        if top > 0.0 { for v in map.values_mut() { *v = (*v / top).max(-0.5) } }
    }
    t
}

fn affinity(t: &Taste, s: &Song) -> f64 {
    let best = |map: &HashMap<String, f64>, keys: &[String]| keys.iter().filter_map(|k| map.get(k)).cloned().fold(0.0, f64::max);
    2.0 * t.artists.get(&s.artist).cloned().unwrap_or(0.0) + 1.5 * best(&t.genres, &s.genres) + best(&t.moods, &s.moods)
}

fn chance(day: i64, id: i64) -> f64 {
    let mut x = (day as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (id as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 31;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    (x >> 40) as f64 / (1u64 << 24) as f64
}

fn spread<'a>(mut scored: Vec<(f64, &'a Song)>, length: usize) -> Vec<&'a Song> {
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut waiting: std::collections::VecDeque<&Song> = scored.into_iter().map(|x| x.1).collect();
    let mut out: Vec<&Song> = Vec::new();
    while out.len() < length && !waiting.is_empty() {
        let at = waiting.iter().take(40).position(|s| out.last().is_none_or(|l| l.artist != s.artist)).unwrap_or(0);
        if let Some(s) = waiting.remove(at) { out.push(s) }
    }
    out
}

pub fn station(songs: &[Song], id: &str, day: i64) -> Vec<i64> {
    let t = taste(songs);
    let (kind, name) = id.split_once(':').unwrap_or((id, ""));
    let seed = (kind == "song").then(|| songs.iter().find(|s| Some(s.id) == name.parse().ok())).flatten();
    let artist = seed.map_or(name, |s| s.artist.as_str());
    let near: HashSet<&String> = songs.iter()
        .filter(|s| match seed { Some(x) => s.id == x.id, None => kind == "artist" && s.artist == artist })
        .flat_map(|s| s.genres.iter().chain(&s.moods)).collect();
    let scored = songs.iter().filter(|s| !s.disliked).filter_map(|s| {
        let a = affinity(&t, s);
        let rested = if s.idle.is_some_and(|d| d < 0.2) { -1.5 } else { 0.0 };
        let mix = 1.6 * chance(day, s.id) + rested - 0.4 * s.skips.min(5) as f64;
        let score = match kind {
            "me" => (a > 0.0).then_some(a + 0.4 * liking(s).min(4.0)),
            "discovery" => (s.plays == 0 && !s.favourite).then_some(a),
            "genre" => s.genres.iter().any(|g| g == name).then_some(a),
            "mood" => s.moods.iter().any(|m| m == name).then_some(a),
            "artist" | "song" => {
                let shared = s.genres.iter().chain(&s.moods).filter(|g| near.contains(g)).count();
                if seed.is_some_and(|x| x.id == s.id) { Some(100.0) }
                else if !artist.is_empty() && s.artist == artist { Some(2.5 + 0.2 * a) }
                else { (shared > 0).then(|| 1.0 + 0.5 * shared.min(3) as f64 + 0.3 * a) }
            }
            _ => None,
        }?;
        Some((score + mix, s))
    }).collect();
    spread(scored, STATION_LENGTH).iter().map(|s| s.id).collect()
}

fn recommended(songs: &[Song], day: i64) -> Vec<i64> {
    let t = taste(songs);
    let scored = songs.iter().filter(|s| !s.disliked && s.plays == 0 && !s.favourite && s.skips < 2)
        .filter_map(|s| { let a = affinity(&t, s); (a > 0.0).then(|| (a + 0.8 * chance(day, s.id), s)) }).collect();
    let mut each: HashMap<&str, usize> = HashMap::new();
    spread(scored, STATION_LENGTH).into_iter()
        .filter(|s| { let n = each.entry(s.artist.as_str()).or_default(); *n += 1; *n <= 2 })
        .take(30).map(|s| s.id).collect()
}

fn top(map: &HashMap<String, f64>, count: usize, enough: impl Fn(&str) -> bool) -> Vec<String> {
    let mut all: Vec<_> = map.iter().filter(|(k, v)| **v > 0.0 && k.as_str() != "Unknown" && enough(k)).collect();
    all.sort_by(|a, b| b.1.total_cmp(a.1).then(a.0.cmp(b.0)));
    all.into_iter().take(count).map(|(k, _)| k.clone()).collect()
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
}

pub fn everything(songs: &[Song], day: i64) -> Value {
    let mut t = taste(songs);
    let learned = songs.iter().any(|s| s.plays > 0 || s.favourite);
    if !learned {
        for s in songs { for g in &s.genres { *t.genres.entry(g.clone()).or_default() += 1.0 } }
    }
    let mut picks: Vec<(String, String, String)> = Vec::new();
    if learned {
        picks.push(("me".into(), "Your station".into(), "Built from what you play and love".into()));
        picks.push(("discovery".into(), "Discovery station".into(), "Songs you have not played".into()));
    }
    for a in top(&t.artists, 3, |a| songs.iter().filter(|s| s.artist == a).count() > 1) {
        picks.push((format!("artist:{a}"), format!("{a} station"), format!("{a} and similar")));
    }
    for g in top(&t.genres, 3, |g| songs.iter().filter(|s| s.genres.iter().any(|x| x == g)).count() > 2) {
        picks.push((format!("genre:{g}"), format!("{g} station"), format!("The {g} you are likely to enjoy")));
    }
    for m in top(&t.moods, 2, |m| songs.iter().filter(|s| s.moods.iter().any(|x| x == m)).count() > 2) {
        picks.push((format!("mood:{m}"), format!("{} station", capital(&m)), format!("Songs tagged {m}")));
    }
    let stations: Vec<Value> = picks.into_iter().filter_map(|(id, name, about)| {
        let list = station(songs, &id, day);
        (list.len() > 2).then(|| json!({ "id": id, "name": name, "about": about, "songs": list }))
    }).collect();
    json!({ "learned": learned, "stations": stations, "recommended": recommended(songs, day), "mixes": daily_mixes(songs, day)["mixes"] })
}

pub fn daily_mixes(songs: &[Song], day: i64) -> Value {
    let mut pool: Vec<Song> = songs.iter().filter(|s| (s.in_library || s.plays > 0 || s.favourite) && !s.disliked).cloned().collect();
    if pool.len() < 20 { pool = songs.iter().filter(|s| !s.disliked).cloned().collect() }
    let mut t = taste(&pool);
    if !pool.iter().any(|s| s.plays > 0 || s.favourite) { for s in &pool { for g in &s.genres { *t.genres.entry(g.clone()).or_default() += 1.0 } } }
    let mut mixes: Vec<Value> = Vec::new();
    let mut used: HashSet<i64> = HashSet::new();
    let mut add = |name: &str, about: String, list: Vec<i64>, mixes: &mut Vec<Value>| {
        let list: Vec<i64> = list.into_iter().take(50).collect();
        if list.len() >= 5 { used.extend(&list); mixes.push(json!({"id": format!("mix{}", mixes.len() + 1), "name": name, "about": about, "songs": list})) }
    };
    for g in top(&t.genres, 3, |g| pool.iter().filter(|s| s.genres.iter().any(|x| x == g)).count() >= 5) {
        let list = station(&pool, &format!("genre:{g}"), day);
        add(&format!("Mix {}", mixes.len() + 1), g, list, &mut mixes);
    }
    if mixes.len() < 3 {
        for m in top(&t.moods, 2, |m| pool.iter().filter(|s| s.moods.iter().any(|x| x == m)).count() >= 5) {
            if mixes.len() >= 3 { break }
            let list = station(&pool, &format!("mood:{m}"), day);
            add(&format!("Mix {}", mixes.len() + 1), capital(&m), list, &mut mixes);
        }
    }
    let mut old: Vec<(f64, &Song)> = pool.iter().filter(|s| s.plays > 0 && s.idle.unwrap_or(0.0) > 30.0)
        .map(|s| (liking(s) + 1.2 * chance(day, s.id), s)).collect();
    if old.len() >= 5 {
        old.sort_by(|a, b| b.0.total_cmp(&a.0));
        let list = spread(old, 50).iter().map(|s| s.id).collect();
        add(&format!("Mix {}", mixes.len() + 1), "Old favourites".into(), list, &mut mixes);
    } else if mixes.len() < 4 {
        let list = station(&pool, "discovery", day);
        add(&format!("Mix {}", mixes.len() + 1), "Not played yet".into(), list, &mut mixes);
    }
    json!({"day": day, "mixes": mixes})
}

pub fn load(db: &Connection, user: i64) -> Res<(Vec<Song>, i64)> {
    let mut mine = HashMap::new();
    for r in lib::rows(db, &format!("SELECT *, julianday('now')-julianday(last_played,'unixepoch') AS idle FROM user_songs WHERE user_id={user}"))? {
        mine.insert(r["recording_id"].as_i64().unwrap_or(0), r);
    }
    let mut moods: HashMap<i64, Vec<String>> = HashMap::new();
    for table in ["moods".to_string(), format!("user_moods WHERE user_id={user}")] {
        for r in lib::rows(db, &format!("SELECT recording_id, mood FROM {table}"))? {
            let list = moods.entry(r["recording_id"].as_i64().unwrap_or(0)).or_default();
            let mood = r["mood"].as_str().unwrap_or("").to_string();
            if !list.contains(&mood) { list.push(mood) }
        }
    }
    let songs = lib::rows(db, &format!("SELECT id, artist, genre FROM recordings WHERE id IN \
        (SELECT recording_id FROM files WHERE owner_id IS NULL OR owner_id={user})"))?.into_iter().map(|r| {
        let id = r["id"].as_i64().unwrap_or(0);
        let own = mine.get(&id);
        let n = |k: &str| own.and_then(|m| m.get(k)).and_then(Value::as_i64).unwrap_or(0);
        Song {
            id,
            artist: r["artist"].as_str().unwrap_or("").to_string(),
            genres: r["genre"].as_str().unwrap_or("").split([';', '/', ',']).map(str::trim).filter(|g| !g.is_empty()).map(String::from).collect(),
            moods: moods.remove(&id).unwrap_or_default(),
            plays: n("plays"), skips: n("skips"),
            favourite: n("favourite") != 0, in_library: n("in_library") != 0, disliked: n("disliked") != 0,
            idle: own.and_then(|m| m.get("idle")).and_then(Value::as_f64),
        }
    }).collect();
    let day = db.query_row("SELECT CAST(julianday('now','localtime') AS INTEGER)", [], |r| r.get(0))?;
    Ok((songs, day))
}

fn matches_rule(song:&Song, rules:&Value)->bool{
    let genre=rules["genre"].as_str().unwrap_or("").trim().to_lowercase();
    let artist=rules["artist"].as_str().unwrap_or("").trim().to_lowercase();
    let mood=rules["mood"].as_str().unwrap_or("").trim().to_lowercase();
    let min_plays=rules["min_plays"].as_i64().unwrap_or(0);
    let max_plays=rules["max_plays"].as_i64().unwrap_or(i64::MAX);
    let never=rules["never_played"].as_bool().unwrap_or(false);
    let favourite=rules["favourite"].as_bool().unwrap_or(false);
    let in_library=rules["in_library"].as_bool().unwrap_or(false);
    let not_played_days=rules["not_played_days"].as_i64().unwrap_or(0);
    if !genre.is_empty() && !song.genres.iter().any(|g| g.to_lowercase().contains(&genre)) { return false }
    if !artist.is_empty() && !song.artist.to_lowercase().contains(&artist) { return false }
    if !mood.is_empty() && !song.moods.iter().any(|m| m.to_lowercase().contains(&mood)) { return false }
    if song.plays < min_plays || song.plays > max_plays { return false }
    if never && song.plays>0 { return false }
    if favourite && !song.favourite { return false }
    if in_library && !song.in_library { return false }
    if not_played_days>0 && song.idle.unwrap_or(-1.0) < not_played_days as f64 { return false }
    true
}
pub fn filtered_songs_for_user(db: &Connection, user: i64, rules:&Value) -> Res<Vec<i64>> {
    let (songs, _) = load(db, user)?;
    Ok(songs.into_iter().filter(|s| matches_rule(s,rules)).map(|s| s.id).collect())
}
pub fn insights(db: &Connection, user: i64) -> Res<Value> {
    let (songs, _) = load(db, user)?;
    let total_plays:i64=songs.iter().map(|s| s.plays).sum();
    let played:Vec<&Song>=songs.iter().filter(|s| s.plays>0 || s.idle.is_some()).collect();
    let mut artists:HashMap<String,i64>=HashMap::new(); let mut genres:HashMap<String,i64>=HashMap::new();
    for s in &played { *artists.entry(s.artist.clone()).or_default()+=s.plays.max(1); for g in &s.genres { *genres.entry(g.clone()).or_default()+=s.plays.max(1); } }
    let mut top_artists:Vec<_>=artists.into_iter().collect(); top_artists.sort_by(|a,b| b.1.cmp(&a.1)); top_artists.truncate(10);
    let mut top_genres:Vec<_>=genres.into_iter().collect(); top_genres.sort_by(|a,b| b.1.cmp(&a.1)); top_genres.truncate(10);
    let rediscover=songs.iter().filter(|s| s.plays>0 && s.idle.unwrap_or(999.0)>45.0).take(20).map(|s| s.id).collect::<Vec<_>>();
    Ok(json!({"total_plays":total_plays,"heard_tracks":played.len(),"top_artists":top_artists.into_iter().map(|(name,plays)|json!({"name":name,"plays":plays})).collect::<Vec<_>>(),"top_genres":top_genres.into_iter().map(|(name,plays)|json!({"name":name,"plays":plays})).collect::<Vec<_>>(),"rediscover":rediscover}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: i64, artist: &str, genre: &str, plays: i64) -> Song {
        Song { id, artist: artist.into(), genres: vec![genre.into()], plays, ..Default::default() }
    }

    #[test]
    fn leans_towards_what_you_play() {
        let mut all = vec![song(1, "Kes", "Soca", 20), song(2, "Kes", "Soca", 0), song(3, "Bunji", "Soca", 0), song(4, "Miles", "Jazz", 0)];
        all.push(Song { disliked: true, ..song(5, "Kes", "Soca", 0) });
        let r = recommended(&all, 1);
        assert_eq!(r.len(), 2);
        assert!(r.contains(&2) && r.contains(&3));
        let s = station(&all, "artist:Kes", 1);
        assert!(s.contains(&1) && s.contains(&3) && !s.contains(&4) && !s.contains(&5));
        assert_eq!(station(&all, "song:4", 1), vec![4]);
        assert_eq!(station(&all, "genre:Jazz", 1), vec![4]);
        assert_eq!(everything(&[], 1)["stations"], json!([]));
    }
}
