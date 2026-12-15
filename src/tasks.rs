use crate::library::{self as lib, Res};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{collections::HashSet, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, LazyLock, Mutex}, time::{SystemTime, UNIX_EPOCH}};

static CANCELLED: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
static BACKUP_RUNNING: AtomicBool = AtomicBool::new(false);

struct BackupRun;
impl Drop for BackupRun {
    fn drop(&mut self) { BACKUP_RUNNING.store(false, Ordering::Release); }
}

fn now() -> Res<i64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64)
}

pub fn start(db_path: &Path, task: &str, label: &str, message: &str) -> Res<i64> {
    start_with(db_path, task, label, message, &json!({}))
}

pub fn start_with(db_path: &Path, task: &str, label: &str, message: &str, args: &Value) -> Res<i64> {
    let db = lib::open(db_path)?;
    let started = now()?;
    db.execute("INSERT INTO task_runs(task,label,status,message,started,args) VALUES(?,?,'running',?,?,?)",
        params![task, label, message, started, args.to_string()])?;
    let id = db.last_insert_rowid();
    db.execute("DELETE FROM task_runs WHERE id NOT IN (SELECT id FROM task_runs ORDER BY id DESC LIMIT 100)", [])?;
    CANCELLED.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    Ok(id)
}

pub fn update(db_path: &Path, id: i64, message: &str) {
    let result = (|| -> Res<()> {
        let db = lib::open(db_path)?;
        db.execute("UPDATE task_runs SET message=? WHERE id=? AND status='running'", params![message, id])?;
        Ok(())
    })();
    if let Err(e) = result { eprintln!("Could not update task {id}: {e}") }
}

pub fn finish(db_path: &Path, id: i64, status: &str, message: &str) {
    let result = (|| -> Res<()> {
        let db = lib::open(db_path)?;
        db.execute("UPDATE task_runs SET status=?,message=?,finished=? WHERE id=? AND status='running'",
            params![status, message, now()?, id])?;
        let label: String = db.query_row("SELECT label FROM task_runs WHERE id=?", [id], |r| r.get(0)).unwrap_or_default();
        crate::ops::emit("task_finished", serde_json::json!({ "task": label, "status": status, "message": message.chars().take(300).collect::<String>() }));
        Ok(())
    })();
    if let Err(e) = result { eprintln!("Could not finish task {id}: {e}") }
    CANCELLED.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
}

pub fn cancel(db: &Connection, id: i64) -> Res<()> {
    let changed = db.execute("UPDATE task_runs SET cancel_requested=1,message='Cancellation requested' WHERE id=? AND status='running'", [id])?;
    if changed == 0 { return Err("That task is no longer running".into()) }
    CANCELLED.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
    Ok(())
}

pub fn cancelled(_db_path: &Path, id: i64) -> bool {
    CANCELLED.lock().unwrap_or_else(|e| e.into_inner()).contains(&id)
}

pub fn retry(db: &Connection, id: i64) -> Res<Value> {
    let row: Option<(String, String)> = db.query_row("SELECT task,args FROM task_runs WHERE id=? AND status!='running'", [id],
        |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let Some((task, args)) = row else { return Err("That task cannot be retried".into()) };
    Ok(json!({ "task": task, "args": serde_json::from_str::<Value>(&args)? }))
}

pub fn clear_finished(db: &Connection) -> Res<()> {
    db.execute("DELETE FROM task_runs WHERE status!='running'", [])?;
    Ok(())
}

pub fn start_maintenance(db_path: PathBuf) -> Res<()> {
    let id = start(&db_path, "maintenance", "Check and optimize database", "Checking database integrity")?;
    std::thread::spawn(move || {
        let result = (|| -> Res<String> {
            let db = lib::open(&db_path)?;
            let check: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
            if check != "ok" { return Err(format!("Database integrity check: {check}").into()) }
            if cancelled(&db_path, id) { return Err("Cancelled by administrator".into()) }
            db.execute_batch("PRAGMA optimize; PRAGMA wal_checkpoint(PASSIVE);")?;
            Ok("Database integrity is OK; optimization completed".to_string())
        })();
        let cancelled = result.as_ref().is_err_and(|e| e.to_string() == "Cancelled by administrator");
        let message = result.as_ref().map(|message| message.clone()).unwrap_or_else(|e| e.to_string());
        finish(&db_path, id, if cancelled { "cancelled" } else if result.is_ok() { "completed" } else { "failed" }, &message);
    });
    Ok(())
}

pub fn start_backup(db_path: PathBuf, keep: usize) -> Res<()> {
    if BACKUP_RUNNING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Err("A database backup is already running".into());
    }
    let id = match start_with(&db_path, "backup", "Create database backup", "Creating a private backup", &json!({"keep":keep})) {
        Ok(id) => id,
        Err(e) => { BACKUP_RUNNING.store(false, Ordering::Release); return Err(e) }
    };
    std::thread::spawn(move || {
        let _running = BackupRun;
        let result = if cancelled(&db_path, id) { Err("Cancelled by administrator".into()) }
            else { crate::backup::scheduled(&db_path, keep) };
        let cancelled = result.as_ref().is_err_and(|e| e.to_string() == "Cancelled by administrator");
        let message = result.as_ref().map(|path| format!("Backup saved to {path}"))
            .unwrap_or_else(|e| e.to_string());
        finish(&db_path, id, if cancelled { "cancelled" } else if result.is_ok() { "completed" } else { "failed" }, &message);
    });
    Ok(())
}

pub fn history(db: &Connection) -> Res<Value> {
    let rows = lib::rows(db, "SELECT id,task,label,status,message,started,finished,args,cancel_requested FROM task_runs ORDER BY id DESC LIMIT 100")?;
    Ok(json!({ "tasks": rows }))
}

pub fn recover(db: &Connection) -> Res<()> {
    db.execute("UPDATE task_runs SET status='interrupted',message='Server restarted before this task completed',finished=? WHERE status='running'",
        [now()?])?;
    CANCELLED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_history_persists_status_and_recovers_interrupted_runs() {
        let path = std::env::temp_dir().join(format!("crate-tasks-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let id = start(&path, "scan", "Scan music", "Starting").unwrap();
        update(&path, id, "Reading files");
        {
            let db = lib::open(&path).unwrap();
            let listed = history(&db).unwrap();
            assert_eq!(listed["tasks"][0]["message"], "Reading files");
            cancel(&db, id).unwrap();
            assert!(cancelled(&path, id));
            recover(&db).unwrap();
        }
        {
            let db = lib::open(&path).unwrap();
            let listed = history(&db).unwrap();
            assert_eq!(listed["tasks"][0]["status"], "interrupted");
            assert_eq!(retry(&db, id).unwrap()["task"], "scan");
        }
        let completed = start_with(&path, "archive_import", "Import archive", "Starting", &json!({"kind":"videos"})).unwrap();
        finish(&path, completed, "completed", "Complete");
        let db = lib::open(&path).unwrap();
        let listed = history(&db).unwrap();
        assert_eq!(listed["tasks"][0]["status"], "completed");
        assert_eq!(retry(&db, completed).unwrap()["args"]["kind"], "videos");
        clear_finished(&db).unwrap();
        assert_eq!(history(&db).unwrap()["tasks"].as_array().unwrap().len(), 0);
        drop(db);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("db-wal"));
        let _ = std::fs::remove_file(path.with_extension("db-shm"));
    }
}
