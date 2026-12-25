//! The client side of `slicecache put`, `get` and `stats`.
//!
//! One command is one request, so plain blocking file calls are enough here.

use anyhow::{Context, Result, anyhow};
use futures_util::stream;
use http_body_util::{BodyExt, Empty, StreamBody};
use hyper::body::{Body, Bytes, Frame, Incoming};
use hyper::header::{CONTENT_LENGTH, HOST};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use slicecache_api::{EntryKey, Stats};
use slicecache_store_slicefs::check_private;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tokio::net::UnixStream;

/// Store the content of `file`. `Ok` means that the daemon has it on disk.
pub fn put(socket: &Path, key: &EntryKey, file: &Path) -> Result<()> {
    let name = || file.display().to_string();
    let mut source = File::open(file).with_context(name)?;
    let meta = source.metadata().with_context(name)?;
    let mut request = request(Method::PUT, &entry_uri(key));
    if meta.is_file() {
        // The daemon then refuses a file that becomes shorter while it is read.
        request = request.header(CONTENT_LENGTH, meta.len());
    }
    let pieces = std::iter::from_fn(move || {
        let mut piece = vec![0; 64 * 1024];
        match source.read(&mut piece) {
            Ok(0) => None,
            Ok(n) => {
                piece.truncate(n);
                Some(Ok(Frame::data(Bytes::from(piece))))
            }
            Err(e) => Some(Err(e)),
        }
    });
    let request = request.body(StreamBody::new(stream::iter(pieces)))?;
    run(async {
        let response = send(socket, request).await?;
        match response.status() {
            StatusCode::CREATED => Ok(()),
            _ => Err(refused(response).await),
        }
    })
}

/// Write the entry to `output` or to stdout. `Ok(false)` is a miss.
pub fn get(socket: &Path, key: &EntryKey, output: Option<&Path>) -> Result<bool> {
    let request = request(Method::GET, &entry_uri(key)).body(Empty::<Bytes>::new())?;
    run(async {
        let response = send(socket, request).await?;
        match response.status() {
            StatusCode::OK => (),
            StatusCode::NOT_FOUND => return Ok(false),
            _ => return Err(refused(response).await),
        }
        let body = response.into_body();
        match output {
            None => copy(body, &mut std::io::stdout()).await?,
            Some(path) => {
                let partial = partial_path(path);
                let written = write_file(body, &partial, path).await;
                if written.is_err() {
                    let _ = std::fs::remove_file(&partial); // it may not exist
                }
                written.with_context(|| format!("write {}", path.display()))?;
            }
        }
        Ok(true)
    })
}

pub fn stats(socket: &Path) -> Result<Stats> {
    let request = request(Method::GET, "/stats").body(Empty::<Bytes>::new())?;
    run(async {
        let response = send(socket, request).await?;
        match response.status() {
            StatusCode::OK => (),
            _ => return Err(refused(response).await),
        }
        let body = response.into_body().collect().await?.to_bytes();
        serde_json::from_slice(&body).context("read the stats")
    })
}

fn partial_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".partial-{}", std::process::id()));
    name.into()
}

/// Write to `partial` and rename it, so that `path` never has half of an entry.
async fn write_file(body: Incoming, partial: &Path, path: &Path) -> Result<()> {
    copy(body, &mut File::create(partial)?).await?;
    Ok(std::fs::rename(partial, path)?)
}

async fn copy(mut body: Incoming, to: &mut impl Write) -> Result<()> {
    while let Some(frame) = body.frame().await {
        if let Ok(data) = frame.context("read the entry")?.into_data() {
            to.write_all(&data)?;
        }
    }
    Ok(to.flush()?)
}

fn entry_uri(key: &EntryKey) -> String {
    let (ns, key) = (key.namespace().as_str(), hex::encode(key.key()));
    format!("/entry/{ns}/{key}")
}

fn request(method: Method, uri: &str) -> hyper::http::request::Builder {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(HOST, "localhost")
}

async fn send<B>(socket: &Path, request: Request<B>) -> Result<Response<Incoming>>
where
    B: Body<Data = Bytes> + Send + 'static,
    B::Error: std::error::Error + Send + Sync,
{
    let name = socket.display();
    let stream = UnixStream::connect(socket).await.map_err(|e| {
        use std::io::ErrorKind::{ConnectionRefused, NotFound};
        match e.kind() {
            // A daemon refuses to listen in such a folder, so that is the cause to report.
            NotFound | ConnectionRefused => match open_folder(socket) {
                Some(why) => anyhow!("no slicecache daemon can listen on {name}: {why}"),
                None => anyhow!(
                    "no slicecache daemon listens on {name}; start one with: slicecache daemon"
                ),
            },
            _ => anyhow!("connect to the daemon at {name}: {e}"),
        }
    })?;
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
    // An error of the connection also ends the request below, so it is not lost.
    tokio::spawn(connection);
    sender
        .send_request(request)
        .await
        .context("talk to the daemon")
}

/// Why the folder of `socket` is not private, if it exists and other users can open it.
fn open_folder(socket: &Path) -> Option<String> {
    let folder = socket.parent().filter(|f| f.is_dir())?;
    check_private(folder).err().map(|e| e.to_string())
}

/// The text of a refusal as an error.
async fn refused(response: Response<Incoming>) -> anyhow::Error {
    let status = response.status();
    match response.into_body().collect().await {
        Ok(text) => anyhow!("{} ({status})", String::from_utf8_lossy(&text.to_bytes())),
        Err(e) => anyhow!("{status}: {e}"),
    }
}

fn run<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(work)
}
