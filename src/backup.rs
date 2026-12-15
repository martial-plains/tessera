use crate::library::{self as lib, Res};
use rusqlite::{Connection, OpenFlags, backup::Backup};
use std::{path::{Path, PathBuf}, time::{Duration, SystemTime, UNIX_EPOCH}};

fn beside(db_path: &Path, end: &str) -> PathBuf {
    let mut p = db_path.as_os_str().to_os_string();
    p.push(end);
    p.into()
}

fn copy(from: &Connection, to: &mut Connection) -> Res<()> {
    Backup::new(from, to)?.run_to_completion(500, Duration::from_millis(10), None)?;
    Ok(())
}

pub fn make(db_path: &Path) -> Res<Vec<u8>> {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let temp = beside(db_path, &format!(".backup-{}-{nonce}", std::process::id()));
    let result = (|| -> Res<Vec<u8>> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        drop(options.open(&temp)?);
        let mut out = Connection::open(&temp)?;
        copy(&lib::open(db_path)?, &mut out)?;
        out.execute_batch("PRAGMA secure_delete=ON; DELETE FROM sessions; PRAGMA journal_mode=DELETE; VACUUM;")?;
        drop(out);
        Ok(std::fs::read(&temp)?)
    })();
    let _ = std::fs::remove_file(&temp);
    result
}

pub fn check(upload: &Path) -> Res<serde_json::Value> {
    let wrong = "That is not a Tessera backup";
    let source = Connection::open_with_flags(upload, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let one = |sql: &str| -> Res<i64> { Ok(source.query_row(sql, [], |r| r.get(0)).map_err(|_| wrong)?) };
    let sound: String = source.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|_| wrong)?;
    let admins=one("SELECT COUNT(*) FROM users WHERE admin=1")?;
    let recordings=one("SELECT COUNT(*) FROM recordings")?;
    if sound != "ok" || admins == 0 || one("SELECT COUNT(*) FROM sqlite_master WHERE type IN ('trigger','view')")? > 0 {
        return Err(wrong.into());
    }
    Ok(serde_json::json!({"valid":true,"admins":admins,"recordings":recordings}))
}

pub fn scheduled(db_path: &Path, keep: usize) -> Res<String> {
    let parent = db_path.parent().unwrap_or_else(|| Path::new(".")).join("backups");
    std::fs::create_dir_all(&parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o700))?;
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let final_path = parent.join(format!("crate-{stamp:020}.db"));
    let mut temp = final_path.as_os_str().to_os_string();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    let result = (|| -> Res<()> {
        let bytes = make(db_path)?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        use std::io::Write;
        options.open(&temp)?.write_all(&bytes)?;
        std::fs::rename(&temp, &final_path)?;
        Ok(())
    })();
    if result.is_err() { let _ = std::fs::remove_file(&temp); }
    result?;
    let mut backups: Vec<_> = std::fs::read_dir(&parent)?.filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("crate-") && entry.path().extension().is_some_and(|ext| ext == "db"))
        .collect();
    backups.sort_by_key(|entry| entry.file_name());
    let remove = backups.len().saturating_sub(keep.max(1));
    for entry in backups.into_iter().take(remove) { std::fs::remove_file(entry.path())?; }
    Ok(final_path.to_string_lossy().into_owned())
}

pub fn restore(db_path: &Path, upload: &Path) -> Res<()> {
    let source = Connection::open_with_flags(upload, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    check(upload)?;
    let mut live = lib::open(db_path)?;
    let kept = beside(db_path, ".before-restore");
    let _ = std::fs::remove_file(&kept);
    copy(&live, &mut Connection::open(&kept)?)?;
    copy(&source, &mut live)?;
    live.execute("DELETE FROM sessions", [])?;
    drop(live);
    crate::secrets::lock_saved(&lib::open(db_path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduled_backup_is_private_valid_and_retention_limited() {
        let dir = std::env::temp_dir().join(format!("crate-backup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("crate.db");
        let db = lib::open(&db_path).unwrap();
        db.execute("INSERT INTO users(name,hash,admin) VALUES('admin','',1)", []).unwrap();
        drop(db);
        let first = PathBuf::from(scheduled(&db_path, 1).unwrap());
        assert!(check(&first).unwrap()["valid"].as_bool().unwrap());
        let second = PathBuf::from(scheduled(&db_path, 1).unwrap());
        assert!(second.exists());
        assert_eq!(std::fs::read_dir(dir.join("backups")).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&second).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_replaces_database_keeps_pre_restore_copy_and_revokes_sessions() {
        let dir = std::env::temp_dir().join(format!("crate-restore-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("crate.db");
        {
            let db = lib::open(&db_path).unwrap();
            db.execute("INSERT INTO users(name,hash,admin) VALUES('admin','',1)", []).unwrap();
            db.execute("INSERT INTO server(key,value) VALUES('marker','before')", []).unwrap();
        }
        let backup_path = dir.join("restore-point.db");
        std::fs::write(&backup_path, make(&db_path).unwrap()).unwrap();
        {
            let db = lib::open(&db_path).unwrap();
            db.execute("UPDATE server SET value='after' WHERE key='marker'", []).unwrap();
            db.execute("INSERT INTO sessions(token,user_id,made) VALUES('active',1,1)", []).unwrap();
        }

        restore(&db_path, &backup_path).unwrap();

        let restored = lib::open(&db_path).unwrap();
        let marker:String=restored.query_row("SELECT value FROM server WHERE key='marker'",[],|r|r.get(0)).unwrap();
        let sessions:i64=restored.query_row("SELECT COUNT(*) FROM sessions",[],|r|r.get(0)).unwrap();
        assert_eq!(marker,"before");
        assert_eq!(sessions,0);
        assert!(db_path.with_file_name("crate.db.before-restore").exists());
        drop(restored);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
