use lofty::{file::FileType, prelude::*, probe::Probe, tag::ItemKey};
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{json, Map, Value};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{atomic::{AtomicUsize, Ordering::Relaxed}, mpsc, LazyLock, Mutex}, time::UNIX_EPOCH};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;
const AUDIO: &[&str] = &["mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "aif", "aiff", "wma", "mp4", "m4v", "mov", "webm"];
const VIDEO: &[&str] = &["mp4", "m4v", "mov", "webm"];

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS folders(path TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS recordings(
  id INTEGER PRIMARY KEY, title TEXT, artist TEXT, album TEXT, genre TEXT,
  duration REAL, key TEXT, song_key TEXT, isrc TEXT,
  in_library INTEGER DEFAULT 0, plays INTEGER DEFAULT 0, pinned INTEGER,
  release_date TEXT NOT NULL DEFAULT '', composer TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS files(
  id INTEGER PRIMARY KEY, path TEXT UNIQUE, folder TEXT, recording_id INTEGER,
  format TEXT, lossless INTEGER, bits INTEGER, rate INTEGER, bitrate INTEGER,
  album TEXT, mtime REAL, track_number INTEGER DEFAULT 0, disc_number INTEGER DEFAULT 0,
  owner_id INTEGER, bytes INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS items(folder TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS playlists(id INTEGER PRIMARY KEY, name TEXT);
CREATE TABLE IF NOT EXISTS entries(id INTEGER PRIMARY KEY, playlist_id INTEGER, recording_id INTEGER);
CREATE TABLE IF NOT EXISTS playlist_meta(playlist_id INTEGER PRIMARY KEY, description TEXT NOT NULL DEFAULT '', smart_rules TEXT,
  folder TEXT NOT NULL DEFAULT '', is_public INTEGER NOT NULL DEFAULT 0, share_code TEXT, updated INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS playlist_versions(id INTEGER PRIMARY KEY AUTOINCREMENT, playlist_id INTEGER NOT NULL, saved INTEGER NOT NULL,
  snapshot TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS playlist_collaborators(playlist_id INTEGER NOT NULL, user_id INTEGER NOT NULL, role TEXT NOT NULL DEFAULT 'edit',
  PRIMARY KEY(playlist_id,user_id));
CREATE TABLE IF NOT EXISTS follows(follower_id INTEGER NOT NULL, user_id INTEGER NOT NULL, PRIMARY KEY(follower_id,user_id));
CREATE TABLE IF NOT EXISTS notifications(id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL, kind TEXT NOT NULL,
  text TEXT NOT NULL, created INTEGER NOT NULL, seen INTEGER NOT NULL DEFAULT 0, link TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS listening_journal(id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL, created INTEGER NOT NULL,
  kind TEXT NOT NULL, ref_id TEXT NOT NULL DEFAULT '', title TEXT NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS moods(recording_id INTEGER, mood TEXT, UNIQUE(recording_id, mood));
CREATE TABLE IF NOT EXISTS prints(file_id INTEGER PRIMARY KEY, data BLOB);
CREATE TABLE IF NOT EXISTS feeds(url TEXT PRIMARY KEY, title TEXT);
CREATE TABLE IF NOT EXISTS episodes(id INTEGER PRIMARY KEY, feed TEXT, guid TEXT, title TEXT, date TEXT,
  url TEXT, video INTEGER, position REAL DEFAULT 0, played INTEGER DEFAULT 0, UNIQUE(feed, guid));
CREATE TABLE IF NOT EXISTS stations(url TEXT PRIMARY KEY, name TEXT, detail TEXT);
CREATE TABLE IF NOT EXISTS task_runs(
  id INTEGER PRIMARY KEY AUTOINCREMENT, task TEXT NOT NULL, label TEXT NOT NULL,
  status TEXT NOT NULL, message TEXT NOT NULL, started INTEGER NOT NULL, finished INTEGER,
  args TEXT NOT NULL DEFAULT '{}', cancel_requested INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS recording_key ON recordings(key);
CREATE INDEX IF NOT EXISTS file_recording ON files(recording_id);
";

pub fn open(path: &Path) -> Res<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_secs(30))?;
    db.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
    db.execute_batch(SCHEMA)?;
    db.execute_batch(crate::users::SCHEMA)?;
    db.execute_batch(crate::providers::SCHEMA)?;
    db.execute_batch(crate::soloist::SCHEMA)?;
    db.execute_batch(crate::ops::SCHEMA)?;
    db.execute_batch(crate::stories::SCHEMA)?;
    db.execute_batch(crate::genres::SCHEMA)?;
    db.execute_batch(crate::sound::SCHEMA)?;
    let _ = db.execute("ALTER TABLE providers ADD COLUMN config TEXT", []);
    let _ = db.execute("ALTER TABLE playlists ADD COLUMN user_id INTEGER", []);
    let _ = db.execute("ALTER TABLE playlists ADD COLUMN description TEXT NOT NULL DEFAULT ''", []);
    let _ = db.execute("ALTER TABLE playlists ADD COLUMN smart_rules TEXT", []);
    let _ = db.execute("ALTER TABLE playlists ADD COLUMN folder TEXT NOT NULL DEFAULT ''", []);
    let _ = db.execute("ALTER TABLE playlists ADD COLUMN is_public INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE playlists ADD COLUMN share_code TEXT", []);
    let _ = db.execute("ALTER TABLE playlists ADD COLUMN updated INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE episodes ADD COLUMN transcript TEXT", []);
    let _ = db.execute("ALTER TABLE users ADD COLUMN layout TEXT", []);
    let _ = db.execute("UPDATE server SET value='Tessera' WHERE key='name' AND value='Crate'", []);
    let _ = db.execute("ALTER TABLE users ADD COLUMN library_quota INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE users ADD COLUMN stream_limit INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE users ADD COLUMN storage_quota INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE users ADD COLUMN totp_secret TEXT NOT NULL DEFAULT ''", []);
    let _ = db.execute("ALTER TABLE users ADD COLUMN totp_pending TEXT NOT NULL DEFAULT ''", []);
    let _ = db.execute("ALTER TABLE users ADD COLUMN totp_enabled INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE users ADD COLUMN role_id INTEGER REFERENCES roles(id) ON DELETE SET NULL", []);
    let _ = db.execute("ALTER TABLE progress ADD COLUMN at INTEGER", []);
    for column in ["feeds ADD COLUMN author TEXT", "feeds ADD COLUMN about TEXT", "feeds ADD COLUMN image TEXT",
                   "episodes ADD COLUMN about TEXT", "episodes ADD COLUMN seconds INTEGER",
                   "episodes ADD COLUMN transcript_type TEXT", "episodes ADD COLUMN season INTEGER", "episodes ADD COLUMN number INTEGER",
                   "episodes ADD COLUMN kind TEXT", "episodes ADD COLUMN explicit INTEGER", "episodes ADD COLUMN image TEXT",
                   "episodes ADD COLUMN notes TEXT", "episodes ADD COLUMN chapters TEXT", "episodes ADD COLUMN people TEXT", "episodes ADD COLUMN has_chapters INTEGER"] {
        let _ = db.execute(&format!("ALTER TABLE {column}"), []);
    }
    for column in crate::users::DETAILS {
        let _ = db.execute(&format!("ALTER TABLE users ADD COLUMN {column} TEXT NOT NULL DEFAULT ''"), []);
    }
    let _ = db.execute("ALTER TABLE entries ADD COLUMN position INTEGER", []);
    let _ = db.execute("ALTER TABLE entries ADD COLUMN remote TEXT", []);
    let _ = db.execute("ALTER TABLE user_songs ADD COLUMN last_played INTEGER", []);
    let _ = db.execute("ALTER TABLE user_stations ADD COLUMN logo TEXT NOT NULL DEFAULT ''", []);
    let _ = db.execute("ALTER TABLE user_songs ADD COLUMN skips INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE files ADD COLUMN track_number INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE files ADD COLUMN disc_number INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE files ADD COLUMN disc_title TEXT NOT NULL DEFAULT ''", []);
    let _ = db.execute("ALTER TABLE files ADD COLUMN owner_id INTEGER", []);
    let _ = db.execute("ALTER TABLE files ADD COLUMN bytes INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute("ALTER TABLE task_runs ADD COLUMN args TEXT NOT NULL DEFAULT '{}'", []);
    let _ = db.execute("ALTER TABLE task_runs ADD COLUMN cancel_requested INTEGER NOT NULL DEFAULT 0", []);
    let _ = db.execute_batch("CREATE TABLE IF NOT EXISTS user_downloads(user_id INTEGER NOT NULL,file_id INTEGER NOT NULL,
      recording_id INTEGER NOT NULL,bytes INTEGER NOT NULL DEFAULT 0,downloaded_at INTEGER NOT NULL,
      PRIMARY KEY(user_id,file_id));");
    let _ = db.execute("ALTER TABLE recordings ADD COLUMN release_date TEXT NOT NULL DEFAULT ''", []);
    let _ = db.execute("ALTER TABLE recordings ADD COLUMN composer TEXT NOT NULL DEFAULT ''", []);
    if db.execute("ALTER TABLE recordings ADD COLUMN added INTEGER", []).is_ok() {
        db.execute("UPDATE recordings SET added=(SELECT CAST(max(mtime) AS INTEGER) FROM files WHERE recording_id=recordings.id)", [])?;
    }
    if db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 0 {
        db.execute_batch("INSERT OR IGNORE INTO providers(kind,name) VALUES('music','Filesystem (local disk)'),('music','Filesystem (remote share)'),
            ('music','Internet Archive'),('music','RadioBrowser'),('music','Podcast RSS feed'); PRAGMA user_version=1;")?;
    }
    Ok(db)
}

fn norm(s: &str) -> String {
    let flat: String = s.nfkd().filter(|c| !is_combining_mark(*c)).collect::<String>()
        .to_lowercase().replace('&', " and ");
    flat.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn tag_number(value: &str) -> u32 {
    value.split('/').next().unwrap_or("").trim().parse().unwrap_or(0)
}

const VARIANT: &str = "(live|remix|mix|edit|remaster(ed)?|acoustic|instrumental|demo|version|karaoke|clean|explicit|mono|stereo)";
static BRACKET: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)[\(\[][^\)\]]*\b{VARIANT}\b[^\)\]]*[\)\]]")).unwrap());
static DASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)\s-\s[^-]*\b{VARIANT}\b.*$")).unwrap());

fn base_title(title: &str) -> String {
    let t = BRACKET.replace_all(title, "");
    let n = norm(&DASH.replace(&t, ""));
    if n.is_empty() { norm(title) } else { n }
}

pub struct Track {
    pub title: String, pub artist: String, pub album: String, pub genre: String, pub isrc: String,
    pub mood: String, pub duration: f64, pub release: String,
    pub track_number: u32, pub disc_number: u32, pub disc_title: String,
    pub format: String, pub lossless: bool, pub bits: u8, pub rate: u32, pub bitrate: u32,
}

static OFFICIAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*[\(\[][^\)\]]*\b(official|music video|video)\b[^\)\]]*[\)\]]").unwrap());

fn video_track(path: &Path, ext: &str) -> Track {
    let tagged = read_audio_tags(path).ok();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let (mut artist, mut title) = match stem.split_once(" - ") {
        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
        None => ("Unknown artist".to_string(), stem.clone()),
    };
    let mut t = Track { release: String::new(), disc_title: String::new(), title: String::new(), artist: String::new(), album: String::new(), genre: String::new(),
        isrc: String::new(), mood: String::new(), duration: 0.0, track_number: 0, disc_number: 0, format: ext.to_uppercase(),
        lossless: false, bits: 0, rate: 0, bitrate: 0 };
    if let Some(a) = tagged {
        if a.artist != "Unknown artist" { artist = a.artist; if a.title != stem { title = a.title } }
        (t.album, t.genre, t.mood, t.duration) = (a.album, a.genre, a.mood, a.duration);
    }
    t.title = OFFICIAL.replace_all(&title, "").trim().to_string();
    t.artist = artist;
    t
}

fn release_of(s: &str) -> String {
    let t: String = s.trim().chars().take(10).collect();
    let ok = t.len() >= 4 && t[..4].chars().all(|c| c.is_ascii_digit()) && t[..4].parse::<u32>().is_ok_and(|y| (1900..=2100).contains(&y));
    if ok { t } else { String::new() }
}

pub fn backfill_years(db_path: std::path::PathBuf) {
    std::thread::spawn(move || {
        let Ok(db) = Connection::open(&db_path) else { return };
        let _ = db.busy_timeout(std::time::Duration::from_secs(10));
        let done: Option<String> = db.query_row("SELECT value FROM server WHERE key='years_scanned'", [], |r| r.get(0)).optional().ok().flatten();
        if done.is_some() { return }
        let rows = rows(&db, "SELECT f.recording_id AS id, f.path AS path FROM files f JOIN recordings r ON r.id=f.recording_id \
            WHERE r.release_date='' AND f.path NOT LIKE '%://%' AND f.path LIKE '/%'").unwrap_or_default();
        for r in rows {
            let (Some(id), Some(path)) = (r["id"].as_i64(), r["path"].as_str()) else { continue };
            let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if !AUDIO.contains(&ext.as_str()) || VIDEO.contains(&ext.as_str()) { continue }
            if let Ok(t) = read_audio_tags(Path::new(path)) {
                if !t.release.is_empty() { let _ = db.execute("UPDATE recordings SET release_date=?1 WHERE id=?2 AND release_date=''", params![t.release, id]); }
            }
        }
        let _ = db.execute("INSERT OR REPLACE INTO server(key,value) VALUES('years_scanned','1')", []);
    });
}

fn read_tags(path: &Path) -> Res<Track> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if VIDEO.contains(&ext.as_str()) { Ok(video_track(path, &ext)) } else { read_audio_tags(path) }
}

pub fn read_uploaded_tags(path: &Path) -> Res<Track> { read_tags(path) }

fn read_audio_tags(path: &Path) -> Res<Track> {
    let file = Probe::open(path)?.guess_file_type()?.read()?;
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let get = |k: ItemKey| tag.and_then(|t| t.get_string(k)).unwrap_or("").trim().to_string();
    let or = |s: String, d: String| if s.is_empty() { d } else { s };
    let p = file.properties();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let alac = file.file_type() == FileType::Mp4 && p.bit_depth().is_some();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    Ok(Track {
        title: or(get(ItemKey::TrackTitle), stem),
        artist: or(get(ItemKey::TrackArtist), "Unknown artist".into()),
        album: get(ItemKey::AlbumTitle),
        genre: get(ItemKey::Genre),
        isrc: get(ItemKey::Isrc).to_uppercase().replace('-', ""),
        mood: get(ItemKey::Mood),
        release: release_of(&or(get(ItemKey::RecordingDate), get(ItemKey::Year))),
        track_number: tag_number(&get(ItemKey::TrackNumber)),
        disc_number: tag_number(&get(ItemKey::DiscNumber)),
        disc_title: get(ItemKey::SetSubtitle),
        duration: p.duration().as_secs_f64(),
        format: if alac { "ALAC".into() } else { ext.to_uppercase() },
        lossless: alac || ["flac", "wav", "aif", "aiff"].contains(&ext.as_str()),
        bits: p.bit_depth().unwrap_or(0),
        rate: p.sample_rate().unwrap_or(0),
        bitrate: p.audio_bitrate().unwrap_or(0) * 1000,
    })
}

pub fn song_key(artist: &str, title: &str) -> String {
    format!("{}|{}", norm(artist), base_title(title))
}

pub fn insert(db: &Connection, path: &str, folder: &str, mtime: f64, t: &Track) -> Res<()> {
    let genre = crate::genres::tidy(db, &t.genre);
    let artist = norm(&t.artist);
    let key = format!("{artist}|{}", norm(&t.title));
    let old: Option<i64> = db.query_row("SELECT recording_id FROM files WHERE path=?", [path], |r| r.get(0)).optional()?;
    let video = VIDEO.contains(&t.format.to_lowercase().as_str());
    const ONLY_VIDEO: &str = "NOT EXISTS(SELECT 1 FROM files f WHERE f.recording_id=recordings.id AND f.format NOT IN ('MP4','M4V','MOV','WEBM'))";
    let by_name: Option<i64> = if old.is_some() { None } else {
        let extra = if video { String::new() } else { format!(" AND {ONLY_VIDEO}") };
        db.query_row(&format!("SELECT id FROM recordings WHERE key=?{extra} LIMIT 1"), [&key], |r| r.get(0)).optional()?
    };
    if let (false, Some(id)) = (video, by_name) {
        db.execute("UPDATE recordings SET duration=?, album=?, title=? WHERE id=?", params![t.duration, t.album, t.title, id])?;
    }
    let found = match old.or(by_name) {
        Some(id) => Some(id),
        None => db.query_row(
            "SELECT id FROM recordings WHERE (key=?1 OR (isrc!='' AND isrc=?2)) AND abs(duration-?3)<=3 \
             AND (isrc='' OR ?2='' OR isrc=?2) LIMIT 1",
            params![key, t.isrc, t.duration], |r| r.get(0)).optional()?,
    };
    let rid = match found {
        Some(id) => {
            db.execute("UPDATE recordings SET genre=CASE WHEN genre='' THEN ?1 ELSE genre END, \
                        isrc=CASE WHEN isrc='' THEN ?2 ELSE isrc END, release_date=CASE WHEN release_date='' THEN ?4 ELSE release_date END WHERE id=?3", params![genre, t.isrc, id, t.release])?;
            id
        }
        None => {
            db.execute("INSERT INTO recordings(title,artist,album,genre,duration,key,song_key,isrc,added,release_date) VALUES(?,?,?,?,?,?,?,?,strftime('%s','now'),?)",
                params![t.title, t.artist, t.album, genre, t.duration, key,
                        format!("{artist}|{}", base_title(&t.title)), t.isrc, t.release])?;
            db.last_insert_rowid()
        }
    };
    for mood in t.mood.split([';', ',', '/']).map(str::trim).filter(|m| !m.is_empty()) {
        db.execute("INSERT OR IGNORE INTO moods VALUES(?,?)", params![rid, mood.to_lowercase()])?;
    }
    db.execute("INSERT INTO files(path,folder,recording_id,format,lossless,bits,rate,bitrate,album,mtime,track_number,disc_number,disc_title) \
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(path) DO UPDATE SET folder=excluded.folder, format=excluded.format, \
        lossless=excluded.lossless, bits=excluded.bits, rate=excluded.rate, bitrate=excluded.bitrate, \
        album=excluded.album, mtime=excluded.mtime, track_number=excluded.track_number, disc_number=excluded.disc_number, disc_title=excluded.disc_title",
        params![path, folder, rid, t.format, t.lossless, t.bits, t.rate, t.bitrate, t.album, mtime, t.track_number, t.disc_number, t.disc_title])?;
    Ok(())
}

pub fn prune(db: &Connection) -> Res<()> {
    db.execute_batch("DELETE FROM recordings WHERE in_library=0 AND id NOT IN (SELECT recording_id FROM files)
          AND id NOT IN (SELECT recording_id FROM entries WHERE recording_id IS NOT NULL)
          AND id NOT IN (SELECT recording_id FROM user_songs WHERE in_library=1);
        DELETE FROM user_songs WHERE recording_id NOT IN (SELECT id FROM recordings);
        DELETE FROM user_moods WHERE recording_id NOT IN (SELECT id FROM recordings);
        DELETE FROM lyrics WHERE recording_id NOT IN (SELECT id FROM recordings);
        DELETE FROM moods WHERE recording_id NOT IN (SELECT id FROM recordings);
        DELETE FROM prints WHERE file_id NOT IN (SELECT id FROM files);")?;
    Ok(())
}

pub fn folders(db: &Connection) -> Res<Vec<String>> {
    let mut q = db.prepare("SELECT path FROM folders")?;
    let list = q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(list)
}

#[derive(Default, Clone)]
pub struct Status { pub running: bool, pub again: bool, pub text: String, pub errors: Vec<String> }

static STATUS: Mutex<Status> = Mutex::new(Status { running: false, again: false, text: String::new(), errors: Vec::new() });

pub fn status() -> std::sync::MutexGuard<'static, Status> {
    STATUS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn start_scan(db_path: PathBuf) {
    let task_id;
    {
        let mut s = status();
        if s.running {
            s.again = true; // e.g. a second folder added: go round once more
            return;
        }
        task_id = match crate::tasks::start(&db_path, "scan", "Scan music", "Starting music scan") {
            Ok(id) => Some(id),
            Err(e) => { eprintln!("Could not record music scan task: {e}"); None }
        };
        *s = Status { running: true, text: "Starting scan…".into(), ..Status::default() };
    }
    std::thread::spawn(move || loop {
        let result = std::panic::catch_unwind(|| open(&db_path).and_then(|db| scan(&db, &db_path, task_id)).map_err(|e| e.to_string()));
        let mut s = status();
        s.errors = result.unwrap_or_else(|_| Err("The scan stopped unexpectedly".into())).unwrap_or_else(|e| vec![e]);
        s.errors.truncate(20);
        if !std::mem::take(&mut s.again) {
            let errors = s.errors.clone();
            let cancelled = task_id.is_some_and(|id| crate::tasks::cancelled(&db_path, id));
            s.running = false;
            s.text.clear();
            drop(s);
            if let Some(id) = task_id {
                let message = if cancelled { "Cancelled by administrator".to_string() } else if errors.is_empty() { "Music scan completed".to_string() } else { errors.join("\n") };
                let task_status = if cancelled { "cancelled" } else if errors.is_empty() { "completed" } else { "failed" };
                crate::tasks::finish(&db_path, id, task_status, &message);
            }
            break;
        }
    });
}

pub static EDITS: AtomicUsize = AtomicUsize::new(0);

const READERS: usize = 8;

fn scan(db: &Connection, db_path: &Path, task_id: Option<i64>) -> Res<Vec<String>> {
    let mut errors = Vec::new();
    for folder in folders(db)? {
        if task_id.is_some_and(|id| crate::tasks::cancelled(db_path, id)) { break }
        if !Path::new(&folder).is_dir() {
            errors.push(format!("Folder not available: {folder}")); // unplugged drive: leave it alone
            continue;
        }
        let (mut seen, mut complete, mut todo) = (HashSet::new(), true, Vec::new());
        for entry in walkdir::WalkDir::new(&folder) {
            if task_id.is_some_and(|id| crate::tasks::cancelled(db_path, id)) { complete = false; break }
            let Ok(e) = entry else { complete = false; continue };
            let name = e.file_name().to_string_lossy();
            let ext = e.path().extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
            if !e.file_type().is_file() || name.starts_with("._") || !AUDIO.contains(&ext.as_str()) {
                continue;
            }
            let path = e.path().to_string_lossy().into_owned();
            seen.insert(path.clone());
            let message = format!("Looking for music… {} files found", seen.len());
            status().text = message.clone();
            if seen.len() % 25 == 0 { if let Some(id) = task_id { crate::tasks::update(db_path, id, &message); } }
            let mtime = e.metadata().ok().and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64());
            let old: Option<f64> = db.query_row("SELECT mtime FROM files WHERE path=?", [&path], |r| r.get(0)).optional()?;
            if old != Some(mtime) {
                todo.push((path, mtime));
            }
        }

        let total = todo.len();
        println!("{total} files to read in {folder}");
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| -> Res<()> {
            let (send, receive) = mpsc::sync_channel(READERS * 2);
            for _ in 0..READERS {
                let (send, next, todo) = (send.clone(), &next, &todo);
                scope.spawn(move || {
                    while let Some((path, mtime)) = todo.get(next.fetch_add(1, Relaxed)) {
                        let tags = read_tags(Path::new(path)).map_err(|e| e.to_string());
                        if send.send((path, *mtime, tags)).is_err() { break }
                    }
                });
            }
            drop(send);
            for (done, (path, mtime, tags)) in receive.into_iter().enumerate() {
                let message = format!("Read {} of {total} new files", done + 1);
                status().text = message.clone();
                if (done + 1) % 10 == 0 || done + 1 == total {
                    if let Some(id) = task_id { crate::tasks::update(db_path, id, &message); }
                }
                match tags {
                    Ok(t) => {
                        while EDITS.load(Relaxed) > 0 {
                            std::thread::sleep(std::time::Duration::from_millis(2));
                        }
                        let tx = Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
                        let wanted: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM folders WHERE path=?)", [&folder], |r| r.get(0))?;
                        if wanted {
                            insert(db, path, &folder, mtime, &t)?;
                        }
                        tx.commit()?;
                    }
                    Err(err) => errors.push(format!("{path}: {err}")),
                }
            }
            Ok(())
        })?;

        if complete {
            let known: Vec<String> = db.prepare("SELECT path FROM files WHERE folder=?")?
                .query_map([&folder], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let tx = Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
            for p in known.iter().filter(|p| !seen.contains(*p)) {
                db.execute("DELETE FROM files WHERE path=?", [p])?;
            }
            tx.commit()?;
        }
    }
    prune(db)?;
    Ok(errors)
}

pub fn rows(db: &Connection, sql: &str) -> Res<Vec<Map<String, Value>>> {
    let mut q = db.prepare(sql)?;
    let names: Vec<String> = q.column_names().iter().map(|s| s.to_string()).collect();
    let list = q.query_map([], |r| {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            use rusqlite::types::ValueRef::*;
            m.insert(n.clone(), match r.get_ref(i)? {
                Integer(v) => json!(v), Real(v) => json!(v),
                Text(v) => json!(String::from_utf8_lossy(v)), _ => Value::Null,
            });
        }
        Ok(m)
    })?.collect::<Result<_, _>>()?;
    Ok(list)
}

fn songs_where(db: &Connection, file_filter: &str) -> Res<Vec<Value>> {
    let mut files: HashMap<i64, Vec<Value>> = HashMap::new();
    for f in rows(db, &format!("SELECT * FROM files WHERE {file_filter} ORDER BY format IN ('MP4','M4V','MOV','WEBM'), lossless DESC, bits DESC, rate DESC, bitrate DESC"))? {
        files.entry(f["recording_id"].as_i64().unwrap_or(0)).or_default().push(Value::Object(f));
    }
    let mut out = Vec::new();
    let mut moods: HashMap<i64, Vec<Value>> = HashMap::new();
    for m in rows(db, "SELECT * FROM moods ORDER BY mood")? {
        moods.entry(m["recording_id"].as_i64().unwrap_or(0)).or_default().push(m["mood"].clone());
    }
    for mut r in rows(db, &format!("SELECT recordings.*, \
        (SELECT track_number FROM files WHERE recording_id=recordings.id AND track_number>0 AND ({file_filter}) ORDER BY disc_number, track_number LIMIT 1) AS track_number, \
        (SELECT disc_number FROM files WHERE recording_id=recordings.id AND track_number>0 AND ({file_filter}) ORDER BY disc_number, track_number LIMIT 1) AS disc_number, \
        (SELECT disc_title FROM files WHERE recording_id=recordings.id AND track_number>0 AND ({file_filter}) ORDER BY disc_number, track_number LIMIT 1) AS disc_title \
        FROM recordings WHERE EXISTS(SELECT 1 FROM files WHERE files.recording_id=recordings.id AND ({file_filter})) \
        ORDER BY artist COLLATE NOCASE, album, title"))? {
        let versions = files.remove(&r["id"].as_i64().unwrap_or(0)).unwrap_or_default();
        r.insert("moods".into(), Value::Array(moods.remove(&r["id"].as_i64().unwrap_or(0)).unwrap_or_default()));
        r.insert("versions".into(), Value::Array(versions));
        out.push(Value::Object(r));
    }
    Ok(out)
}

pub fn songs_for_user(db: &Connection, user_id: i64) -> Res<Vec<Value>> {
    songs_where(db, &format!("owner_id IS NULL OR owner_id={user_id}"))
}

pub fn file_path_for_user(db: &Connection, file_id: i64, user_id: i64) -> Res<Option<String>> {
    Ok(db.query_row("SELECT path FROM files WHERE id=? AND (owner_id IS NULL OR owner_id=?)",
        rusqlite::params![file_id,user_id],|r|r.get(0)).optional()?)
}

pub fn recording_accessible(db: &Connection, recording_id: i64, user_id: i64) -> Res<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE recording_id=? AND (owner_id IS NULL OR owner_id=?))",
        rusqlite::params![recording_id,user_id],|r|r.get(0))?)
}

pub fn delete_user_file(db: &Connection, file_id: i64, user_id: i64) -> Res<Option<String>> {
    let path: Option<String> = db.query_row("SELECT path FROM files WHERE id=? AND owner_id=?",
        rusqlite::params![file_id,user_id],|r|r.get(0)).optional()?;
    let Some(path)=path else { return Ok(None) };
    match std::fs::remove_file(&path) {
        Ok(()) => {},
        Err(e) if e.kind()==std::io::ErrorKind::NotFound => {},
        Err(e) => return Err(e.into()),
    }
    db.execute("DELETE FROM files WHERE id=? AND owner_id=?",rusqlite::params![file_id,user_id])?;
    prune(db)?;
    Ok(Some(path))
}

pub fn delete_user_uploads(db: &Connection, user_id: i64) -> Res<()> {
    let paths: Vec<String> = db.prepare("SELECT path FROM files WHERE owner_id=?")?
        .query_map([user_id],|r|r.get(0))?.collect::<Result<_,_>>()?;
    for path in &paths {
        match std::fs::remove_file(path) {
            Ok(()) => {},
            Err(e) if e.kind()==std::io::ErrorKind::NotFound => {},
            Err(e) => return Err(e.into()),
        }
    }
    db.execute("DELETE FROM files WHERE owner_id=?", [user_id])?;
    if let Some(path)=paths.first().and_then(|p|Path::new(p).parent()) {
        match std::fs::remove_dir(path) {
            Ok(()) => {},
            Err(e) if e.kind()==std::io::ErrorKind::NotFound || e.kind()==std::io::ErrorKind::DirectoryNotEmpty => {},
            Err(e) => return Err(e.into()),
        }
    }
    prune(db)
}

pub fn user_storage(db: &Connection, user_id: i64) -> Res<(i64, i64)> {
    Ok(db.query_row("SELECT storage_quota,IFNULL((SELECT SUM(bytes) FROM files WHERE owner_id=users.id),0) FROM users WHERE id=?",
        [user_id],|r|Ok((r.get(0)?,r.get(1)?)))?)
}

pub fn merge(db: &Connection, keep: i64, other: i64) -> Res<()> {
    let get = |id: i64| db.query_row("SELECT in_library, plays FROM recordings WHERE id=?", [id],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).optional();
    let (Some(a), Some(b), true) = (get(keep)?, get(other)?, keep != other) else {
        return Err("Pick two different songs".into());
    };
    let tx = db.unchecked_transaction()?;
    db.execute("UPDATE files SET recording_id=? WHERE recording_id=?", [keep, other])?;
    db.execute("UPDATE recordings SET in_library=?, plays=? WHERE id=?", [a.0.max(b.0), a.1 + b.1, keep])?;
    db.execute("INSERT INTO user_songs(user_id,recording_id,in_library,favourite,disliked,plays) \
        SELECT user_id,?1,in_library,favourite,disliked,plays FROM user_songs WHERE recording_id=?2 AND true \
        ON CONFLICT(user_id,recording_id) DO UPDATE SET in_library=max(in_library,excluded.in_library), \
        favourite=max(favourite,excluded.favourite), plays=plays+excluded.plays", [keep, other])?;
    db.execute("DELETE FROM user_songs WHERE recording_id=?", [other])?;
    db.execute("UPDATE OR IGNORE user_moods SET recording_id=? WHERE recording_id=?", [keep, other])?;
    db.execute("DELETE FROM user_moods WHERE recording_id=?", [other])?;
    db.execute("UPDATE entries SET recording_id=? WHERE recording_id=?", [keep, other])?;
    db.execute("UPDATE OR IGNORE moods SET recording_id=? WHERE recording_id=?", [keep, other])?;
    db.execute("DELETE FROM moods WHERE recording_id=?", [other])?;
    db.execute("DELETE FROM recordings WHERE id=?", [other])?;
    tx.commit()?;
    Ok(())
}

pub fn split(db: &Connection, file: i64) -> Res<()> {
    let found: Option<(i64, String, i64)> = db.query_row(
        "SELECT recording_id, album, (SELECT COUNT(*) FROM files g WHERE g.recording_id=f.recording_id) FROM files f WHERE id=?",
        [file], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
    let Some((rid, album, 2..)) = found else { return Err("Nothing to split".into()) };
    let tx = db.unchecked_transaction()?;
    db.execute("INSERT INTO recordings(title,artist,album,genre,duration,key,song_key,isrc) \
        SELECT title,artist,?,genre,duration,key,song_key,isrc FROM recordings WHERE id=?", params![album, rid])?;
    db.execute("UPDATE files SET recording_id=? WHERE id=?", [db.last_insert_rowid(), file])?;
    db.execute("UPDATE user_songs SET pinned=NULL WHERE pinned=?", [file])?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(super::base_title("Sunrise (Live)"), "sunrise");
        assert_eq!(super::base_title("Sunrise - 2011 Remaster"), "sunrise");
        assert_eq!(super::norm("Beyoncé & Co."), "beyonce and co");
        assert_eq!((super::tag_number("03/12"), super::tag_number("2"), super::tag_number("")), (3, 2, 0));
    }

    #[test]
    fn user_song_queries_and_stream_paths_respect_upload_ownership() {
        let dir=std::env::temp_dir().join(format!("crate-owner-test-{}",std::process::id()));
        let _=std::fs::remove_file(&dir);
        let db=open(&dir).unwrap();
        db.execute("INSERT INTO users(id,name,hash,admin,storage_quota) VALUES(1,'one','',0,1000),(2,'two','',0,1000)",[]).unwrap();
        db.execute("INSERT INTO recordings(id,title,artist,key,song_key,isrc) VALUES \
            (1,'Shared','Artist','','',''),(2,'Private one','Artist','','',''),(3,'Private two','Artist','','','')",[]).unwrap();
        db.execute("INSERT INTO files(id,path,recording_id,format,owner_id,bytes) VALUES \
            (11,'/shared.mp3',1,'MP3',NULL,0),(12,'/one.mp3',2,'MP3',1,600),(13,'/two.mp3',3,'MP3',2,700)",[]).unwrap();

        let one=songs_for_user(&db,1).unwrap();
        let two=songs_for_user(&db,2).unwrap();
        let mut one_ids=one.iter().map(|s|s["id"].as_i64().unwrap()).collect::<Vec<_>>();
        let mut two_ids=two.iter().map(|s|s["id"].as_i64().unwrap()).collect::<Vec<_>>();
        one_ids.sort();two_ids.sort();
        assert_eq!(one_ids,vec![1,2]);
        assert_eq!(two_ids,vec![1,3]);
        assert_eq!(file_path_for_user(&db,12,1).unwrap().as_deref(),Some("/one.mp3"));
        assert_eq!(file_path_for_user(&db,12,2).unwrap(),None);
        assert!(recording_accessible(&db,2,1).unwrap());
        assert!(!recording_accessible(&db,2,2).unwrap());
        assert_eq!(user_storage(&db,1).unwrap(),(1000,600));
        drop(db);
        let _=std::fs::remove_file(&dir);
    }

    #[test]
    fn removing_an_account_removes_its_private_upload_files() {
        let dir=std::env::temp_dir().join(format!("crate-remove-upload-test-{}",std::process::id()));
        let _=std::fs::remove_dir_all(&dir);
        let upload_dir=dir.join("crate.db.uploads/7");
        std::fs::create_dir_all(&upload_dir).unwrap();
        let upload=upload_dir.join("private.wav");
        std::fs::write(&upload,b"audio").unwrap();
        let db=open(&dir.join("crate.db")).unwrap();
        db.execute("INSERT INTO users(id,name,hash,admin) VALUES(7,'member','',0)",[]).unwrap();
        db.execute("INSERT INTO recordings(id,title) VALUES(1,'Private')",[]).unwrap();
        db.execute("INSERT INTO files(path,recording_id,owner_id,bytes) VALUES(?1,1,7,5)",[upload.to_string_lossy().as_ref()]).unwrap();

        delete_user_uploads(&db,7).unwrap();
        assert!(!upload.exists());
        assert_eq!(db.query_row("SELECT COUNT(*) FROM files WHERE owner_id=7",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        drop(db);
        let _=std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_adds_new_audio_and_removes_deleted_files() {
        let dir=std::env::temp_dir().join(format!("crate-scan-test-{}",std::process::id()));
        let _=std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let music=dir.join("music");
        std::fs::create_dir_all(&music).unwrap();
        let audio=music.join("Test Artist - Test Song.wav");
        let data_len=1600u32;
        let mut wav=Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36+data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&8000u32.to_le_bytes());
        wav.extend_from_slice(&16000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.resize(44+data_len as usize,0);
        std::fs::write(&audio,&wav).unwrap();
        let db_path=dir.join("crate.db");
        let db=open(&db_path).unwrap();
        db.execute("INSERT INTO folders(path) VALUES(?)",[music.to_string_lossy().as_ref()]).unwrap();

        assert!(scan(&db,&db_path,None).unwrap().is_empty());
        let files:i64=db.query_row("SELECT COUNT(*) FROM files",[],|r|r.get(0)).unwrap();
        let recordings:i64=db.query_row("SELECT COUNT(*) FROM recordings",[],|r|r.get(0)).unwrap();
        assert_eq!((files,recordings),(1,1));

        std::fs::remove_file(&audio).unwrap();
        scan(&db,&db_path,None).unwrap();
        let remaining:i64=db.query_row("SELECT COUNT(*) FROM files",[],|r|r.get(0)).unwrap();
        let songs:i64=db.query_row("SELECT COUNT(*) FROM recordings",[],|r|r.get(0)).unwrap();
        assert_eq!((remaining,songs),(0,0));
        drop(db);
        let _=std::fs::remove_dir_all(&dir);
    }
}
