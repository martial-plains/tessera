use crate::library::Res;
use smb::{Client, ClientConfig, ConnectionConfig, Directory, FileAccessMask, FileCreateArgs, FileFullDirectoryInformation, GetLen, ReadAt, UncPath};
use std::{io::Read, sync::{Arc, LazyLock}, time::Duration};
use tokio::runtime::Runtime;
use tokio_stream::StreamExt;

pub const KIND: &str = "SMB share";

static RT: LazyLock<Runtime> = LazyLock::new(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("runtime"));

pub struct Addr { pub host: String, pub port: Option<u16>, pub share: String, pub path: String }

pub fn parse(url: &str) -> Res<Addr> {
    let rest = url.strip_prefix("smb://").ok_or("That is not a network share address")?;
    let (hostport, tail) = rest.split_once('/').ok_or("Enter the share name, such as Music")?;
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => (h, Some(p.parse::<u16>().map_err(|_| "The port must be a number, such as 445")?)),
        _ => (hostport, None),
    };
    let (share, path) = tail.split_once('/').unwrap_or((tail, ""));
    if host.is_empty() { return Err("Enter the server's name or address".into()) }
    if share.is_empty() { return Err("Enter the share name, such as Music".into()) }
    Ok(Addr { host: host.into(), port, share: share.into(), path: path.trim_matches('/').into() })
}

pub fn build(host: &str, port: &str, share: &str, folder: &str) -> Res<String> {
    let clean = |s: &str| s.trim().trim_matches(|c| c == '/' || c == '\\').replace('\\', "/");
    let host = host.trim().trim_start_matches("smb://").trim_start_matches(['\\', '/']).trim_end_matches(['\\', '/']);
    let (host, share, folder) = if host.contains(['/', '\\']) && share.trim().is_empty() {
        let whole = host.replace('\\', "/");
        let mut p = whole.splitn(3, '/');
        (p.next().unwrap_or("").to_string(), p.next().unwrap_or("").to_string(), p.next().unwrap_or("").to_string())
    } else { (host.to_string(), clean(share), clean(folder)) };
    let port = port.trim();
    if host.is_empty() { return Err("Enter the server's name or address".into()) }
    if share.is_empty() { return Err("Enter the share name, such as Music".into()) }
    let mut url = format!("smb://{host}");
    if !port.is_empty() { port.parse::<u16>().map_err(|_| "The port must be a number, such as 445")?; url.push_str(&format!(":{port}")) }
    url.push_str(&format!("/{share}"));
    if !folder.is_empty() { url.push_str(&format!("/{folder}")) }
    Ok(url)
}

fn explain(e: smb::Error) -> String {
    let text = e.to_string();
    let low = text.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| low.contains(w));
    if any(&["logon", "access_denied", "access denied", "wrong_password", "signing is required", "signverify", "sspi", "authenticat", "account"]) {
        "The server refused that user name or password".into()
    } else if any(&["bad network name", "bad_network_name", "badnetworkname"]) {
        "That share name was not found on the server. Check the spelling, including capital letters".into()
    } else if any(&["object name not found", "object path not found", "object_name_not_found", "object_path_not_found", "no_such_file"]) {
        "That folder was not found inside the share".into()
    } else if any(&["refused", "timed out", "timeout", "unreachable", "connect", "dns", "resolve", "lookup"]) {
        "Could not reach the server. Check the name or address, and that file sharing is on".into()
    } else { format!("The share answered with an error: {text}") }
}

struct Session { client: Client, unc: UncPath }

async fn open(host: &str, port: Option<u16>, share: &str, user: &str, secret: &str) -> Res<Session> {
    let cfg = ClientConfig { connection: ConnectionConfig { port, timeout: Some(Duration::from_secs(15)), smb2_only_negotiate: true, ..Default::default() }, ..Default::default() };
    let client = Client::new(cfg);
    let unc = UncPath::new(host).map_err(explain)?.with_share(share).map_err(explain)?;
    let (user, secret) = if user.is_empty() { ("Guest", String::new()) } else { (user, secret.to_string()) };
    client.share_connect(&unc, user, secret).await.map_err(explain)?;
    Ok(Session { client, unc })
}

async fn folder(s: &Session, path: &str) -> Res<Directory> {
    let at = s.unc.clone().with_path(&path.replace('/', "\\"));
    Ok(s.client.create_file(&at, &FileCreateArgs::make_list_dir()).await.map_err(explain)?.unwrap_dir())
}

const AUDIO: &[&str] = &["mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "aif", "aiff", "wma"];

fn session_for(r: &crate::providers::Remote) -> Res<(Addr, String, String)> { Ok((parse(&r.url)?, r.user.clone(), r.secret.clone())) }

pub fn test(r: &crate::providers::Remote) -> Res<usize> {
    let _inside = RT.enter();
    let (a, user, secret) = session_for(r)?;
    RT.block_on(async {
        let s = open(&a.host, a.port, &a.share, &user, &secret).await?;
        let d = Arc::new(folder(&s, &a.path).await?);
        let mut n = 0;
        let mut stream = Directory::query::<FileFullDirectoryInformation>(&d, "*").await.map_err(explain)?;
        while let Some(e) = stream.next().await { if e.is_ok() { n += 1 } }
        Ok(n)
    })
}

pub fn list(r: &crate::providers::Remote) -> Res<Vec<(String, u64)>> {
    let _inside = RT.enter();
    let (a, user, secret) = session_for(r)?;
    RT.block_on(async {
        let s = open(&a.host, a.port, &a.share, &user, &secret).await?;
        let base = r.url.trim_end_matches('/').to_string();
        let (mut todo, mut out) = (vec![a.path.clone()], Vec::new());
        let mut seen = 0;
        while let Some(dir) = todo.pop() {
            seen += 1;
            if seen > 5000 { break }
            let Ok(d) = folder(&s, &dir).await else { continue };
            let d = Arc::new(d);
            let mut stream = Directory::query::<FileFullDirectoryInformation>(&d, "*").await.map_err(explain)?;
            while let Some(entry) = stream.next().await {
                let Ok(e) = entry else { continue };
                let name = e.file_name.to_string();
                if name == "." || name == ".." { continue }
                let rel = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
                if e.file_attributes.directory() { todo.push(rel); continue }
                let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
                if AUDIO.contains(&ext.as_str()) {
                    let inside = rel.strip_prefix(a.path.as_str()).unwrap_or(&rel).trim_start_matches('/');
                    out.push((format!("{base}/{inside}"), e.end_of_file));
                }
            }
        }
        Ok(out)
    })
}

pub struct Reader { s: Option<Session>, file: Option<smb::File>, at: u64, end: u64 }

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.at >= self.end || buf.is_empty() { return Ok(0) }
        let want = buf.len().min(256 * 1024).min((self.end - self.at) as usize);
        let Some(file) = self.file.as_ref() else { return Ok(0) };
        let n = RT.block_on(file.read_at(&mut buf[..want], self.at)).map_err(|e| std::io::Error::other(e.to_string()))?;
        self.at += n as u64;
        Ok(n)
    }
}

impl Reader {
    pub fn seek_to(&mut self, start: u64, end: u64) { self.at = start; self.end = end }
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _inside = RT.enter();
        if let Some(f) = self.file.take() { let _ = RT.block_on(f.close()); }
        drop(self.s.take());
    }
}

pub fn open_file(r: &crate::providers::Remote, url: &str, range: Option<(u64, Option<u64>, bool)>) -> Res<(Reader, u64, u64, u64)> {
    let _inside = RT.enter();
    let (a, user, secret) = session_for(r)?;
    let file_addr = parse(url)?;
    if (&file_addr.host, file_addr.port, &file_addr.share) != (&a.host, a.port, &a.share) { return Err("That file is not on this share".into()) }
    if file_addr.path.split('/').any(|p| p == "..") { return Err("That file is not on this share".into()) }
    RT.block_on(async {
        let s = open(&a.host, a.port, &a.share, &user, &secret).await?;
        let at = s.unc.clone().with_path(&file_addr.path.replace('/', "\\"));
        let file = s.client.create_file(&at, &FileCreateArgs::make_open_existing(FileAccessMask::new().with_generic_read(true))).await.map_err(explain)?.unwrap_file();
        let size = file.get_len().await.map_err(explain)?;
        let (start, end) = match range { Some((s0, e, _)) => (s0.min(size), e.map_or(size.saturating_sub(1), |e| e.min(size.saturating_sub(1))) + 1), None => (0, size) };
        Ok((Reader { s: Some(s), file: Some(file), at: start, end }, start, end, size))
    })
}

pub fn head(r: &crate::providers::Remote, url: &str, n: u64) -> Option<Vec<u8>> {
    let _inside = RT.enter();
    let (mut reader, ..) = open_file(r, url, Some((0, Some(n.saturating_sub(1)), true))).ok()?;
    let mut out = Vec::new();
    reader.by_ref().take(n).read_to_end(&mut out).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_round_trip() {
        assert_eq!(build("nas", "", "Music", "").unwrap(), "smb://nas/Music");
        assert_eq!(build("192.168.1.20", "4450", "Music", "/Albums/Lossless/").unwrap(), "smb://192.168.1.20:4450/Music/Albums/Lossless");
        assert_eq!(build("\\\\nas\\Music\\Rock", "", "", "").unwrap(), "smb://nas/Music/Rock");
        assert_eq!(build("smb://nas/Music", "", "", "").unwrap(), "smb://nas/Music");
        assert!(build("", "", "Music", "").is_err());
        assert!(build("nas", "abc", "Music", "").is_err());
        let a = parse("smb://nas:4450/Music/a/b").unwrap();
        assert_eq!((a.host.as_str(), a.port, a.share.as_str(), a.path.as_str()), ("nas", Some(4450), "Music", "a/b"));
    }
}
