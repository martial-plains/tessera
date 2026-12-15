use serde_json::{json, Value};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{atomic::{AtomicU64, Ordering}, Condvar, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct Profile { pub id: &'static str, pub label: &'static str, pub ext: &'static str, pub mime: &'static str, pub format: &'static str, codec: &'static str, bitrate: &'static str }

pub const PROFILES: [Profile; 4] = [
    Profile { id: "aac256", label: "AAC 256", ext: "m4a", mime: "audio/mp4", format: "mp4", codec: "aac", bitrate: "256k" },
    Profile { id: "aac128", label: "AAC 128", ext: "m4a", mime: "audio/mp4", format: "mp4", codec: "aac", bitrate: "128k" },
    Profile { id: "opus96", label: "Opus 96", ext: "opus", mime: "audio/ogg", format: "ogg", codec: "libopus", bitrate: "96k" },
    Profile { id: "mp3320", label: "MP3 320", ext: "mp3", mime: "audio/mpeg", format: "mp3", codec: "libmp3lame", bitrate: "320k" },
];

pub fn profile(id: &str) -> Option<&'static Profile> { PROFILES.iter().find(|p| p.id == id) }

const MAX_RUNNING: usize = 2;
const WAIT_LIMIT: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, PartialEq)]
enum State { Waiting, Running, Done, Failed, Cancelled }
impl State {
    fn name(self) -> &'static str {
        match self { State::Waiting => "waiting", State::Running => "running", State::Done => "done", State::Failed => "failed", State::Cancelled => "cancelled" }
    }
}

struct Job { id: u64, key: String, title: String, who: String, profile: &'static str, from: String, state: State, progress: f64, started: i64, finished: i64, error: String, cancel: bool }

#[derive(Default)]
struct Inner { jobs: Vec<Job> }

static INNER: Mutex<Inner> = Mutex::new(Inner { jobs: Vec::new() });
static CHANGED: Condvar = Condvar::new();
static NEXT: AtomicU64 = AtomicU64::new(1);
static HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static DIR: OnceLock<PathBuf> = OnceLock::new();

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64 }
fn lock() -> std::sync::MutexGuard<'static, Inner> { INNER.lock().unwrap_or_else(|e| e.into_inner()) }

pub fn init(db_path: &Path) {
    let mut name = db_path.as_os_str().to_os_string();
    name.push(".transcode");
    let _ = DIR.set(PathBuf::from(name));
}

fn dir() -> Option<&'static PathBuf> { DIR.get() }

pub struct Tool { pub path: PathBuf, pub version: String, pub apple_aac: bool }

pub fn tool() -> Option<&'static Tool> {
    static TOOL: OnceLock<Option<Tool>> = OnceLock::new();
    TOOL.get_or_init(|| {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(p) = std::env::var_os("TESSERA_FFMPEG").or_else(|| std::env::var_os("CRATE_FFMPEG")) { candidates.push(PathBuf::from(p)) }
        if let Some(paths) = std::env::var_os("PATH") { candidates.extend(std::env::split_paths(&paths).map(|p| p.join("ffmpeg"))) }
        candidates.extend(["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"].map(PathBuf::from));
        for path in candidates {
            let Ok(out) = Command::new(&path).arg("-version").stdin(Stdio::null()).output() else { continue };
            if !out.status.success() { continue }
            let text = String::from_utf8_lossy(&out.stdout);
            let version = text.lines().next().unwrap_or("").split_whitespace().nth(2).unwrap_or("").to_string();
            let apple_aac = Command::new(&path).args(["-hide_banner", "-encoders"]).stdin(Stdio::null()).output()
                .map(|o| String::from_utf8_lossy(&o.stdout).contains(" aac_at ")).unwrap_or(false);
            return Some(Tool { path, version, apple_aac });
        }
        None
    }).as_ref()
}

fn key_for(path: &str, profile: &Profile) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let mut h = DefaultHasher::new();
    (path, meta.len(), modified, profile.id).hash(&mut h);
    Some(format!("{:016x}", h.finish()))
}

fn duration_of(path: &str) -> f64 {
    use lofty::prelude::*;
    lofty::probe::Probe::open(path).ok().and_then(|p| p.read().ok()).map(|f| f.properties().duration().as_secs_f64()).unwrap_or(0.0)
}

pub fn ensure(path: &str, profile_id: &str, who: &str, title: &str, limit_gb: f64, paused: bool) -> Result<(PathBuf, &'static Profile), String> {
    let profile = profile(profile_id).ok_or("Unknown profile")?;
    let tool = tool().ok_or("ffmpeg is not installed")?;
    let dir = dir().ok_or("Transcoding is not ready")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let key = key_for(path, profile).ok_or("Source file is not readable")?;
    let out = dir.join(format!("{key}.{}", profile.ext));
    if out.exists() {
        HITS.fetch_add(1, Ordering::Relaxed);
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&out) { let _ = f.set_modified(SystemTime::now()); }
        return Ok((out, profile));
    }
    if paused { return Err("Transcoding is paused".into()) }
    MISSES.fetch_add(1, Ordering::Relaxed);

    let started = Instant::now();
    let my_id;
    let mut guard = lock();
    if let Some(existing) = guard.jobs.iter().find(|j| j.key == key && matches!(j.state, State::Waiting | State::Running)).map(|j| j.id) {
        loop {
            let (g, _) = CHANGED.wait_timeout(guard, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner());
            guard = g;
            let state = guard.jobs.iter().find(|j| j.id == existing).map(|j| (j.state, j.error.clone()));
            match state {
                Some((State::Waiting | State::Running, _)) if started.elapsed() < WAIT_LIMIT => continue,
                Some((State::Failed | State::Cancelled, e)) => return Err(if e.is_empty() { "Conversion stopped".into() } else { e }),
                _ => break,
            }
        }
        return if out.exists() { Ok((out, profile)) } else { Err("Conversion did not finish".into()) };
    }
    my_id = NEXT.fetch_add(1, Ordering::Relaxed);
    guard.jobs.push(Job { id: my_id, key: key.clone(), title: title.to_string(), who: who.to_string(), profile: profile.id,
        from: Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_uppercase(),
        state: State::Waiting, progress: 0.0, started: now(), finished: 0, error: String::new(), cancel: false });
    CHANGED.notify_all();
    loop {
        let running = guard.jobs.iter().filter(|j| j.state == State::Running).count();
        let first_waiting = guard.jobs.iter().find(|j| j.state == State::Waiting).map(|j| j.id);
        let cancelled = guard.jobs.iter().find(|j| j.id == my_id).is_none_or(|j| j.cancel);
        if cancelled { finish(&mut guard, my_id, State::Cancelled, "Cancelled by an admin"); return Err("Cancelled".into()) }
        if running < MAX_RUNNING && first_waiting == Some(my_id) {
            if let Some(j) = guard.jobs.iter_mut().find(|j| j.id == my_id) { j.state = State::Running }
            CHANGED.notify_all();
            break;
        }
        if started.elapsed() > WAIT_LIMIT { finish(&mut guard, my_id, State::Failed, "Waited too long for a free slot"); return Err("Busy".into()) }
        let (g, _) = CHANGED.wait_timeout(guard, Duration::from_millis(400)).unwrap_or_else(|e| e.into_inner());
        guard = g;
    }
    drop(guard);

    let part = dir.join(format!("{key}.part"));
    let total = duration_of(path);
    let result = run(tool, path, &part, profile, total, my_id);
    let mut guard = lock();
    match result {
        Ok(()) => match std::fs::rename(&part, &out) {
            Ok(()) => { finish(&mut guard, my_id, State::Done, ""); drop(guard); prune(limit_gb); Ok((out, profile)) }
            Err(e) => { finish(&mut guard, my_id, State::Failed, &e.to_string()); Err(e.to_string()) }
        },
        Err((state, message)) => {
            let _ = std::fs::remove_file(&part);
            if state == State::Failed { FAILED.fetch_add(1, Ordering::Relaxed); }
            finish(&mut guard, my_id, state, &message);
            Err(message)
        }
    }
}

fn finish(guard: &mut std::sync::MutexGuard<'static, Inner>, id: u64, state: State, error: &str) {
    if let Some(j) = guard.jobs.iter_mut().find(|j| j.id == id) {
        j.state = state; j.error = error.to_string(); j.finished = now();
        if state == State::Done { j.progress = 1.0 }
    }
    let finished: Vec<u64> = guard.jobs.iter().filter(|j| matches!(j.state, State::Done | State::Failed | State::Cancelled)).map(|j| j.id).collect();
    if finished.len() > 30 { let drop_ids = &finished[..finished.len() - 30]; guard.jobs.retain(|j| !drop_ids.contains(&j.id)) }
    CHANGED.notify_all();
}

fn run(tool: &Tool, input: &str, output: &Path, profile: &Profile, total: f64, id: u64) -> Result<(), (State, String)> {
    let codec = if profile.codec == "aac" && tool.apple_aac { "aac_at" } else { profile.codec };
    let mut command = Command::new(&tool.path);
    command.args(["-nostdin", "-v", "error", "-y", "-i", input, "-vn", "-map_metadata", "-1", "-c:a", codec, "-b:a", profile.bitrate]);
    if profile.format == "mp4" { command.args(["-movflags", "+faststart"]); }
    command.args(["-f", profile.format, "-progress", "pipe:1", "-nostats"]).arg(output)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| (State::Failed, format!("Could not start ffmpeg: {e}")))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let errors = std::thread::spawn(move || { let mut s = String::new(); if let Some(mut e) = stderr { use std::io::Read; let _ = e.read_to_string(&mut s); } s });
    let reader = std::thread::spawn(move || {
        if let Some(out) = stdout {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
                    if total > 0.0 {
                        let mut g = lock();
                        if let Some(j) = g.jobs.iter_mut().find(|j| j.id == id) { j.progress = (us / 1e6 / total).clamp(0.0, 0.99) }
                    }
                }
            }
        }
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => return Err((State::Failed, e.to_string())),
        }
        let cancelled = lock().jobs.iter().find(|j| j.id == id).is_none_or(|j| j.cancel);
        if cancelled { let _ = child.kill(); let _ = child.wait(); let _ = reader.join(); return Err((State::Cancelled, "Cancelled by an admin".into())) }
        if started.elapsed() > WAIT_LIMIT { let _ = child.kill(); let _ = child.wait(); return Err((State::Failed, "Took too long".into())) }
        std::thread::sleep(Duration::from_millis(120));
    };
    let _ = reader.join();
    let message = errors.join().unwrap_or_default();
    if status.success() { Ok(()) } else {
        let line = message.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ffmpeg stopped").trim().to_string();
        Err((State::Failed, line))
    }
}

pub fn prune(limit_gb: f64) {
    let Some(dir) = dir() else { return };
    let limit = (limit_gb.max(0.1) * 1e9) as u64;
    let mut files: Vec<(SystemTime, u64, PathBuf)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x != "part"))
        .filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    for (_, size, path) in files {
        if total <= limit { break }
        if std::fs::remove_file(&path).is_ok() { total = total.saturating_sub(size) }
    }
}

pub fn clear() -> u64 {
    let Some(dir) = dir() else { return 0 };
    let mut removed = 0;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|x| x != "part") && std::fs::remove_file(e.path()).is_ok() { removed += 1 }
    }
    removed
}

pub fn cancel(id: u64) -> bool {
    let mut g = lock();
    let found = g.jobs.iter_mut().find(|j| j.id == id && matches!(j.state, State::Waiting | State::Running)).map(|j| j.cancel = true).is_some();
    if found { CHANGED.notify_all() }
    found
}

pub fn forget_failures() {
    let mut g = lock();
    g.jobs.retain(|j| !matches!(j.state, State::Failed | State::Cancelled));
}

pub fn status(profiles_on: &[String], limit_gb: f64, paused: bool) -> Value {
    let (bytes, files) = dir().map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x != "part"))
        .filter_map(|e| e.metadata().ok()).fold((0u64, 0u64), |(b, n), m| (b + m.len(), n + 1))).unwrap_or((0, 0));
    let hits = HITS.load(Ordering::Relaxed);
    let misses = MISSES.load(Ordering::Relaxed);
    let g = lock();
    let job = |j: &Job| json!({"id": j.id, "title": j.title, "who": j.who, "profile": j.profile, "from": j.from, "state": j.state.name(),
        "progress": j.progress, "started": j.started, "finished": j.finished, "error": j.error});
    let active: Vec<Value> = g.jobs.iter().filter(|j| matches!(j.state, State::Waiting | State::Running)).map(job).collect();
    let mut recent: Vec<Value> = g.jobs.iter().filter(|j| matches!(j.state, State::Done)).map(job).collect();
    recent.reverse(); recent.truncate(10);
    let mut failures: Vec<Value> = g.jobs.iter().filter(|j| matches!(j.state, State::Failed | State::Cancelled)).map(job).collect();
    failures.reverse(); failures.truncate(10);
    json!({
        "ffmpeg": tool().map(|t| json!({"found": true, "version": t.version, "path": t.path.display().to_string(), "encoder": if t.apple_aac { "Apple AudioToolbox AAC" } else { "Built-in AAC" }}))
            .unwrap_or(json!({"found": false})),
        "active": active, "recent": recent, "failures": failures,
        "running": g.jobs.iter().filter(|j| j.state == State::Running).count(),
        "waiting": g.jobs.iter().filter(|j| j.state == State::Waiting).count(),
        "cache": {"bytes": bytes, "files": files, "limit_bytes": (limit_gb.max(0.1) * 1e9) as u64},
        "hits": hits, "misses": misses, "failed": FAILED.load(Ordering::Relaxed),
        "hit_rate": if hits + misses > 0 { (hits as f64 / (hits + misses) as f64 * 100.0).round() } else { 0.0 },
        "paused": paused, "max_running": MAX_RUNNING,
        "profiles": PROFILES.iter().map(|p| json!({"id": p.id, "label": p.label, "on": profiles_on.iter().any(|x| x == p.id)})).collect::<Vec<_>>(),
    })
}
