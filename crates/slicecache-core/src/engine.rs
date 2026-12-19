use crate::commit::GroupCommit;
use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::{StreamExt, stream};
use slicecache_api::{
    ActionCache, BlobReader, BodyStream, Cache, ChunkStore, Chunker, Clock, Entry, EntryKey, Error,
    Hit, Namespace, Result,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// A put hands its bytes to the store each time it holds this many.
const PIECE: usize = 256 * 1024;

/// A get holds at most this many bytes of the entry at a time.
const WINDOW: usize = 1024 * 1024;

/// The chunker of each namespace.
pub struct Chunkers {
    pub default: Arc<dyn Chunker>,
    pub by_namespace: HashMap<String, Arc<dyn Chunker>>,
}

impl Chunkers {
    fn for_namespace(&self, ns: &Namespace) -> Arc<dyn Chunker> {
        let chunker = self.by_namespace.get(ns.as_str()).unwrap_or(&self.default);
        Arc::clone(chunker)
    }
}

/// The parts that the composition root injects.
pub struct Parts {
    pub store: Arc<dyn ChunkStore>,
    pub index: Arc<dyn ActionCache>,
    pub chunkers: Chunkers,
    pub clock: Arc<dyn Clock>,
}

pub struct Limits {
    /// A put with more bytes is refused.
    pub max_entry_bytes: u64,
    /// How long a put waits for other puts that can share its sync.
    pub commit_wait: Duration,
}

/// The cache over the injected parts.
pub struct Engine {
    parts: Parts,
    limits: Limits,
    commit: GroupCommit,
}

impl Engine {
    /// Call it inside a tokio runtime.
    pub fn start(parts: Parts, limits: Limits) -> Arc<Engine> {
        let commit = GroupCommit::start(
            parts.store.clone(),
            parts.index.clone(),
            parts.clock.clone(),
            limits.commit_wait,
        );
        Arc::new(Engine {
            parts,
            limits,
            commit,
        })
    }

    /// Wait until the queued puts are answered. Each later put is an error.
    pub async fn stop(&self) {
        self.commit.stop().await;
    }

    /// `Ok(None)` when the index does not have the key.
    async fn find(&self, key: &EntryKey) -> Result<Option<Hit>> {
        let (store, index) = (self.parts.store.clone(), self.parts.index.clone());
        let key = key.clone();
        let found = blocking(move || {
            let Some(entry) = index.get(&key)? else {
                return Ok(None);
            };
            let checked = open_checked(&*store, &entry);
            if let Err(Error::Missing | Error::Damaged(_)) = checked {
                // Only this entry: a put may have stored a new one meanwhile.
                index.remove_if(&key, &entry)?;
            }
            checked.map(Some)
        });
        let Some((reader, first)) = found.await? else {
            return Ok(None);
        };
        Ok(Some(Hit {
            len: reader.len(),
            body: body(reader, first),
        }))
    }
}

#[async_trait]
impl Cache for Engine {
    async fn get(&self, key: &EntryKey) -> Option<Hit> {
        self.find(key).await.unwrap_or(None)
    }

    async fn put(&self, key: &EntryKey, mut body: BodyStream) -> Result<()> {
        let store = self.parts.store.clone();
        let chunker = self.parts.chunkers.for_namespace(key.namespace());
        let mut writer = blocking(move || store.begin(chunker)).await?;

        let limit = self.limits.max_entry_bytes;
        let mut len = 0;
        let mut held = BytesMut::new();
        while let Some(piece) = body.next().await {
            let piece = piece.map_err(|e| Error::Incomplete(e.to_string()))?;
            len += piece.len() as u64;
            if len > limit {
                return Err(Error::TooLarge { limit });
            }
            held.extend_from_slice(&piece);
            if held.len() >= PIECE {
                (writer, held) = blocking(move || {
                    writer.write(&held)?;
                    held.clear();
                    Ok((writer, held))
                })
                .await?;
            }
        }

        let blob = blocking(move || {
            writer.write(&held)?;
            writer.finish()
        });
        self.commit.submit(key.clone(), blob.await?).await
    }
}

/// Open the blob of `entry` and read all of it one time, because a fault must be a miss and
/// an answer that has started cannot become a miss. This returns the first window.
fn open_checked(store: &dyn ChunkStore, entry: &Entry) -> Result<(Box<dyn BlobReader>, Bytes)> {
    let mut reader = store.open(&entry.root)?;
    if reader.len() != entry.len {
        return Err(Error::Damaged("the entry has another length".into()));
    }
    let first = read_window(&mut *reader, 0)?;
    let mut checked = first.len() as u64;
    while checked < entry.len {
        checked += read_window(&mut *reader, checked)?.len() as u64;
    }
    Ok((reader, first))
}

/// The first window, then the rest of the blob, one window at a time when it is asked for.
fn body(reader: Box<dyn BlobReader>, first: Bytes) -> BodyStream {
    let start = first.len() as u64;
    let rest = stream::try_unfold((reader, start), |(mut reader, offset)| async move {
        if offset == reader.len() {
            return Ok(None);
        }
        let read = blocking(move || {
            let window = read_window(&mut *reader, offset)?;
            Ok((reader, window))
        });
        let (reader, window) = read.await.map_err(std::io::Error::other)?;
        let next = offset + window.len() as u64;
        Ok(Some((window, (reader, next))))
    });
    stream::iter([Ok(first)]).chain(rest).boxed()
}

/// The window at `offset`. It is never shorter than the trait says, so a body cannot end
/// early or go on without an end.
fn read_window(reader: &mut dyn BlobReader, offset: u64) -> Result<Bytes> {
    let window = reader.read_at(offset, WINDOW)?;
    if window.len() as u64 != (reader.len() - offset).min(WINDOW as u64) {
        return Err(Error::Damaged(format!("a short read at byte {offset}")));
    }
    Ok(window)
}

/// Run a call of the store or the index off the async threads. A panic in it is an error.
pub(crate) async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(call)
        .await
        .unwrap_or_else(|e| Err(Error::Unavailable(format!("a storage call failed: {e}"))))
}
