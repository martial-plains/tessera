use crate::library::{self as lib, Res, Track};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::{collections::HashMap, env, path::PathBuf, process::Command, sync::Mutex, time::Duration};

pub fn base(var: &str, default: &str) -> String {
    env::var(var).unwrap_or_else(|_| default.into())
}

fn fetch(url: &str) -> Res<Value> {
    Ok(ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).build().get(url).call()?.into_json()?)
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() }
                      else { format!("%{b:02X}") }).collect()
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().into(),
        Value::Number(n) => n.to_string(),
        Value::Array(a) => a.first().map(text).unwrap_or_default(),
        _ => String::new(),
    }
}

fn seconds(s: &str) -> f64 {
    s.split(':').fold(0.0, |total, part| total * 60.0 + part.parse::<f64>().unwrap_or(0.0))
}

pub fn archive_item(input: &str) -> Res<(String, Vec<(String, Track)>)> {
    let input = input.trim().trim_end_matches('/');
    let id = input.split("/details/").last().unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Err("Paste an archive.org item link, like https://archive.org/details/NAME".into());
    }
    let root = base("CRATE_ARCHIVE_URL", "https://archive.org");
    let data = fetch(&format!("{root}/metadata/{id}"))?;
    let meta = &data["metadata"];
    let files = data["files"].as_array().ok_or("archive.org has no item with that name")?;
    let by_name: HashMap<String, &Value> = files.iter().map(|f| (text(&f["name"]), f)).collect();
    let mut tracks = Vec::new();
    for f in files {
        let name = text(&f["name"]);
        let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
        if !["mp3", "flac", "ogg", "m4a", "wav", "mp4", "m4v", "mov", "webm"].contains(&ext.as_str()) || text(&f["private"]) == "true" {
            continue;
        }
        let orig = by_name.get(&text(&f["original"])).copied().unwrap_or(f);
        let pick = |k: &str| { let a = text(&orig[k]); if a.is_empty() { text(&f[k]) } else { a } };
        let or = |a: String, b: String| if a.is_empty() { b } else { a };
        let stem = text(&orig["name"]);
        let stem = or(stem, name.clone());
        let stem = stem.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |x| x.0).to_string();
        tracks.push((format!("{root}/download/{id}/{}", encode(&name)), Track { release: String::new(), disc_title: String::new(),
            title: or(pick("title"), stem),
            artist: or(pick("artist"), or(pick("creator"), or(text(&meta["creator"]), "Unknown artist".into()))),
            album: or(pick("album"), text(&meta["title"])),
            genre: or(pick("genre"), String::new()),
            isrc: String::new(),
            mood: String::new(),
            track_number: 0,
            disc_number: 0,
            duration: seconds(&or(text(&f["length"]), text(&orig["length"]))),
            format: ext.to_uppercase(),
            lossless: ext == "flac" || ext == "wav",
            bits: 0,
            rate: 0,
            bitrate: (text(&f["bitrate"]).parse::<f64>().unwrap_or(0.0) * 1000.0) as u32,
        }));
    }
    if tracks.is_empty() {
        return Err("That item has no audio this app can use".into());
    }
    Ok((id.to_string(), tracks))
}

pub fn save_item(db: &Connection, id: &str, tracks: &[(String, Track)]) -> Res<()> {
    let tx = db.unchecked_transaction()?;
    let folder = format!("archive.org:{id}");
    db.execute("INSERT OR IGNORE INTO items VALUES(?)", [&folder])?;
    for (url, t) in tracks {
        lib::insert(db, url, &folder, 0.0, t)?;
    }
    tx.commit()?;
    Ok(())
}

static ARCHIVE_IMPORT: Mutex<(bool, String, usize, usize, Vec<String>)> = Mutex::new((false, String::new(), 0, 0, Vec::new()));

fn astate() -> std::sync::MutexGuard<'static, (bool, String, usize, usize, Vec<String>)> {
    ARCHIVE_IMPORT.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn archive_import_status() -> Value {
    let s = astate();
    json!({ "running": s.0, "text": s.1, "done": s.2, "total": s.3, "errors": s.4 })
}

fn archive_search_ids(query: &str, rows: usize, page: usize) -> Res<(usize, Vec<String>)> {
    let root = base("CRATE_ARCHIVE_URL", "https://archive.org");
    let data = fetch(&format!("{root}/advancedsearch.php?q={}&fl[]=identifier&sort[]=downloads+desc&rows={rows}&page={page}&output=json",
        encode(query)))?;
    let total = data["response"]["numFound"].as_u64().unwrap_or(0) as usize;
    let docs = data["response"]["docs"].as_array().cloned().unwrap_or_default();
    let ids = docs.iter().filter_map(|d| d["identifier"].as_str().map(String::from)).collect();
    Ok((total, ids))
}

pub fn start_archive_import(db_path: PathBuf, query: String, kind: &str) {
    let task_id;
    {
        let mut s = astate();
        if s.0 { return }
        task_id = match crate::tasks::start_with(&db_path, "archive_import", "Import Internet Archive", "Starting Internet Archive import", &json!({"kind":kind})) {
            Ok(id) => Some(id),
            Err(e) => { eprintln!("Could not record archive import task: {e}"); None }
        };
        *s = (true, "Starting…".into(), 0, 0, Vec::new());
    }
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(|| run_archive_import(&db_path, &query, task_id).map_err(|e| e.to_string()));
        let mut s = astate();
        s.0 = false;
        let result = result.unwrap_or_else(|_| Err("The import stopped unexpectedly".into()));
        match &result {
            Ok(()) => if s.4.is_empty() { s.1 = "Finished.".into() } else { s.1 = "Finished with some errors.".into() },
            Err(e) => { s.1 = e.clone(); s.4.push(e.clone()); }
        }
        if let Some(id) = task_id {
            let errors = s.4.clone();
            let cancelled = result.as_ref().is_err_and(|e| e == "Cancelled by administrator");
            let message = if cancelled { "Cancelled by administrator".to_string() } else if errors.is_empty() { "Internet Archive import completed".to_string() } else { errors.join("\n") };
            let status = if cancelled { "cancelled" }
                else if result.is_ok() && errors.is_empty() { "completed" } else { "failed" };
            crate::tasks::finish(&db_path, id, status, &message);
        }
    });
}

fn run_archive_import(db_path: &PathBuf, query: &str, task_id: Option<i64>) -> Res<()> {
    let (mut page, rows, mut total_seen) = (1usize, 100usize, 0usize);
    loop {
        let (total, ids) = archive_search_ids(query, rows, page)?;
        if ids.is_empty() { break }
        {
            let mut s = astate();
            if s.3 == 0 { s.3 = total; }
            s.1 = format!("Found {} items…", s.3.max(total));
        }
        for id in ids {
            if task_id.is_some_and(|id| crate::tasks::cancelled(db_path, id)) { return Err("Cancelled by administrator".into()) }
            total_seen += 1;
            {
                let mut s = astate();
                s.1 = format!("Adding {} ({} of {})", id, total_seen, s.3.max(total_seen));
                let message = s.1.clone();
                if let Some(task_id) = task_id { crate::tasks::update(db_path, task_id, &message); }
            }
            let db = lib::open(db_path)?;
            let already: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM items WHERE folder=?)", [format!("archive.org:{id}")], |r| r.get(0))?;
            if already {
                let mut s = astate(); s.2 += 1; continue;
            }
            match archive_item(&id) {
                Ok((real_id, tracks)) => {
                    if let Err(e) = save_item(&db, &real_id, &tracks) {
                        let mut s = astate(); s.4.push(format!("{id}: {e}"));
                    }
                }
                Err(e) => { let mut s = astate(); s.4.push(format!("{id}: {e}")); }
            }
            let mut s = astate();
            s.2 += 1;
        }
        if total_seen >= total { break }
        page += 1;
        if page > 200 { break; } // safety cap
    }
    Ok(())
}

pub fn archive_bulk_query(kind: &str) -> Option<&'static str> {
    match kind {
        "music" => Some("mediatype:(audio) AND (collection:(etree) OR collection:(audio_music) OR collection:(netlabels))"),
        "videos" | "music_videos" => Some("mediatype:(movies) AND collection:(musicvideobin)"),
        "podcasts" => Some("mediatype:(audio) AND collection:(podcasts)"),
        "all" => Some("(mediatype:(audio) AND (collection:(etree) OR collection:(audio_music) OR collection:(netlabels) OR collection:(podcasts))) OR (mediatype:(movies) AND collection:(musicvideobin))"),
        _ => None,
    }
}

pub fn chart(country: &str) -> Res<Vec<Value>> {
    if country.len() != 2 || !country.chars().all(|c| c.is_ascii_lowercase()) {
        return Err("Use a two-letter country code, such as tt, us or gb".into());
    }
    let root = base("CRATE_CHARTS_URL", "https://rss.marketingtools.apple.com");
    let data = fetch(&format!("{root}/api/v2/{country}/music/most-played/50/songs.json"))
        .map_err(|_| "Could not load the chart. Check your internet connection and try again.")?;
    let list = data["feed"]["results"].as_array().ok_or("No chart for that country")?;
    Ok(list.iter().map(|s| {
        let (title, artist) = (text(&s["name"]), text(&s["artistName"]));
        json!({ "key": lib::song_key(&artist, &title), "title": title, "artist": artist, "url": text(&s["url"]) })
    }).collect())
}

fn print_of(path: &str) -> Res<Vec<u32>> {
    let out = Command::new("fpcalc").args(["-raw", "-json", path]).output()
        .map_err(|_| "Audio matching needs Chromaprint. On a Mac: brew install chromaprint")?;
    let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    Ok(v["fingerprint"].as_array().map(|a| a.iter().filter_map(|n| n.as_u64().map(|n| n as u32)).collect()).unwrap_or_default())
}

fn similarity(a: &[u32], b: &[u32]) -> f64 {
    let mut best = 0.0f64;
    for shift in -10i32..=10 {
        let (x, y) = (&a[(shift.max(0) as usize).min(a.len())..], &b[((-shift).max(0) as usize).min(b.len())..]);
        let n = x.len().min(y.len());
        if n < 40 { continue }
        let different: u32 = x.iter().zip(y).map(|(p, q)| (p ^ q).count_ones()).sum();
        best = best.max(1.0 - f64::from(different) / (n as f64 * 32.0));
    }
    best
}

static MATCHING: Mutex<(bool, String, Vec<(i64, i64)>)> = Mutex::new((false, String::new(), Vec::new()));

fn state() -> std::sync::MutexGuard<'static, (bool, String, Vec<(i64, i64)>)> {
    MATCHING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn matching() -> Value {
    let s = state();
    json!({ "running": s.0, "text": s.1, "pairs": s.2 })
}

pub fn start_matching(db_path: PathBuf) {
    let task_id;
    {
        let mut s = state();
        if s.0 { return }
        task_id = match crate::tasks::start(&db_path, "matches", "Find duplicate recordings", "Starting audio comparison") {
            Ok(id) => Some(id),
            Err(e) => { eprintln!("Could not record duplicate search task: {e}"); None }
        };
        *s = (true, "Starting…".into(), Vec::new());
    }
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(|| find_matches(&db_path, task_id).map_err(|e| e.to_string()));
        let mut s = state();
        s.0 = false;
        let result = result.unwrap_or_else(|_| Err("The check stopped unexpectedly".into()));
        match &result {
            Ok(pairs) => { s.1 = if pairs.is_empty() { "No new matches found.".into() } else { String::new() }; s.2 = pairs.clone() }
            Err(e) => s.1 = e.clone(),
        }
        if let Some(id) = task_id {
            let message = match &result {
                Ok(pairs) => format!("Duplicate check completed; {} possible matches", pairs.len()),
                Err(e) => e.clone(),
            };
            let status = if result.as_ref().is_err_and(|e| e == "Cancelled by administrator") { "cancelled" }
                else if result.is_ok() { "completed" } else { "failed" };
            crate::tasks::finish(&db_path, id, status, &message);
        }
    });
}

fn find_matches(db_path: &PathBuf, task_id: Option<i64>) -> Res<Vec<(i64, i64)>> {
    let db = lib::open(db_path)?;
    let todo: Vec<(i64, String)> = db.prepare(
        "SELECT id, path FROM files WHERE folder NOT LIKE 'archive.org:%' AND folder NOT LIKE 'remote:%' AND id NOT IN (SELECT file_id FROM prints)")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for (i, (id, path)) in todo.iter().enumerate() {
        if task_id.is_some_and(|id| crate::tasks::cancelled(db_path, id)) { return Err("Cancelled by administrator".into()) }
        state().1 = format!("Listening to file {} of {}", i + 1, todo.len());
        let bytes: Vec<u8> = print_of(path)?.iter().flat_map(|n| n.to_le_bytes()).collect();
        db.execute("INSERT OR REPLACE INTO prints VALUES(?,?)", params![id, bytes])?;
    }
    state().1 = "Comparing…".into();
    let all: Vec<(i64, f64, Vec<u32>)> = db.prepare(
        "SELECT r.id, r.duration, p.data FROM prints p JOIN files f ON f.id=p.file_id \
         JOIN recordings r ON r.id=f.recording_id ORDER BY r.duration")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Vec<u8>>(2)?
            .chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())))?
        .collect::<Result<_, _>>()?;
    let mut pairs = Vec::new();
    for (i, a) in all.iter().enumerate() {
        if task_id.is_some_and(|id| crate::tasks::cancelled(db_path, id)) { return Err("Cancelled by administrator".into()) }
        for b in all[i + 1..].iter().take_while(|b| b.1 - a.1 <= 3.0) {
            let pair = (a.0.min(b.0), a.0.max(b.0));
            if a.0 != b.0 && pairs.len() < 50 && !pairs.contains(&pair) && similarity(&a.2, &b.2) > 0.9 {
                pairs.push(pair);
            }
        }
    }
    Ok(pairs)
}
