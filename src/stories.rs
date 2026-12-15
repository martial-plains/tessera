use crate::library::{self as lib, Res};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta_suggestions(
  id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL, recording_id INTEGER NOT NULL,
  changes TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending', decided_by INTEGER, decided INTEGER, reason TEXT NOT NULL DEFAULT '');
";

const FIELDS: [&str; 6] = ["title", "artist", "album", "genre", "release_date", "composer"];
const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

fn top_of(map: HashMap<String, i64>, n: usize) -> Vec<(String, i64)> {
    let mut v: Vec<_> = map.into_iter().filter(|(k, _)| !k.is_empty() && k != "Unknown").collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(n);
    v
}

fn split_genres(g: &str) -> Vec<String> {
    g.split([';', '/', ',']).map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect()
}

pub fn recap(db: &Connection, user: i64, args: &Value) -> Res<Value> {
    let now_year: i64 = db.query_row("SELECT CAST(strftime('%Y','now','localtime') AS INTEGER)", [], |r| r.get(0))?;
    let year = args["year"].as_i64().unwrap_or(now_year).clamp(1970, 2200);
    let period = args["period"].as_str().unwrap_or("year");
    let n = args["n"].as_i64().unwrap_or(1);
    let (from, to, label) = match period {
        "month" => { let m = n.clamp(1, 12); (m, m, format!("{} {year}", MONTHS[m as usize - 1])) }
        "quarter" => { let q = n.clamp(1, 4); (q * 3 - 2, q * 3, format!("Q{q} {year}")) }
        _ => (1, 12, year.to_string()),
    };
    let (a, b) = (format!("{year}-{from:02}"), format!("{year}-{to:02}"));
    let mut q = db.prepare("SELECT r.id,r.title,r.artist,r.genre,COALESCE(r.duration,0),l.at, \
        CAST(strftime('%H',l.at,'unixepoch','localtime') AS INTEGER), CAST(strftime('%w',l.at,'unixepoch','localtime') AS INTEGER), \
        strftime('%Y-%m-%d',l.at,'unixepoch','localtime'), CAST(strftime('%m',l.at,'unixepoch','localtime') AS INTEGER) \
        FROM play_log l JOIN recordings r ON r.id=l.recording_id WHERE l.user_id=?1 \
        AND strftime('%Y-%m',l.at,'unixepoch','localtime') BETWEEN ?2 AND ?3")?;
    let (mut plays, mut seconds) = (0i64, 0f64);
    let mut songs: HashMap<i64, (String, String, i64)> = HashMap::new();
    let (mut artists, mut genres): (HashMap<String, i64>, HashMap<String, i64>) = Default::default();
    let (mut hours, mut days_of_week, mut months) = ([0i64; 24], [0i64; 7], [0f64; 12]);
    let mut days: std::collections::BTreeSet<String> = Default::default();
    for row in q.query_map(params![user, a, b], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?,
        r.get::<_, Option<String>>(3)?, r.get::<_, f64>(4)?, r.get::<_, i64>(6)?, r.get::<_, i64>(7)?, r.get::<_, String>(8)?, r.get::<_, i64>(9)?)))? {
        let (id, title, artist, genre, dur, hour, wd, day, month) = row?;
        let (title, artist) = (title.unwrap_or_default(), artist.unwrap_or_default());
        plays += 1; seconds += dur;
        songs.entry(id).or_insert((title, artist.clone(), 0)).2 += 1;
        *artists.entry(artist).or_default() += 1;
        for g in split_genres(&genre.unwrap_or_default()) { *genres.entry(g).or_default() += 1 }
        hours[hour.clamp(0, 23) as usize] += 1; days_of_week[wd.clamp(0, 6) as usize] += 1;
        months[(month.clamp(1, 12) - 1) as usize] += dur / 60.0;
        days.insert(day);
    }
    let mut top_songs: Vec<_> = songs.iter().map(|(id, s)| (*id, s.clone())).collect();
    top_songs.sort_by(|x, y| y.1 .2.cmp(&x.1 .2).then(x.1 .0.cmp(&y.1 .0)));
    let busiest = |v: &[i64]| v.iter().enumerate().max_by_key(|(_, c)| **c).filter(|(_, c)| **c > 0).map(|(i, _)| i);
    let (mut best, mut run, mut last): (i64, i64, Option<i64>) = (0, 0, None);
    for d in &days {
        let n: i64 = db.query_row("SELECT CAST(julianday(?) AS INTEGER)", [d], |r| r.get(0))?;
        run = if last == Some(n - 1) { run + 1 } else { 1 };
        best = best.max(run); last = Some(n);
    }
    let years: Vec<i64> = lib::rows(db, &format!("SELECT DISTINCT CAST(strftime('%Y',at,'unixepoch','localtime') AS INTEGER) AS y FROM play_log WHERE user_id={user} ORDER BY y DESC"))?
        .iter().filter_map(|r| r["y"].as_i64()).collect();
    let since: Option<String> = db.query_row("SELECT strftime('%Y-%m-%d',MIN(at),'unixepoch','localtime') FROM play_log WHERE user_id=?", [user], |r| r.get(0)).optional()?.flatten();
    let pair = |v: Vec<(String, i64)>| v.into_iter().map(|(name, plays)| json!({"name": name, "plays": plays})).collect::<Vec<_>>();
    Ok(json!({
        "period": period, "year": year, "n": n, "label": label, "plays": plays, "minutes": (seconds / 60.0).round() as i64,
        "songs": songs.len(), "artists": artists.len(), "days": days.len(), "streak": best,
        "top_artists": pair(top_of(artists, 5)), "top_genres": pair(top_of(genres, 5)),
        "top_songs": top_songs.into_iter().take(5).map(|(id, s)| json!({"id": id, "title": s.0, "artist": s.1, "plays": s.2})).collect::<Vec<_>>(),
        "busiest_hour": busiest(&hours), "busiest_day": busiest(&days_of_week).map(|i| WEEKDAYS[i]),
        "months": months.iter().map(|m| m.round() as i64).collect::<Vec<_>>(),
        "years": years, "since": since,
    }))
}
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

const LIVELY: [&str; 10] = ["energetic", "upbeat", "party", "dance", "workout", "hype", "happy", "fun", "uplifting", "driving"];
const CALM: [&str; 10] = ["calm", "chill", "mellow", "relax", "relaxing", "sleep", "sad", "peaceful", "ambient", "soft"];

pub fn dna(db: &Connection, user: i64) -> Res<Value> {
    let visible = format!("(SELECT recording_id FROM files WHERE owner_id IS NULL OR owner_id={user})");
    let heard = lib::rows(db, &format!("SELECT r.id,r.artist,r.genre,r.release_date,us.plays FROM user_songs us JOIN recordings r ON r.id=us.recording_id \
        WHERE us.user_id={user} AND us.plays>0 AND r.id IN {visible}"))?;
    let total: i64 = heard.iter().map(|r| r["plays"].as_i64().unwrap_or(0)).sum();
    if total < 5 { return Ok(json!({"ready": false, "plays": total})) }
    let library: i64 = db.query_row(&format!("SELECT COUNT(*) FROM recordings WHERE id IN {visible}"), [], |r| r.get(0))?;
    let (mut artists, mut genres, mut decades): (HashMap<String, i64>, HashMap<String, i64>, HashMap<String, i64>) = Default::default();
    let (mut repeat, mut year_sum, mut year_n) = (0i64, 0i64, 0i64);
    for r in &heard {
        let p = r["plays"].as_i64().unwrap_or(0);
        *artists.entry(r["artist"].as_str().unwrap_or("").to_string()).or_default() += p;
        for g in split_genres(r["genre"].as_str().unwrap_or("")) { *genres.entry(g).or_default() += p }
        if p >= 5 { repeat += p }
        if let Some(y) = r["release_date"].as_str().and_then(|d| d.get(..4)).and_then(|y| y.parse::<i64>().ok()).filter(|y| (1900..=2100).contains(y)) {
            *decades.entry(format!("{}s", y / 10 * 10)).or_default() += p; year_sum += y * p; year_n += p;
        }
    }
    let entropy = |m: &HashMap<String, i64>| {
        let t: f64 = m.values().sum::<i64>() as f64;
        if m.len() < 2 || t == 0.0 { return 0.0 }
        -m.values().map(|v| { let p = *v as f64 / t; p * p.ln() }).sum::<f64>() / (m.len() as f64).ln()
    };
    let (mut lively, mut calm) = (0i64, 0i64);
    for r in lib::rows(db, &format!("SELECT m.mood,us.plays FROM (SELECT recording_id,mood FROM moods UNION SELECT recording_id,mood FROM user_moods WHERE user_id={user}) m \
        JOIN user_songs us ON us.recording_id=m.recording_id AND us.user_id={user} WHERE us.plays>0"))? {
        let (m, p) = (r["mood"].as_str().unwrap_or("").to_lowercase(), r["plays"].as_i64().unwrap_or(0));
        if LIVELY.contains(&m.as_str()) { lively += p } else if CALM.contains(&m.as_str()) { calm += p }
    }
    let mut hours = [0i64; 24];
    for r in lib::rows(db, &format!("SELECT CAST(strftime('%H',at,'unixepoch','localtime') AS INTEGER) AS h, COUNT(*) AS n FROM play_log WHERE user_id={user} GROUP BY h"))? {
        hours[r["h"].as_i64().unwrap_or(0).clamp(0, 23) as usize] = r["n"].as_i64().unwrap_or(0);
    }
    let logged: i64 = hours.iter().sum();
    let night: i64 = (0..24).filter(|h| *h >= 21 || *h < 4).map(|h| hours[h]).sum();
    let share = |n: i64, d: i64| (100.0 * n as f64 / d.max(1) as f64).round() as i64;
    let variety = (entropy(&artists) * 100.0).round() as i64;
    let familiarity = share(repeat, total);
    let explored = share(heard.len() as i64, library);
    let top_genres = top_of(genres, 6);
    let gtotal: i64 = top_genres.iter().map(|g| g.1).sum::<i64>().max(1);
    let archetype = if variety >= 75 && explored >= 40 { "Wide-ranging explorer" }
        else if familiarity >= 65 { "Loyal repeater" }
        else if logged >= 20 && share(night, logged) >= 50 { "Night owl" }
        else if year_n > 0 && year_sum / year_n < 1995 { "Classics keeper" }
        else if variety < 40 { "Deep diver" } else { "Steady listener" };
    Ok(json!({
        "ready": true, "plays": total, "archetype": archetype,
        "traits": [
            {"name": "Variety", "value": variety, "note": "How evenly your plays spread across artists"},
            {"name": "Familiarity", "value": familiarity, "note": "Plays on songs you have heard five times or more"},
            {"name": "Explored", "value": explored, "note": "Share of your music you have played at least once"},
            {"name": "Lively", "value": if lively + calm > 0 { json!(share(lively, lively + calm)) } else { Value::Null }, "note": "From your lively and calm mood tags"},
            {"name": "Night listening", "value": if logged >= 20 { json!(share(night, logged)) } else { Value::Null }, "note": "Plays between 9 pm and 4 am"},
        ],
        "genres": top_genres.iter().map(|(n, p)| json!({"name": n, "share": share(*p, gtotal)})).collect::<Vec<_>>(),
        "decades": top_of(decades, 4).into_iter().map(|(n, p)| json!({"name": n, "plays": p})).collect::<Vec<_>>(),
        "average_year": if year_n > 0 { json!(year_sum / year_n) } else { Value::Null },
        "hours": hours, "logged": logged,
    }))
}

fn year_sql() -> &'static str { "CAST(substr(r.release_date,1,4) AS INTEGER)" }

pub fn decades(db: &Connection, user: i64) -> Res<Value> {
    let rows = lib::rows(db, &format!("SELECT {y} / 10 * 10 AS d, COUNT(*) AS n, SUM(CASE WHEN COALESCE(us.in_library,0)=1 THEN 1 ELSE 0 END) AS mine \
        FROM recordings r LEFT JOIN user_songs us ON us.recording_id=r.id AND us.user_id={user} \
        WHERE r.id IN (SELECT recording_id FROM files WHERE owner_id IS NULL OR owner_id={user}) AND {y} BETWEEN 1900 AND 2100 GROUP BY d ORDER BY d",
        y = year_sql()))?;
    let unknown: i64 = db.query_row(&format!("SELECT COUNT(*) FROM recordings r WHERE r.id IN (SELECT recording_id FROM files WHERE owner_id IS NULL OR owner_id={user}) \
        AND NOT ({y} BETWEEN 1900 AND 2100)", y = year_sql()), [], |r| r.get(0))?;
    Ok(json!({"decades": rows, "unknown": unknown}))
}

pub fn decade_songs(db: &Connection, user: i64, decade: i64) -> Res<Value> {
    let rows = lib::rows(db, &format!("SELECT r.id, COALESCE(us.in_library,0) AS mine FROM recordings r LEFT JOIN user_songs us ON us.recording_id=r.id AND us.user_id={user} \
        WHERE r.id IN (SELECT recording_id FROM files WHERE owner_id IS NULL OR owner_id={user}) AND {y} BETWEEN {d} AND {e} ORDER BY {y}, r.artist, r.album, r.title",
        y = year_sql(), d = decade, e = decade + 9))?;
    let ids = |mine: bool| rows.iter().filter(|r| !mine || r["mine"].as_i64() == Some(1)).filter_map(|r| r["id"].as_i64()).collect::<Vec<_>>();
    Ok(json!({"all": ids(false), "mine": ids(true)}))
}

const CALENDAR_AGE: i64 = 20 * 3600;
fn mb_url() -> String { std::env::var("CRATE_MUSICBRAINZ_URL").unwrap_or_else(|_| "https://musicbrainz.org".into()) }

pub fn calendar_artists(db: &Connection, user: i64) -> Res<Vec<String>> {
    Ok(lib::rows(db, &format!("SELECT r.artist AS a, SUM(us.plays + CASE WHEN us.favourite=1 THEN 5 ELSE 0 END + CASE WHEN us.in_library=1 THEN 1 ELSE 0 END) AS w \
        FROM user_songs us JOIN recordings r ON r.id=us.recording_id WHERE us.user_id={user} AND r.artist<>'' AND r.artist<>'Unknown' \
        GROUP BY r.artist ORDER BY w DESC LIMIT 12"))?.iter().filter_map(|r| r["a"].as_str().map(String::from)).collect())
}

pub fn calendar_fetch(artists: &[String], today: &str, until: &str, since: &str) -> Value {
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(10)).user_agent("Tessera/0.1 (self-hosted music server)").build();
    let (mut out, mut failed) = (Vec::new(), 0);
    for (i, artist) in artists.iter().enumerate() {
        if i > 0 { std::thread::sleep(std::time::Duration::from_millis(1100)) }
        let query = format!("artist:\"{}\" AND firstreleasedate:[{since} TO {until}]", artist.replace('"', ""));
        let res = agent.get(&format!("{}/ws/2/release-group", mb_url())).query("query", &query).query("fmt", "json").query("limit", "12").call()
            .ok().and_then(|r| r.into_json::<Value>().ok());
        let Some(body) = res else { failed += 1; continue };
        for g in body["release-groups"].as_array().into_iter().flatten() {
            let credit = g["artist-credit"][0]["name"].as_str().unwrap_or("");
            let date = g["first-release-date"].as_str().unwrap_or("");
            if date.len() < 10 || !credit.eq_ignore_ascii_case(artist) { continue }
            let kind = g["primary-type"].as_str().unwrap_or("Release");
            out.push(json!({"date": date, "title": g["title"], "artist": artist, "kind": kind, "upcoming": date >= today}));
        }
    }
    out.sort_by(|a, b| a["date"].as_str().cmp(&b["date"].as_str()));
    out.dedup_by(|a, b| a["title"] == b["title"] && a["artist"] == b["artist"]);
    json!({"releases": out, "checked": artists.len(), "failed": failed})
}

pub fn calendar_store(db: &Connection, user: i64, mut data: Value) -> Res<Value> {
    data["fetched"] = json!(now());
    crate::ops::put(db, &format!("calendar:{user}"), &data.to_string())?;
    Ok(data)
}
pub fn calendar_cached(db: &Connection, user: i64) -> Value {
    let mut v: Value = serde_json::from_str(&crate::ops::get(db, &format!("calendar:{user}"))).unwrap_or(Value::Null);
    if v.is_null() { return json!({"releases": [], "fetched": null, "stale": true}) }
    v["stale"] = json!(now() - v["fetched"].as_i64().unwrap_or(0) > CALENDAR_AGE);
    v
}
pub fn calendar_window(db: &Connection) -> Res<(String, String, String)> {
    Ok(db.query_row("SELECT date('now','localtime'), date('now','localtime','+120 days'), date('now','localtime','-30 days')", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)
}
fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }

pub fn import_plays(db: &Connection, user: i64, args: &Value) -> Res<Value> {
    let rows = args["rows"].as_array().ok_or("Missing plays")?;
    if rows.len() > 10_000 { return Err("Send at most 10,000 plays at a time".into()) }
    let commit = args["commit"].as_bool().unwrap_or(false);
    let mut known: HashMap<String, i64> = HashMap::new();
    for r in lib::rows(db, &format!("SELECT id,artist,title FROM recordings WHERE id IN (SELECT recording_id FROM files WHERE owner_id IS NULL OR owner_id={user}) ORDER BY id DESC"))? {
        known.insert(lib::song_key(r["artist"].as_str().unwrap_or(""), r["title"].as_str().unwrap_or("")), r["id"].as_i64().unwrap_or(0));
    }
    let limit = now() + 86_400;
    let (mut matched, mut skipped, mut duplicates, mut inserted) = (0i64, 0i64, 0i64, 0i64);
    let (mut first, mut last) = (i64::MAX, 0i64);
    let mut added: HashMap<i64, (i64, i64)> = HashMap::new();
    let tx = db.unchecked_transaction()?;
    for r in rows {
        let (Some(at), Some(artist), Some(title)) = (r[0].as_i64(), r[1].as_str(), r[2].as_str()) else { skipped += 1; continue };
        let Some(&id) = known.get(&lib::song_key(artist, title)).filter(|_| at > 0 && at < limit) else { skipped += 1; continue };
        matched += 1;
        let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM play_log WHERE user_id=?1 AND recording_id=?2 AND at=?3)", params![user, id, at], |r| r.get(0))?;
        if exists { duplicates += 1; continue }
        first = first.min(at); last = last.max(at);
        if commit {
            tx.execute("INSERT INTO play_log(user_id,recording_id,at) VALUES(?,?,?)", params![user, id, at])?;
            let e = added.entry(id).or_insert((0, 0)); e.0 += 1; e.1 = e.1.max(at);
            inserted += 1;
        }
    }
    for (id, (n, newest)) in &added {
        tx.execute("INSERT OR IGNORE INTO user_songs(user_id,recording_id,plays) VALUES(?,?,0)", params![user, id])?;
        tx.execute("UPDATE user_songs SET plays=plays+?1, last_played=MAX(COALESCE(last_played,0),?2) WHERE user_id=?3 AND recording_id=?4", params![n, newest, user, id])?;
    }
    tx.commit()?;
    Ok(json!({"total": rows.len(), "matched": matched, "skipped": skipped, "duplicates": duplicates,
        "new": matched - duplicates, "inserted": inserted, "first": (first != i64::MAX).then_some(first), "last": (last > 0).then_some(last)}))
}

pub fn suggest(db: &Connection, user: i64, args: &Value) -> Res<Value> {
    let id = args["id"].as_i64().ok_or("Missing song")?;
    let now_row = lib::rows(db, &format!("SELECT title,artist,album,genre,release_date,composer FROM recordings WHERE id={id}"))?.into_iter().next().ok_or("Song not found")?;
    let mut changes = serde_json::Map::new();
    for f in FIELDS {
        if let Some(t) = args[f].as_str() {
            let t: String = t.trim().chars().take(300).collect();
            if t != now_row[f].as_str().unwrap_or("") { changes.insert(f.into(), json!(t)); }
        }
    }
    if changes.is_empty() { return Err("Change at least one detail first".into()) }
    if changes.get("title").is_some_and(|t| t == "") || changes.get("artist").is_some_and(|t| t == "") { return Err("Title and artist can't be empty".into()) }
    let waiting: i64 = db.query_row("SELECT COUNT(*) FROM meta_suggestions WHERE user_id=? AND status='pending'", [user], |r| r.get(0))?;
    if waiting >= 50 { return Err("You have 50 suggestions waiting. Wait for a review before sending more".into()) }
    let note: String = args["note"].as_str().unwrap_or("").trim().chars().take(300).collect();
    db.execute("DELETE FROM meta_suggestions WHERE user_id=? AND recording_id=? AND status='pending'", params![user, id])?;
    db.execute("INSERT INTO meta_suggestions(user_id,recording_id,changes,note,created) VALUES(?,?,?,?,?)", params![user, id, Value::Object(changes).to_string(), note, now()])?;
    Ok(json!({}))
}

pub fn queue(db: &Connection) -> Res<Value> {
    let rows = lib::rows(db, "SELECT s.id,s.user_id,u.name AS who,s.recording_id,s.changes,s.note,s.created,s.status,s.reason,s.decided, \
        r.title,r.artist,r.album,r.genre,r.release_date,r.composer FROM meta_suggestions s LEFT JOIN users u ON u.id=s.user_id LEFT JOIN recordings r ON r.id=s.recording_id \
        ORDER BY CASE s.status WHEN 'pending' THEN 0 ELSE 1 END, COALESCE(s.decided,s.created) DESC LIMIT 150")?;
    Ok(json!({"items": rows.into_iter().map(|mut r| {
        let changes: Value = r.get("changes").and_then(Value::as_str).and_then(|s| serde_json::from_str(s).ok()).unwrap_or(json!({}));
        r.insert("changes".into(), changes);
        Value::Object(r)
    }).collect::<Vec<_>>()}))
}

pub fn pending_count(db: &Connection) -> i64 {
    db.query_row("SELECT COUNT(*) FROM meta_suggestions WHERE status='pending'", [], |r| r.get(0)).unwrap_or(0)
}

pub fn decide(db: &Connection, admin: i64, args: &Value) -> Res<String> {
    let id = args["id"].as_i64().ok_or("Missing suggestion")?;
    let approve = args["approve"].as_bool().unwrap_or(false);
    let reason: String = args["reason"].as_str().unwrap_or("").trim().chars().take(300).collect();
    let (user, rec, changes, status): (i64, i64, String, String) = db.query_row("SELECT user_id,recording_id,changes,status FROM meta_suggestions WHERE id=?", [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?.ok_or("Suggestion not found")?;
    if status != "pending" { return Err("That suggestion was already reviewed".into()) }
    let label: String = db.query_row("SELECT artist||' — '||title FROM recordings WHERE id=?", [rec], |r| r.get(0)).unwrap_or_else(|_| "a song".into());
    if approve {
        let changes: Value = serde_json::from_str(&changes)?;
        crate::admin::update_metadata(db, rec, &changes)?;
    }
    db.execute("UPDATE meta_suggestions SET status=?,decided_by=?,decided=?,reason=? WHERE id=?", params![if approve { "approved" } else { "declined" }, admin, now(), reason, id])?;
    let text = if approve { format!("Your fix for {label} was applied.") }
        else if reason.is_empty() { format!("Your fix for {label} wasn't applied.") } else { format!("Your fix for {label} wasn't applied: {reason}") };
    let _ = crate::users::notify(db, user, "metadata", &text, "");
    Ok(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn db() -> (Connection, std::path::PathBuf) {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("tessera-stories-{}-{}.db", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        let _ = std::fs::remove_file(&p);
        (lib::open(&p).unwrap(), p)
    }

    #[test]
    fn recap_counts_a_year_and_a_quarter() {
        let (db, p) = db();
        db.execute("INSERT INTO recordings(id,title,artist,genre,duration) VALUES(1,'A','X','Soul',200),(2,'B','Y','Funk',100)", []).unwrap();
        for (rec, ts) in [(1, "2026-02-03 10:00:00"), (1, "2026-02-04 10:00:00"), (2, "2026-05-01 23:00:00"), (1, "2025-12-31 12:00:00")] {
            db.execute("INSERT INTO play_log(user_id,recording_id,at) VALUES(1,?,CAST(strftime('%s',?) AS INTEGER))", params![rec, ts]).unwrap();
        }
        let y = recap(&db, 1, &json!({"period": "year", "year": 2026})).unwrap();
        assert_eq!(y["plays"], 3);
        assert_eq!(y["top_songs"][0]["title"], "A");
        assert_eq!(y["streak"], 2);
        let q = recap(&db, 1, &json!({"period": "quarter", "year": 2026, "n": 1})).unwrap();
        assert_eq!(q["plays"], 2);
        assert_eq!(recap(&db, 1, &json!({"period": "month", "year": 2026, "n": 5})).unwrap()["plays"], 1);
        assert_eq!(y["years"], json!([2026, 2025]));
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn imported_plays_match_by_name_and_are_not_counted_twice() {
        let (db, p) = db();
        db.execute("INSERT INTO recordings(id,title,artist,duration) VALUES(1,'Maria También','Khruangbin',200),(2,'Other','Nobody',100)", []).unwrap();
        db.execute("INSERT INTO files(id,path,recording_id) VALUES(1,'/m/1.mp3',1),(2,'/m/2.mp3',2)", []).unwrap();
        let rows = json!([[1_600_000_000, "KHRUANGBIN", "Maria Tambien"], [1_600_000_100, "Khruangbin", "Maria También"], [1_600_000_200, "Unknown", "Nope"], [0, "Khruangbin", "Maria También"]]);
        let look = import_plays(&db, 1, &json!({"rows": rows, "commit": false})).unwrap();
        assert_eq!((look["matched"].as_i64(), look["skipped"].as_i64(), look["new"].as_i64()), (Some(2), Some(2), Some(2)));
        let n: i64 = db.query_row("SELECT COUNT(*) FROM play_log", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        assert_eq!(import_plays(&db, 1, &json!({"rows": rows, "commit": true})).unwrap()["inserted"], 2);
        let again = import_plays(&db, 1, &json!({"rows": rows, "commit": true})).unwrap();
        assert_eq!((again["inserted"].as_i64(), again["duplicates"].as_i64()), (Some(0), Some(2)));
        let plays: i64 = db.query_row("SELECT plays FROM user_songs WHERE user_id=1 AND recording_id=1", [], |r| r.get(0)).unwrap();
        assert_eq!(plays, 2);
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn decades_group_by_release_year() {
        let (db, p) = db();
        db.execute("INSERT INTO recordings(id,title,artist,release_date) VALUES(1,'A','X','1974-05-01'),(2,'B','X','1979'),(3,'C','Y','2011-01-01'),(4,'D','Y','')", []).unwrap();
        for i in 1..=4 { db.execute("INSERT INTO files(id,path,recording_id) VALUES(?,?,?)", params![i, format!("/m/{i}.mp3"), i]).unwrap(); }
        let d = decades(&db, 1).unwrap();
        assert_eq!(d["decades"][0]["d"], 1970);
        assert_eq!(d["decades"][0]["n"], 2);
        assert_eq!(d["unknown"], 1);
        assert_eq!(decade_songs(&db, 1, 1970).unwrap()["all"], json!([1, 2]));
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn suggestions_are_reviewed_before_they_change_anything() {
        let (db, p) = db();
        db.execute("INSERT INTO recordings(id,title,artist,album,genre) VALUES(1,'Old','X','','')", []).unwrap();
        assert!(suggest(&db, 2, &json!({"id": 1, "title": "Old"})).is_err());
        suggest(&db, 2, &json!({"id": 1, "title": "New", "genre": "Soul"})).unwrap();
        assert_eq!(pending_count(&db), 1);
        let t: String = db.query_row("SELECT title FROM recordings WHERE id=1", [], |r| r.get(0)).unwrap();
        assert_eq!(t, "Old");
        let id = db.query_row("SELECT id FROM meta_suggestions", [], |r| r.get::<_, i64>(0)).unwrap();
        decide(&db, 1, &json!({"id": id, "approve": true})).unwrap();
        let t: String = db.query_row("SELECT title FROM recordings WHERE id=1", [], |r| r.get(0)).unwrap();
        assert_eq!(t, "New");
        assert!(decide(&db, 1, &json!({"id": id, "approve": true})).is_err());
        let _ = std::fs::remove_file(p);
    }
}
