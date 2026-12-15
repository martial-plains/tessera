use crate::library::Res;
use base64::{Engine, engine::general_purpose::STANDARD};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, aead::Aead};
use rusqlite::Connection;
use std::{io::Write, path::Path, sync::OnceLock};

static KEY: OnceLock<[u8; 32]> = OnceLock::new();
const MARK: &str = "enc1:";

pub fn init(db: &Connection, db_path: &Path) -> Res<()> {
    let mut file = db_path.as_os_str().to_os_string();
    file.push(".key");
    let key: [u8; 32] = match std::fs::read(&file) {
        Ok(bytes) => bytes.try_into().map_err(|_| "The key file beside the database is damaged")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut key = [0u8; 32];
            getrandom::getrandom(&mut key).map_err(|e| e.to_string())?;
            let mut how = std::fs::OpenOptions::new();
            how.write(true).create_new(true);
            #[cfg(unix)]
            { use std::os::unix::fs::OpenOptionsExt; how.mode(0o600); }
            how.open(&file)?.write_all(&key)?;
            key
        }
        Err(e) => return Err(e.into()),
    };
    let _ = KEY.set(key);
    lock_saved(db)
}

pub fn lock_saved(db: &Connection) -> Res<()> {
    for (table, column) in [("remotes", "secret"), ("providers", "config")] {
        let clear: Vec<(i64, String)> = db
            .prepare(&format!("SELECT rowid,{column} FROM {table} WHERE IFNULL({column},'')<>'' AND {column} NOT LIKE '{MARK}%'"))?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        for (id, value) in clear {
            db.execute(&format!("UPDATE {table} SET {column}=? WHERE rowid=?"), rusqlite::params![seal(&value)?, id])?;
        }
    }
    Ok(())
}

pub fn seal(plain: &str) -> Res<String> {
    if plain.is_empty() { return Ok(String::new()) }
    let cipher = ChaCha20Poly1305::new(KEY.get().ok_or("No key loaded")?.into());
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut nonce).map_err(|e| e.to_string())?;
    let mut out = nonce.to_vec();
    out.extend(cipher.encrypt(&nonce.into(), plain.as_bytes()).map_err(|_| "Could not protect that")?);
    Ok(format!("{MARK}{}", STANDARD.encode(out)))
}

pub fn reveal(stored: &str) -> String {
    let Some(data) = stored.strip_prefix(MARK) else { return stored.to_string() };
    let open = || -> Option<String> {
        let bytes = STANDARD.decode(data).ok()?;
        let (nonce, locked) = bytes.split_at_checked(12)?;
        let cipher = ChaCha20Poly1305::new(KEY.get()?.into());
        let nonce: [u8; 12] = nonce.try_into().ok()?;
        String::from_utf8(cipher.decrypt(&nonce.into(), locked).ok()?).ok()
    };
    open().unwrap_or_default()
}
