//! HTTP over a Unix socket: `PUT` and `GET /entry/{ns}/{key}`, where `{key}` is the key in
//! lowercase hex.

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_LENGTH;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::TryStreamExt;
use futures_util::future::BoxFuture;
use slicecache_api::{Cache, EntryKey, Error, Frontend, Namespace, Result};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::Arc;

pub struct HttpFrontend {
    listener: UnixListener,
}

impl HttpFrontend {
    pub fn bind(path: &Path) -> Result<HttpFrontend> {
        let listen = || {
            let listener = UnixListener::bind(path)?;
            listener.set_nonblocking(true)?; // tokio needs it
            Ok(listener)
        };
        let listener = listen().map_err(|e| io_error(path, e))?;
        Ok(HttpFrontend { listener })
    }
}

#[async_trait]
impl Frontend for HttpFrontend {
    async fn serve(&self, cache: Arc<dyn Cache>, shutdown: BoxFuture<'static, ()>) -> Result<()> {
        let app = Router::new()
            .route("/entry/{ns}/{key}", get(get_entry).put(put_entry))
            .with_state(cache);
        let run = async {
            let listener = tokio::net::UnixListener::from_std(self.listener.try_clone()?)?;
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown)
                .await
        };
        run.await
            .map_err(|e| Error::Unavailable(format!("the HTTP front end: {e}")))
    }
}

async fn get_entry(
    State(cache): State<Arc<dyn Cache>>,
    UrlPath((ns, key)): UrlPath<(String, String)>,
) -> Response {
    let key = match entry_key(&ns, &key) {
        Ok(key) => key,
        Err(e) => return error_response(e),
    };
    match cache.get(&key).await {
        Some(hit) => ([(CONTENT_LENGTH, hit.len)], Body::from_stream(hit.body)).into_response(),
        None => (StatusCode::NOT_FOUND, "miss").into_response(),
    }
}

async fn put_entry(
    State(cache): State<Arc<dyn Cache>>,
    UrlPath((ns, key)): UrlPath<(String, String)>,
    body: Body,
) -> Response {
    let body = body.into_data_stream().map_err(std::io::Error::other);
    let put = async { cache.put(&entry_key(&ns, &key)?, Box::pin(body)).await };
    match put.await {
        Ok(()) => StatusCode::CREATED.into_response(),
        Err(e) => error_response(e),
    }
}

fn entry_key(ns: &str, hex_key: &str) -> Result<EntryKey> {
    let key = hex::decode(hex_key).map_err(|e| Error::BadInput(format!("the key: {e}")))?;
    EntryKey::new(Namespace::parse(ns)?, key)
}

fn error_response(e: Error) -> Response {
    let status = match e {
        Error::BadInput(_) | Error::Incomplete(_) => StatusCode::BAD_REQUEST,
        Error::TooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
        Error::Missing | Error::Damaged(_) | Error::Unavailable(_) => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (status, e.to_string()).into_response()
}

fn io_error(path: &Path, e: std::io::Error) -> Error {
    Error::Unavailable(format!("the socket {}: {e}", path.display()))
}
