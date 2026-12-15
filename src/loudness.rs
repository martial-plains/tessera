use crate::library::Res;
use lofty::{prelude::*, probe::Probe, tag::ItemKey};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::process::{Command, Stdio};

const REFERENCE: f64 = -18.0;

pub fn ensure_table(db: &Connection) -> Res<()> {
    db.execute("CREATE TABLE IF NOT EXISTS loudness(file_id INTEGER PRIMARY KEY, track REAL, album REAL, peak REAL, source TEXT NOT NULL)", [])?;
    Ok(())
}

fn number(text: &str) -> Option<f64> {
    text.trim().trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace()).replace(',', ".").parse().ok()
}

fn from_tags(path: &str) -> Option<(f64, Option<f64>, f64)> {
    let file = Probe::open(path).ok()?.guess_file_type().ok()?.read().ok()?;
    let tag = file.primary_tag().or_else(|| file.first_tag())?;
    let track = tag.get_string(ItemKey::ReplayGainTrackGain).and_then(number)?;
    let album = tag.get_string(ItemKey::ReplayGainAlbumGain).and_then(number);
    let peak = tag.get_string(ItemKey::ReplayGainTrackPeak).and_then(number).unwrap_or(0.0);
    Some((track, album, peak))
}

fn measure(path: &str) -> Option<(f64, f64)> {
    let tool = crate::transcode::tool()?;
    let out = Command::new(&tool.path).args(["-nostdin", "-hide_banner", "-nostats", "-i", path, "-vn", "-af", "ebur128=peak=true", "-f", "null", "-"])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let summary = text.rsplit_once("Summary:")?.1;
    let after = |label: &str| summary.split_once(label).and_then(|(_, r)| r.split_whitespace().next()).and_then(|v| v.parse::<f64>().ok());
    let integrated = after("I:")?;
    let peak_db = after("Peak:").unwrap_or(0.0);
    Some((REFERENCE - integrated, 10f64.powf(peak_db / 20.0)))
}

pub fn lookup(db: &Connection, file_id: i64, path: Option<String>) -> Res<Value> {
    ensure_table(db)?;
    let saved: Option<(Option<f64>, Option<f64>, Option<f64>, String)> = db.query_row(
        "SELECT track,album,peak,source FROM loudness WHERE file_id=?", [file_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
    if let Some((track, album, peak, source)) = saved { return Ok(json!({"track": track, "album": album, "peak": peak, "source": source})) }
    let Some(path) = path.filter(|p| !p.starts_with("remote:") && !p.starts_with("http")) else { return Ok(json!({"source": "none"})) };
    if let Some((track, album, peak)) = from_tags(&path) {
        db.execute("INSERT OR REPLACE INTO loudness VALUES(?,?,?,?,'tags')", rusqlite::params![file_id, track, album, peak])?;
        return Ok(json!({"track": track, "album": album, "peak": peak, "source": "tags"}));
    }
    Ok(json!({"source": "pending", "path": path}))
}

pub fn measure_only(path: &str) -> Option<(f64, f64)> { measure(path) }

pub fn store(db: &Connection, file_id: i64, measured: Option<(f64, f64)>) -> Res<Value> {
    ensure_table(db)?;
    match measured {
        Some((track, peak)) => {
            db.execute("INSERT OR REPLACE INTO loudness VALUES(?,?,NULL,?,'measured')", rusqlite::params![file_id, track, peak])?;
            Ok(json!({"track": track, "album": null, "peak": peak, "source": "measured"}))
        }
        None => {
            db.execute("INSERT OR REPLACE INTO loudness VALUES(?,NULL,NULL,NULL,'none')", rusqlite::params![file_id])?;
            Ok(json!({"source": "none"}))
        }
    }
}
