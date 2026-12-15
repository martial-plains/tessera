use crate::library::{self as lib, Res};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use crate::providers;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

static STREAMS_STARTED: AtomicUsize = AtomicUsize::new(0);
static STREAMS_FAILED: AtomicUsize = AtomicUsize::new(0);
static BYTES_SERVED: AtomicU64 = AtomicU64::new(0);
static ACTIVE_STREAMS: AtomicUsize = AtomicUsize::new(0);

pub fn stream_started() { STREAMS_STARTED.fetch_add(1, Ordering::Relaxed); ACTIVE_STREAMS.fetch_add(1, Ordering::Relaxed); }
pub fn stream_finished(bytes: u64) { BYTES_SERVED.fetch_add(bytes, Ordering::Relaxed); ACTIVE_STREAMS.fetch_sub(1, Ordering::AcqRel); }
pub fn stream_failed(db: &Connection, path: &str, detail: &str) {
    STREAMS_FAILED.fetch_add(1, Ordering::Relaxed);
    let _=db.execute("INSERT INTO delivery_failures(at,path,detail) VALUES(?,?,?)",
        rusqlite::params![now(),path.chars().take(500).collect::<String>(),detail.chars().take(500).collect::<String>()]);
}

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64 }

pub fn audit(db: &Connection, actor_id: i64, actor: &str, action: &str, target: &str, detail: &str) -> Res<()> {
    db.execute("INSERT INTO audit_log(at,actor_id,actor,action,target,detail) VALUES(?,?,?,?,?,?)",
        rusqlite::params![now(), actor_id, actor, action, target, detail])?;
    Ok(())
}

pub fn overview(db: &Connection) -> Res<Value> {
    let now=now();
    let active=now-300;
    let active_sessions=db.query_row("SELECT COUNT(*) FROM playback_state WHERE updated>=?",[active],|r|r.get::<_,i64>(0))?;
    let open_sessions=db.query_row("SELECT COUNT(*) FROM sessions WHERE made>=?",[now-90*86400],|r|r.get::<_,i64>(0))?;
    let top_artists=lib::rows(db,"SELECT artist,COUNT(*) AS songs,SUM(plays) AS plays FROM recordings WHERE trim(artist)!='' GROUP BY artist ORDER BY plays DESC,artist COLLATE NOCASE LIMIT 10")?;
    let top_albums=lib::rows(db,"SELECT album,artist,COUNT(*) AS songs,SUM(plays) AS plays FROM recordings WHERE trim(album)!='' GROUP BY album,artist ORDER BY plays DESC,album COLLATE NOCASE LIMIT 10")?;
    let top_tracks=lib::rows(db,"SELECT id,title,artist,album,plays FROM recordings ORDER BY plays DESC,title COLLATE NOCASE LIMIT 10")?;
    let genres=lib::rows(db,"SELECT genre,COUNT(*) AS songs FROM recordings WHERE trim(genre)!='' GROUP BY genre ORDER BY songs DESC,genre COLLATE NOCASE LIMIT 12")?;
    Ok(json!({"active_sessions":active_sessions,"open_sessions":open_sessions,
        "top_artists":top_artists,"top_albums":top_albums,"top_tracks":top_tracks,"genres":genres}))
}

pub fn users(db: &Connection) -> Res<Value> {
    let users=lib::rows(db,"SELECT u.id,u.name,u.admin,u.role_id,r.name AS role_name,u.display,u.country,u.library_quota,u.stream_limit,u.storage_quota,u.totp_enabled, \
        (SELECT IFNULL(SUM(f.bytes),0) FROM files f WHERE f.owner_id=u.id) AS storage_used, \
        (SELECT COUNT(*) FROM sessions s WHERE s.user_id=u.id) AS sessions, \
        (SELECT COUNT(*) FROM user_songs x WHERE x.user_id=u.id AND x.in_library=1) AS library_songs, \
        (SELECT COUNT(*) FROM playlists p WHERE p.user_id=u.id) AS playlists, \
        (SELECT SUM(plays) FROM user_songs x WHERE x.user_id=u.id) AS plays \
        FROM users u LEFT JOIN roles r ON r.id=u.role_id ORDER BY u.admin DESC,u.name COLLATE NOCASE")?;
    let devices=lib::rows(db,"SELECT p.user_id,u.name,p.device_id,p.updated,p.state FROM playback_state p JOIN users u ON u.id=p.user_id ORDER BY p.updated DESC")?;
    Ok(json!({"users":users,"devices":devices}))
}

pub fn analytics(db: &Connection) -> Res<Value> {
    let mut totals=lib::rows(db,"SELECT COUNT(*) AS users,(SELECT SUM(plays) FROM user_songs) AS plays,(SELECT COUNT(*) FROM playlists) AS playlists FROM users")?;
    let by_user=lib::rows(db,"SELECT u.id,u.name,SUM(IFNULL(x.plays,0)) AS plays,COUNT(DISTINCT x.recording_id) AS heard \
        FROM users u LEFT JOIN user_songs x ON x.user_id=u.id GROUP BY u.id,u.name ORDER BY plays DESC,u.name COLLATE NOCASE")?;
    Ok(json!({"totals":totals.pop(),"by_user":by_user,
        "most_replayed":lib::rows(db,"SELECT r.id,r.title,r.artist,r.album,r.plays FROM recordings r ORDER BY r.plays DESC LIMIT 15")?}))
}

pub fn audit_history(db: &Connection) -> Res<Value> {
    Ok(json!({"events":lib::rows(db,"SELECT id,at,actor_id,actor,action,target,detail FROM audit_log ORDER BY id DESC LIMIT 200")?}))
}

pub fn metadata_search(db: &Connection, term: &str) -> Res<Value> {
    let term=format!("%{}%",term.trim().to_lowercase());
    let mut query=db.prepare("SELECT r.id,r.title,r.artist,r.album,r.genre,r.isrc,r.release_date,r.composer, \
        (SELECT disc_number FROM files f WHERE f.recording_id=r.id AND f.track_number>0 ORDER BY f.disc_number,f.track_number LIMIT 1) AS disc_number, \
        (SELECT track_number FROM files f WHERE f.recording_id=r.id AND f.track_number>0 ORDER BY f.disc_number,f.track_number LIMIT 1) AS track_number \
        FROM recordings r WHERE LOWER(COALESCE(r.title,'' )||' '||COALESCE(r.artist,'')||' '||COALESCE(r.album,'')||' '||COALESCE(r.genre,'')) LIKE ? \
        ORDER BY r.artist COLLATE NOCASE,r.album COLLATE NOCASE,r.title COLLATE NOCASE LIMIT 200")?;
    let rows=query.query_map([term],|r|Ok(json!({
        "id":r.get::<_,i64>(0)?,"title":r.get::<_,Option<String>>(1)?.unwrap_or_default(),"artist":r.get::<_,Option<String>>(2)?.unwrap_or_default(),
        "album":r.get::<_,Option<String>>(3)?.unwrap_or_default(),"genre":r.get::<_,Option<String>>(4)?.unwrap_or_default(),"isrc":r.get::<_,Option<String>>(5)?.unwrap_or_default(),
        "release_date":r.get::<_,Option<String>>(6)?.unwrap_or_default(),"composer":r.get::<_,Option<String>>(7)?.unwrap_or_default(),
        "disc_number":r.get::<_,Option<i64>>(8)?.unwrap_or(0),"track_number":r.get::<_,Option<i64>>(9)?.unwrap_or(0)
    })))?.collect::<Result<Vec<_>,_>>()?;
    Ok(json!({"records":rows}))
}

pub fn update_metadata(db: &Connection, id: i64, value: &Value) -> Res<Value> {
    let fields=["title","artist","album","genre","isrc","release_date","composer"];
    let mut set=Vec::new();
    let mut params_vec:Vec<rusqlite::types::Value>=Vec::new();
    for field in fields {
        if let Some(text)=value[field].as_str() {
            let text=text.trim().chars().take(500).collect::<String>();
            set.push(format!("{field}=?"));
            params_vec.push(rusqlite::types::Value::Text(text));
        }
    }
    if set.is_empty() { return Err("No metadata fields supplied".into()) }
    let sql=format!("UPDATE recordings SET {} WHERE id=?",set.join(","));
    let mut vals=params_vec; vals.push(rusqlite::types::Value::Integer(id));
    let changed=db.execute(&sql,rusqlite::params_from_iter(vals))?;
    if changed==0 { return Err("Recording not found".into()) }
    let title=value["title"].as_str().unwrap_or("");
    let artist=value["artist"].as_str().unwrap_or("");
    if !title.is_empty() || !artist.is_empty() {
        let current=db.query_row("SELECT title,artist FROM recordings WHERE id=?",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?;
        db.execute("UPDATE recordings SET song_key=? WHERE id=?",
            rusqlite::params![lib::song_key(&current.1,&current.0),id])?;
    }
    let disc=value["disc_number"].as_i64().unwrap_or(-1);
    let track=value["track_number"].as_i64().unwrap_or(-1);
    if disc>=0 || track>=0 {
        let old: Option<(i64,i64)> = db.query_row("SELECT (SELECT disc_number FROM files WHERE recording_id=? ORDER BY disc_number,track_number LIMIT 1), \
            (SELECT track_number FROM files WHERE recording_id=? ORDER BY disc_number,track_number LIMIT 1)",[id,id],|r|Ok((r.get(0).unwrap_or(0),r.get(1).unwrap_or(0)))).ok();
        let _=old;
        if disc>=0 { db.execute("UPDATE files SET disc_number=? WHERE recording_id=?", [disc,id])?; }
        if track>=0 { db.execute("UPDATE files SET track_number=? WHERE recording_id=?", [track,id])?; }
    }
    Ok(json!({"id":id}))
}

pub fn batch_metadata(db: &Connection, ids: &[i64], field: &str, value: &str) -> Res<usize> {
    if !["artist","album","genre","release_date","composer"].contains(&field) { return Err("Unknown batch metadata field".into()) }
    if ids.is_empty() || ids.len()>500 { return Err("Select between 1 and 500 recordings".into()) }
    let placeholders=std::iter::repeat_n("?",ids.len()).collect::<Vec<_>>().join(",");
    let sql=format!("UPDATE recordings SET {field}=? WHERE id IN ({placeholders})");
    let mut vals=vec![rusqlite::types::Value::Text(value.trim().chars().take(500).collect())];
    vals.extend(ids.iter().map(|id|rusqlite::types::Value::Integer(*id)));
    let changed=db.execute(&sql,rusqlite::params_from_iter(vals))?;
    Ok(changed as usize)
}

pub fn refresh_art(db: &Connection, artist: &str, album: Option<&str>) -> Res<()> {
    let key=album.map(|a|providers::album_key(artist,a)).unwrap_or_else(||providers::artist_key(artist));
    db.execute("DELETE FROM art_cache WHERE key=?", [key])?;
    Ok(())
}

fn resource_metrics() -> Value {
    let pid=std::process::id();
    #[cfg(target_os="linux")]
    {
        let rss=std::fs::read_to_string("/proc/self/status").ok().and_then(|text|text.lines().find(|line|line.starts_with("VmRSS:"))
            .and_then(|line|line.split_whitespace().nth(1)).and_then(|n|n.parse::<u64>().ok()).map(|kb|kb*1024)).unwrap_or(0);
        let cpu_ticks=std::fs::read_to_string("/proc/self/stat").ok().and_then(|text|text.rsplitn(2,' ').next().map(|_|text.split_whitespace().nth(13).and_then(|n|n.parse::<u64>().ok()).unwrap_or(0)
            .saturating_add(text.split_whitespace().nth(14).and_then(|n|n.parse::<u64>().ok()).unwrap_or(0)))).unwrap_or(0);
        return json!({"rss_bytes":rss,"cpu_ticks":cpu_ticks,"platform":"linux","pid":pid});
    }
    #[cfg(target_os="macos")]
    {
        let output=std::process::Command::new("ps").args(["-o","pid=,%cpu=,rss=","-p",&pid.to_string()]).output();
        if let Ok(output)=output {
            let fields=String::from_utf8_lossy(&output.stdout).split_whitespace().map(String::from).collect::<Vec<_>>();
            let cpu=fields.get(1).and_then(|v|v.parse::<f64>().ok()).unwrap_or(0.0);
            let rss=fields.get(2).and_then(|v|v.parse::<u64>().ok()).unwrap_or(0)*1024;
            return json!({"rss_bytes":rss,"cpu_percent":cpu,"platform":"macos","pid":pid});
        }
    }
    json!({"rss_bytes":0,"cpu_percent":0,"platform":"unknown","pid":pid})
}

pub fn streaming(db: &Connection) -> Res<Value> {
    let now=now();
    let active_all=lib::rows(db,"SELECT p.user_id,u.name,p.device_id,p.updated,p.state \
        FROM playback_state p JOIN users u ON u.id=p.user_id ORDER BY p.updated DESC")?;
    let mut streams=Vec::new();let mut quality=serde_json::Map::new();
    for mut row in active_all.into_iter().filter(|row|row["updated"].as_i64().unwrap_or(0)>=now-300) {
        let state=row["state"].as_str().and_then(|s|serde_json::from_str::<Value>(s).ok()).unwrap_or(json!({}));
        let kind=state["kind"].as_str().unwrap_or("unknown").to_string();
        let format=state["quality"].as_str().unwrap_or("unknown").to_string();
        row.insert("kind".into(),json!(kind));row.insert("quality".into(),json!(format));
        let count=quality.get_mut(&format).and_then(|v|v.as_i64()).unwrap_or(0)+1;
        quality.insert(format,json!(count));
        streams.push(Value::Object(row));
    }
    let failures=lib::rows(db,"SELECT id,at,actor,target,detail FROM audit_log \
        WHERE action LIKE '%failed%' OR action LIKE '%playback%' OR action LIKE '%stream%' ORDER BY id DESC LIMIT 50")?;
    let delivered_failures=lib::rows(db,"SELECT id,at,path,detail FROM delivery_failures ORDER BY id DESC LIMIT 50")?;
    let resources=resource_metrics();
    Ok(json!({"active":streams,"quality":quality,"failures":failures,
        "delivered_failures":delivered_failures,
        "delivery":{"active":ACTIVE_STREAMS.load(Ordering::Relaxed),"started":STREAMS_STARTED.load(Ordering::Relaxed),"failed":STREAMS_FAILED.load(Ordering::Relaxed),"bytes":BYTES_SERVED.load(Ordering::Relaxed)},
        "resources":resources,
        "queues":lib::rows(db,"SELECT status,COUNT(*) AS tasks FROM task_runs GROUP BY status")?}))
}

pub fn security(db: &Connection) -> Res<Value> {
    let now=now();
    let events=lib::rows(db,"SELECT id,at,username,success FROM login_events ORDER BY id DESC LIMIT 200")?;
    let failed: i64=db.query_row("SELECT COUNT(*) FROM login_events WHERE success=0 AND at>=?",[now-86400],|r|r.get(0))?;
    let locked=lib::rows(db,"SELECT username,COUNT(*) AS attempts,MAX(at) AS latest FROM login_events \
        WHERE success=0 GROUP BY username HAVING COUNT(*)>=5 ORDER BY latest DESC")?;
    Ok(json!({"failed_24h":failed,"events":events,"locked":locked,
        "recent_sessions":lib::rows(db,"SELECT s.user_id,u.name,s.made,s.token FROM sessions s JOIN users u ON u.id=s.user_id ORDER BY s.made DESC LIMIT 200")?,
        "audit":lib::rows(db,"SELECT id,at,actor,action,target,detail FROM audit_log ORDER BY id DESC LIMIT 100")?}))
}

pub fn curation(db: &Connection) -> Res<Value> {
    let featured_album=db.query_row("SELECT value FROM server WHERE key='featured_album'",[],|r|r.get::<_,String>(0)).unwrap_or_default();
    let featured_artist=db.query_row("SELECT value FROM server WHERE key='featured_artist'",[],|r|r.get::<_,String>(0)).unwrap_or_default();
    let featured_playlist=db.query_row("SELECT value FROM server WHERE key='featured_playlist'",[],|r|r.get::<_,String>(0)).unwrap_or_default();
    let announcement=announcement(db)?;
    let home_sections: Vec<String> = db.query_row("SELECT value FROM server WHERE key='home_sections'", [], |r| r.get::<_, String>(0))
        .ok().and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
    Ok(json!({"featured_album":featured_album,"featured_artist":featured_artist,"featured_playlist":featured_playlist,"announcement":announcement,
        "home_sections":home_sections,
        "albums":lib::rows(db,"SELECT DISTINCT album,artist FROM recordings WHERE trim(album)!='' ORDER BY album COLLATE NOCASE LIMIT 200")?,
        "artists":lib::rows(db,"SELECT DISTINCT artist FROM recordings WHERE trim(artist)!='' ORDER BY artist COLLATE NOCASE LIMIT 200")?,
        "playlists":lib::rows(db,"SELECT id,name FROM playlists ORDER BY name COLLATE NOCASE")?}))
}

const HOME_SECTIONS: &[&str] = &["pins","upnext","recent","fresh","stations","foryou","charts","added"];

pub fn set_home_layout(db: &Connection, sections: &[String]) -> Res<()> {
    if sections.len() > HOME_SECTIONS.len() || sections.iter().any(|id| !HOME_SECTIONS.contains(&id.as_str())) {
        return Err("Unknown or duplicate homepage section".into());
    }
    let mut seen = std::collections::HashSet::new();
    if sections.iter().any(|id| !seen.insert(id)) {
        return Err("A homepage section can only appear once".into());
    }
    let value = if sections.is_empty() { String::new() } else { serde_json::to_string(sections)? };
    db.execute("INSERT OR REPLACE INTO server(key,value) VALUES('home_sections',?)", [value])?;
    Ok(())
}

pub fn set_curation(db: &Connection, key: &str, value: &str) -> Res<()> {
    if !["featured_album","featured_artist","featured_playlist"].contains(&key) { return Err("Unknown curation setting".into()) }
    db.execute("INSERT OR REPLACE INTO server(key,value) VALUES(?,?)",rusqlite::params![key,value.trim().chars().take(500).collect::<String>()])?;
    Ok(())
}

pub fn recommendations(db: &Connection) -> Res<Value> {
    let get=|key:&str|db.query_row("SELECT value FROM server WHERE key=?",[key],|r|r.get::<_,String>(0)).unwrap_or_else(|_| {
        match key {
            "recommendation_weight_history" => "70".to_string(),
            "recommendation_weight_familiarity" => "50".to_string(),
            "recommendation_discovery" => "50".to_string(),
            _ => String::new(),
        }
    });
    Ok(json!({
        "history":get("recommendation_weight_history"),"familiarity":get("recommendation_weight_familiarity"),"discovery":get("recommendation_discovery"),
        "exclusions":lib::rows(db,"SELECT kind,value FROM recommendation_exclusions ORDER BY kind,value")?,
        "rare":lib::rows(db,"SELECT id,title,artist,album,plays FROM recordings WHERE plays<=1 ORDER BY plays,artist COLLATE NOCASE LIMIT 30")?
    }))
}

pub fn set_recommendation(db: &Connection,key:&str,value:&str)->Res<()> {
    if !["recommendation_weight_history","recommendation_weight_familiarity","recommendation_discovery"].contains(&key) { return Err("Unknown recommendation setting".into()) }
    let n:i32=value.parse::<i32>().unwrap_or(0).clamp(0,100);
    db.execute("INSERT OR REPLACE INTO server(key,value) VALUES(?,?)",rusqlite::params![key,n.to_string()])?;
    Ok(())
}

pub fn set_recommendation_exclusion(db: &Connection,kind:&str,value:&str)->Res<()> {
    if !["artist","recording","genre"].contains(&kind) { return Err("Unknown exclusion type".into()) }
    let value=value.trim();
    if value.is_empty() { return Err("Enter an artist, recording or genre".into()) }
    db.execute("INSERT OR IGNORE INTO recommendation_exclusions(kind,value) VALUES(?,?)",rusqlite::params![kind,value.chars().take(500).collect::<String>()])?;
    Ok(())
}

pub fn remove_recommendation_exclusion(db: &Connection,kind:&str,value:&str)->Res<()> {
    db.execute("DELETE FROM recommendation_exclusions WHERE kind=? AND value=?",[kind,value])?;
    Ok(())
}

pub fn playlist_intelligence(db: &Connection) -> Res<Value> {
    let playlists=lib::rows(db,"SELECT p.id,p.name,COUNT(e.id) AS tracks, \
        SUM(IFNULL(r.duration,0)) AS seconds FROM playlists p \
        LEFT JOIN entries e ON e.playlist_id=p.id LEFT JOIN recordings r ON r.id=e.recording_id \
        GROUP BY p.id,p.name ORDER BY p.name COLLATE NOCASE")?;
    let mut details=Vec::new();
    for playlist in playlists {
        let id=playlist["id"].as_i64().unwrap_or(0);
        let mut query=db.prepare("SELECT r.id,r.title,r.artist,r.album,r.genre,r.duration, \
            GROUP_CONCAT(m.mood) AS moods FROM entries e JOIN recordings r ON r.id=e.recording_id \
            LEFT JOIN moods m ON m.recording_id=r.id WHERE e.playlist_id=? GROUP BY r.id,r.title,r.artist,r.album,r.genre,r.duration \
            ORDER BY IFNULL(e.position,e.id)")?;
        let tracks=query.query_map([id],|row|Ok(json!({
            "title":row.get::<_,String>(1)?,"artist":row.get::<_,String>(2)?,"genre":row.get::<_,String>(4)?,
            "duration":row.get::<_,f64>(5).unwrap_or(0.0),"moods":row.get::<_,Option<String>>(6)?.unwrap_or_default()
        })))?.collect::<Result<Vec<_>,_>>()?;
        let mut abrupt=0;let mut previous_artist:String=String::new();
        for track in &tracks {
            let artist=track["artist"].as_str().unwrap_or("");
            if !previous_artist.is_empty() && !artist.is_empty() && previous_artist!=artist { abrupt+=1 }
            previous_artist=artist.to_string();
        }
        let genres=tracks.iter().filter_map(|t|t["genre"].as_str()).filter(|g|!g.is_empty()).count();
        details.push(json!({"id":id,"name":playlist["name"],"tracks":playlist["tracks"],"seconds":playlist["seconds"],"abrupt_artist_changes":abrupt,"genre_entries":genres}));
    }
    Ok(json!({"playlists":details}))
}
pub fn set_announcement(db: &Connection, text: &str, kind: &str, expires: i64) -> Res<()> {
    db.execute("UPDATE announcements SET active=0", [])?;
    if text.trim().is_empty() { return Ok(()) }
    db.execute("INSERT INTO announcements(text,kind,active,created,expires) VALUES(?,?,1,?,NULLIF(?,0))",
        rusqlite::params![text.trim(), kind, now(), expires])?;
    Ok(())
}

pub fn announcement(db: &Connection) -> Res<Value> {
    let row: Option<(String,String)> = db.query_row(
        "SELECT text,kind FROM announcements WHERE active=1 AND (expires IS NULL OR expires>?) ORDER BY id DESC LIMIT 1",
        [now()],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    Ok(match row {Some((text,kind))=>json!({"active":true,"text":text,"kind":kind}),None=>json!({"active":false})})
}

pub fn library_report(db: &Connection, db_path: &Path) -> Res<Value> {
    let counts = json!({
        "songs": db.query_row("SELECT COUNT(*) FROM recordings", [], |r| r.get::<_, i64>(0))?,
        "albums": db.query_row("SELECT COUNT(DISTINCT album) FROM recordings WHERE trim(album)!=''", [], |r| r.get::<_, i64>(0))?,
        "artists": db.query_row("SELECT COUNT(DISTINCT artist) FROM recordings WHERE trim(artist)!=''", [], |r| r.get::<_, i64>(0))?,
        "genres": db.query_row("SELECT COUNT(DISTINCT genre) FROM recordings WHERE trim(genre)!=''", [], |r| r.get::<_, i64>(0))?,
        "playlists": db.query_row("SELECT COUNT(*) FROM playlists", [], |r| r.get::<_, i64>(0))?,
        "files": db.query_row("SELECT COUNT(*) FROM files", [], |r| r.get::<_, i64>(0))?
    });

    let mut missing_counts = serde_json::Map::new();
    for (field, sql) in [
        ("title", "SELECT COUNT(*) FROM recordings WHERE trim(title)=''"),
        ("artist", "SELECT COUNT(*) FROM recordings WHERE trim(artist)=''"),
        ("album", "SELECT COUNT(*) FROM recordings WHERE trim(album)=''"),
        ("genre", "SELECT COUNT(*) FROM recordings WHERE trim(genre)=''"),
        ("track_number", "SELECT COUNT(*) FROM recordings r WHERE trim(r.album)!='' AND \
            (SELECT COUNT(*) FROM recordings a WHERE a.album=r.album)>1 AND \
            NOT EXISTS(SELECT 1 FROM files f WHERE f.recording_id=r.id AND f.track_number>0)")
    ] {
        missing_counts.insert(field.into(), json!(db.query_row(sql, [], |r| r.get::<_, i64>(0))?));
    }

    let mut incomplete = Vec::new();
    for mut row in lib::rows(db, "SELECT r.id,r.title,r.artist,r.album,r.genre, \
        COUNT(*) OVER(PARTITION BY r.album) AS album_tracks, \
        (SELECT track_number FROM files WHERE recording_id=r.id AND track_number>0 ORDER BY disc_number,track_number LIMIT 1) AS track_number \
        FROM recordings r ORDER BY r.artist COLLATE NOCASE,r.album COLLATE NOCASE,r.title COLLATE NOCASE")? {
        let mut missing = Vec::new();
        for field in ["title", "artist", "album", "genre"] {
            if row[field].as_str().is_none_or(|value| value.trim().is_empty()) {
                missing.push(field);
            }
        }
        let album = row["album"].as_str().unwrap_or("");
        let is_multi_track = !album.trim().is_empty() && row["album_tracks"].as_i64().unwrap_or(0) > 1;
        if is_multi_track && row["track_number"].as_i64().unwrap_or(0) == 0 { missing.push("track number") }
        if !missing.is_empty() {
            row.insert("missing".into(), json!(missing));
            incomplete.push(Value::Object(row));
        }
    }
    let total_incomplete = incomplete.len();
    incomplete.truncate(100);

    let quality = lib::rows(db, "SELECT format,COUNT(*) AS files, \
        SUM(CASE WHEN lossless=1 THEN 1 ELSE 0 END) AS lossless, \
        MAX(rate) AS max_rate,MAX(bits) AS max_bits,MAX(bitrate) AS max_bitrate \
        FROM files GROUP BY format ORDER BY format COLLATE NOCASE")?;

    let mut local_bytes = 0u64;
    let mut missing_files = Vec::new();
    for row in lib::rows(db, "SELECT id,path,folder FROM files ORDER BY path")? {
        let path = row["path"].as_str().unwrap_or("");
        let folder=row["folder"].as_str().unwrap_or("");
        if path.starts_with("http://") || path.starts_with("https://") || folder.starts_with("archive.org:") || folder.starts_with("remote:") {
            continue;
        }
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => local_bytes = local_bytes.saturating_add(meta.len()),
            _ => missing_files.push(row),
        }
    }
    let total_missing_files = missing_files.len();
    missing_files.truncate(100);

    let mut unavailable_sources = Vec::new();
    for row in lib::rows(db, "SELECT f.path,IFNULL(n.name,'') AS name FROM folders f LEFT JOIN names n ON n.source=f.path ORDER BY f.path")? {
        let path = row["path"].as_str().unwrap_or("");
        if !Path::new(path).is_dir() { unavailable_sources.push(row); }
    }

    let db_bytes = ["", "-wal"].iter().map(|suffix| {
        let mut path = db_path.as_os_str().to_os_string();
        path.push(suffix);
        std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    }).sum::<u64>();
    let duplicate_candidates = lib::rows(db,
        "SELECT song_key,COUNT(*) AS recordings,GROUP_CONCAT(id) AS ids FROM recordings \
         WHERE trim(song_key)!='' GROUP BY song_key HAVING COUNT(*)>1 ORDER BY recordings DESC LIMIT 100")?;

    Ok(json!({
        "counts":counts,
        "missing_counts":missing_counts,
        "incomplete_total":total_incomplete,
        "incomplete":incomplete,
        "quality":quality,
        "local_audio_bytes":local_bytes,
        "database_bytes":db_bytes,
        "missing_files_total":total_missing_files,
        "missing_files":missing_files,
        "unavailable_sources":unavailable_sources,
        "duplicate_candidates":duplicate_candidates
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_metadata_gaps_quality_and_unavailable_sources() {
        let path = std::env::temp_dir().join(format!("crate-admin-report-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = lib::open(&path).unwrap();
        db.execute("INSERT INTO recordings(title,artist,album,genre,song_key) VALUES('One','Artist','Album','','artist|one'),('Two','Artist','Album','','artist|two')", []).unwrap();
        db.execute("INSERT INTO files(path,folder,recording_id,format,lossless,bits,rate,bitrate,track_number,disc_number) VALUES('/not/there/one.flac','/gone',1,'FLAC',1,24,96000,0,1,1)", []).unwrap();
        db.execute("INSERT INTO folders(path) VALUES('/gone')", []).unwrap();
        let report = library_report(&db, &path).unwrap();
        assert_eq!(report["counts"]["songs"], 2);
        assert_eq!(report["missing_counts"]["genre"], 2);
        assert_eq!(report["missing_counts"]["track_number"], 1);
        assert_eq!(report["quality"][0]["format"], "FLAC");
        assert_eq!(report["missing_files_total"], 1);
        assert_eq!(report["unavailable_sources"].as_array().unwrap().len(), 1);
        drop(db);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("db-wal"));
        let _ = std::fs::remove_file(path.with_extension("db-shm"));
    }

    #[test]
    fn metadata_search_update_and_batch() {
        let path = std::env::temp_dir().join(format!("crate-admin-metadata-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = lib::open(&path).unwrap();
        db.execute("INSERT INTO recordings(title,artist,album,genre,song_key) VALUES('Old','Artist','Album','', 'artist|old')", []).unwrap();
        let id=db.last_insert_rowid();
        db.execute("INSERT INTO files(path,folder,recording_id,format,lossless,bits,rate,bitrate,track_number,disc_number) VALUES('/tmp/a.flac','/tmp',?,'FLAC',1,24,96000,0,1,1)", [id]).unwrap();
        let found=metadata_search(&db,"artist").unwrap();
        assert_eq!(found["records"][0]["id"], id);
        update_metadata(&db,id,&json!({"title":"New","artist":"New Artist","genre":"Jazz","track_number":2,"disc_number":1})).unwrap();
        let (title,artist,genre,track)=db.query_row("SELECT r.title,r.artist,r.genre,(SELECT track_number FROM files WHERE recording_id=r.id LIMIT 1) FROM recordings r WHERE r.id=?",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?))).unwrap();
        assert_eq!((title.as_str(),artist.as_str(),genre.as_str(),track),( "New","New Artist","Jazz",2));
        assert_eq!(batch_metadata(&db,&[id],"composer","Composer").unwrap(),1);
        drop(db);
        let _=std::fs::remove_file(&path);
    }

    #[test]
    fn delivery_metrics_and_resource_sample_are_readable() {
        let path=std::env::temp_dir().join(format!("crate-admin-streaming-{}.db",std::process::id()));
        let _=std::fs::remove_file(&path);
        let db=lib::open(&path).unwrap();
        stream_started();
        stream_finished(4096);
        stream_failed(&db,"/audio/123","Test playback failure");
        let report=streaming(&db).unwrap();
        assert!(report["delivery"]["started"].as_u64().unwrap_or(0)>=1);
        assert!(report["delivery"]["bytes"].as_u64().unwrap_or(0)>=4096);
        assert!(report["delivery"]["failed"].as_u64().unwrap_or(0)>=1);
        assert!(report["resources"]["pid"].as_u64().is_some());
        drop(db);
        let _=std::fs::remove_file(&path);
    }

    #[test]
    fn shared_home_layout_accepts_only_known_unique_sections_and_can_reset() {
        let db=Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE server(key TEXT PRIMARY KEY,value TEXT)").unwrap();
        let sections=vec!["recent".to_string(),"pins".to_string()];
        set_home_layout(&db,&sections).unwrap();
        let saved:String=db.query_row("SELECT value FROM server WHERE key='home_sections'",[],|r|r.get(0)).unwrap();
        assert_eq!(serde_json::from_str::<Vec<String>>(&saved).unwrap(),sections);
        assert!(set_home_layout(&db,&["pins".into(),"pins".into()]).is_err());
        assert!(set_home_layout(&db,&["unknown".into()]).is_err());
        set_home_layout(&db,&[]).unwrap();
        let reset:String=db.query_row("SELECT value FROM server WHERE key='home_sections'",[],|r|r.get(0)).unwrap();
        assert!(reset.is_empty());
    }
}
