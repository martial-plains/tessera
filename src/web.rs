use std::convert::Infallible;
use std::fs::File;
use std::io::{self, Read, SeekFrom};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt, Full, StreamBody, combinators::BoxBody};
use hyper::body::{Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio_stream::wrappers::ReceiverStream;

const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method { Get, Post, Head, Put, Delete, Options, Other }

pub struct Header { pub name: String, pub value: String }
impl Header {
    pub fn new(name: &str, value: &str) -> Header { Header { name: name.into(), value: value.into() } }
    pub fn is(&self, name: &str) -> bool { self.name.eq_ignore_ascii_case(name) }
}

type Reader = Box<dyn Read + Send>;
type Done = Box<dyn FnOnce() + Send>;

enum Body {
    Bytes(Vec<u8>),
    File { file: File, start: u64, len: u64 },
    Reader(Reader),
}

pub struct Response { status: u16, headers: Vec<Header>, body: Body, done: Option<Done> }

impl Response {
    pub fn from_string(s: impl Into<String>) -> Response { Response::from_data(s.into().into_bytes()) }
    pub fn from_data(b: Vec<u8>) -> Response { Response { status: 200, headers: vec![], body: Body::Bytes(b), done: None } }
    pub fn empty(status: u16) -> Response { Response { status, headers: vec![], body: Body::Bytes(vec![]), done: None } }
    pub fn stream(status: u16, headers: Vec<Header>, reader: impl Read + Send + 'static) -> Response {
        Response { status, headers, body: Body::Reader(Box::new(reader)), done: None }
    }
    pub fn file(status: u16, headers: Vec<Header>, file: File, start: u64, len: u64) -> Response {
        Response { status, headers, body: Body::File { file, start, len }, done: None }
    }
    pub fn with_status_code(mut self, s: u16) -> Response { self.status = s; self }
    pub fn with_header(mut self, h: Header) -> Response { self.headers.push(h); self }
    pub fn on_done(mut self, f: impl FnOnce() + Send + 'static) -> Response { self.done = Some(Box::new(f)); self }
}

pub struct Request {
    method: Method, url: String, headers: Vec<Header>, peer: Option<SocketAddr>,
    body: Reader, reply: oneshot::Sender<Response>, extra: Vec<Header>,
}

impl Request {
    pub fn method(&self) -> &Method { &self.method }
    pub fn url(&self) -> &str { &self.url }
    pub fn headers(&self) -> &[Header] { &self.headers }
    pub fn remote_addr(&self) -> Option<&SocketAddr> { self.peer.as_ref() }
    pub fn as_reader(&mut self) -> &mut dyn Read { &mut *self.body }
    pub fn add_header(&mut self, h: Header) { self.extra.push(h) }
    pub fn respond(self, mut r: Response) -> io::Result<()> {
        r.headers.extend(self.extra);
        self.reply.send(r).map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the client went away"))
    }
}

struct BodyReader { rx: mpsc::Receiver<io::Result<Bytes>>, cur: Bytes }
impl Read for BodyReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.cur.is_empty() {
            match self.rx.blocking_recv() {
                Some(Ok(b)) => self.cur = b,
                Some(Err(e)) => return Err(e),
                None => return Ok(0),
            }
        }
        let n = out.len().min(self.cur.len());
        out[..n].copy_from_slice(&self.cur[..n]);
        self.cur = self.cur.slice(n..);
        Ok(n)
    }
}

fn method_of(m: &hyper::Method) -> Method {
    match *m {
        hyper::Method::GET => Method::Get, hyper::Method::POST => Method::Post, hyper::Method::HEAD => Method::Head,
        hyper::Method::PUT => Method::Put, hyper::Method::DELETE => Method::Delete, hyper::Method::OPTIONS => Method::Options,
        _ => Method::Other,
    }
}

type Out = BoxBody<Bytes, io::Error>;

fn plain(status: u16) -> hyper::Response<Out> {
    hyper::Response::builder().status(status).body(Full::new(Bytes::new()).map_err(|e| match e {}).boxed()).unwrap()
}

fn channel_body(rx: mpsc::Receiver<io::Result<Bytes>>) -> Out {
    StreamBody::new(tokio_stream::StreamExt::map(ReceiverStream::new(rx), |r| r.map(Frame::data))).boxed()
}

async fn serve_one(req: hyper::Request<Incoming>, peer: Option<SocketAddr>,
                   handler: Arc<dyn Fn(Request) + Send + Sync>) -> Result<hyper::Response<Out>, Infallible> {
    let (parts, mut incoming) = req.into_parts();
    let url = parts.uri.path_and_query().map(|p| p.as_str().to_string()).unwrap_or_else(|| "/".into());
    let mut headers: Vec<Header> = parts.headers.iter()
        .filter_map(|(k, v)| v.to_str().ok().map(|v| Header::new(k.as_str(), v))).collect();
    if !headers.iter().any(|h| h.is("host")) {
        if let Some(a) = parts.uri.authority() { headers.push(Header::new("host", a.as_str())) }
    }
    let (body_tx, body_rx) = mpsc::channel::<io::Result<Bytes>>(8);
    tokio::spawn(async move {
        while let Some(frame) = incoming.frame().await {
            let msg = match frame {
                Ok(f) => match f.into_data() { Ok(d) => Ok(d), Err(_) => continue },
                Err(e) => Err(io::Error::other(e.to_string())),
            };
            if body_tx.send(msg).await.is_err() { break }
        }
    });
    let (reply, answer) = oneshot::channel();
    handler(Request { method: method_of(&parts.method), url, headers, peer,
        body: Box::new(BodyReader { rx: body_rx, cur: Bytes::new() }), reply, extra: vec![] });
    let Ok(r) = answer.await else { return Ok(plain(500)) };
    let mut out = hyper::Response::builder().status(r.status);
    for h in &r.headers { out = out.header(h.name.as_str(), h.value.as_str()) }
    let done = r.done;
    let finish = move || if let Some(d) = done { tokio::task::spawn_blocking(d); };
    let body: Out = match r.body {
        Body::Bytes(b) => { finish(); Full::new(Bytes::from(b)).map_err(|e| match e {}).boxed() }
        Body::File { file, start, len } => {
            let (tx, rx) = mpsc::channel(4);
            tokio::spawn(async move {
                let mut f = tokio::fs::File::from_std(file);
                if start > 0 && f.seek(SeekFrom::Start(start)).await.is_err() { finish(); return }
                let mut left = len;
                let mut buf = vec![0u8; CHUNK];
                while left > 0 {
                    let want = (left as usize).min(CHUNK);
                    match f.read(&mut buf[..want]).await {
                        Ok(0) => break,
                        Ok(n) => { left -= n as u64; if tx.send(Ok(Bytes::copy_from_slice(&buf[..n]))).await.is_err() { break } }
                        Err(e) => { let _ = tx.send(Err(e)).await; break }
                    }
                }
                finish();
            });
            channel_body(rx)
        }
        Body::Reader(mut reader) => {
            let (tx, rx) = mpsc::channel(4);
            tokio::task::spawn_blocking(move || {
                let mut buf = vec![0u8; CHUNK];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => if tx.blocking_send(Ok(Bytes::copy_from_slice(&buf[..n]))).is_err() { break },
                        Err(e) => { let _ = tx.blocking_send(Err(e)); break }
                    }
                }
                drop(reader);
                finish();
            });
            channel_body(rx)
        }
    };
    Ok(out.body(body).unwrap_or_else(|_| plain(500)))
}

pub fn run(addr: (&str, u16), handler: impl Fn(Request) + Send + Sync + 'static) -> Result<(), Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().thread_name("tessera-io")
        .max_blocking_threads(256).build()?;
    let handler: Arc<dyn Fn(Request) + Send + Sync> = Arc::new(handler);
    let addr = (addr.0.to_string(), addr.1);
    let listener = rt.block_on(TcpListener::bind(addr))?;
    rt.block_on(async move {
        let stop = tokio::signal::ctrl_c();
        tokio::pin!(stop);
        loop {
            tokio::select! {
                _ = &mut stop => break,
                accepted = listener.accept() => {
                    let Ok((stream, peer)) = accepted else { continue };
                    let _ = stream.set_nodelay(true);
                    let handler = handler.clone();
                    tokio::spawn(async move {
                        let service = service_fn(move |req| {
                            let h = handler.clone();
                            let call: Arc<dyn Fn(Request) + Send + Sync> = Arc::new(move |r| {
                                let h = h.clone();
                                tokio::task::spawn_blocking(move || h(r));
                            });
                            serve_one(req, Some(peer), call)
                        });
                        let mut conn = http1::Builder::new();
                        conn.timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(30)).keep_alive(true);
                        let _ = conn.serve_connection(TokioIo::new(stream), service).await;
                    });
                }
            }
        }
    });
    Ok(())
}
