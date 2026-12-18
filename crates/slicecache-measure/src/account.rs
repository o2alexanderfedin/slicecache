//! The accounting chain: ingest a cache into a new store and total every byte.
//!
//! Letters in the field docs are the chain terms of the phase research (F7).

use crate::cache::{self, CacheFile};
use crate::entry::{self, Limits};
use crate::packs;
use crate::store::{self, Profile};
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What bytes go into the store for each cache entry.
#[derive(clap::ValueEnum, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The entry file as sccache wrote it.
    #[default]
    Raw,
    /// Each sccache zip entry with its zstd members decoded and re-packed as Stored members.
    Decoded,
}

/// Inputs of one measurement run.
#[derive(Debug, Clone)]
pub struct MeasureConfig {
    pub cache: PathBuf,
    pub store: PathBuf,
    pub mode: Mode,
    pub profile: Profile,
    pub zstd_level: i32,
    /// In decoded mode, count members that re-encode at zstd level 3 to the stored frame.
    pub check_reencode: bool,
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct ProfileBytes {
    pub min: u32,
    pub avg: u32,
    pub max: u32,
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct FileCounts {
    pub counted: u64,
    pub zip: u64,
    pub passthrough: u64,
    pub skipped: u64,
    /// Entries that could not be decoded (always 0 in raw mode).
    pub decode_failed: u64,
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct WholeEntryDups {
    pub count: u64,
    pub bytes: u64,
}

/// Member totals of one kind (rlib, rmeta, obj, stderr, stdout, other), decoded mode only.
#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct KindTotals {
    pub members: u64,
    pub stored_bytes: u64,
    pub decoded_bytes: u64,
}

/// Result of the re-encode check (decoded mode with `--check-reencode`).
#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct Reencode {
    pub level: i32,
    pub checked_members: u64,
    pub identical_members: u64,
}

/// The zstd level that sccache uses when `SCCACHE_CACHE_ZSTD_LEVEL` is not set.
const SCCACHE_ZSTD_LEVEL: i32 = 3;

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct Chunks {
    pub refs: u64,
    pub unique: u64,
    pub unique_bytes: u64,
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct Compression {
    pub objects: u64,
    pub zstd_objects: u64,
    pub raw_bytes: u64,
    pub stored_bytes: u64,
    /// G = raw - stored. Negative would be an identity failure.
    pub saving_bytes: i64,
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct Ratios {
    pub apparent_over_orig: f64,
    pub allocated_over_orig: f64,
    pub apparent_over_logical: f64,
}

/// The JSON accounting, schema 1.
#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct Accounting {
    pub schema: u32,
    pub cache_dir: String,
    pub mode: Mode,
    pub profile: String,
    pub profile_bytes: ProfileBytes,
    pub zstd_level: i32,
    pub files: FileCounts,
    /// Hex BLAKE3 over every counted file in rel order of: rel bytes, 0x00, BLAKE3 of the file.
    pub input_digest: String,
    /// A: original bytes.
    pub orig_bytes: u64,
    pub orig_allocated_bytes: u64,
    /// B: bytes handed to the store in this mode.
    pub logical_bytes: u64,
    /// C: whole-entry duplicates by BLAKE3 of the mode bytes.
    pub whole_entry_dups: WholeEntryDups,
    /// Whole-entry duplicates by a digest that ignores member order (extra column).
    pub whole_entry_dups_canonical: WholeEntryDups,
    /// Member totals per kind in decoded mode; null in raw mode.
    pub members_by_kind: Option<BTreeMap<String, KindTotals>>,
    /// The caps on decoding that were in force.
    pub decode_limits: Limits,
    /// Re-encode check; null unless decoded mode ran with `--check-reencode`.
    pub reencode: Option<Reencode>,
    /// D: chunk references and unique chunks.
    pub chunks: Chunks,
    /// E = B - C.bytes - D.unique_bytes. Negative would be an identity failure.
    pub chunk_dedup_saving_bytes: i64,
    /// F = compression.raw_bytes - D.unique_bytes (manifest nodes).
    pub manifest_bytes: i64,
    /// G and the counts behind it.
    pub compression: Compression,
    /// H = compression.stored_bytes.
    pub stored_payload_bytes: u64,
    /// Sum of pack data lengths.
    pub pack_payload_bytes: u64,
    /// I = sum of count x 46 + 56 over packs.
    pub index_bytes: u64,
    pub packs: u64,
    pub lock_files: u64,
    /// J: sum of file lengths in the store directory.
    pub store_apparent_bytes: u64,
    /// K: sum of blocks x 512 in the store directory.
    pub store_allocated_bytes: u64,
    pub ratios: Ratios,
    pub identities_ok: bool,
    pub elapsed_s: f64,
}

impl Accounting {
    /// Check the size identities. The message names each failed identity and its values.
    pub fn check_identities(&self) -> Result<(), String> {
        let mut bad = Vec::new();
        let hi = self.stored_payload_bytes.checked_add(self.index_bytes);
        if hi != Some(self.store_apparent_bytes) {
            bad.push(format!(
                "H + I == J: stored_payload_bytes {} + index_bytes {} != store_apparent_bytes {}",
                self.stored_payload_bytes, self.index_bytes, self.store_apparent_bytes
            ));
        }
        if self.compression.stored_bytes != self.pack_payload_bytes {
            bad.push(format!(
                "compression.stored_bytes {} != pack_payload_bytes {}",
                self.compression.stored_bytes, self.pack_payload_bytes
            ));
        }
        if self.compression.raw_bytes < self.chunks.unique_bytes {
            bad.push(format!(
                "compression.raw_bytes {} < chunks.unique_bytes {}",
                self.compression.raw_bytes, self.chunks.unique_bytes
            ));
        }
        let after_dups = self.logical_bytes.checked_sub(self.whole_entry_dups.bytes);
        if after_dups.is_none_or(|a| self.chunks.unique_bytes > a) {
            bad.push(format!(
                "chunks.unique_bytes {} > logical_bytes {} - whole_entry_dups.bytes {}",
                self.chunks.unique_bytes, self.logical_bytes, self.whole_entry_dups.bytes
            ));
        }
        if self.mode == Mode::Raw && self.logical_bytes != self.orig_bytes {
            bad.push(format!(
                "raw mode: logical_bytes {} != orig_bytes {}",
                self.logical_bytes, self.orig_bytes
            ));
        }
        if self.chunk_dedup_saving_bytes < 0 {
            bad.push(format!(
                "chunk_dedup_saving_bytes is negative: {}",
                self.chunk_dedup_saving_bytes
            ));
        }
        if self.manifest_bytes < 0 {
            bad.push(format!(
                "manifest_bytes is negative: {}",
                self.manifest_bytes
            ));
        }
        if self.compression.saving_bytes < 0 {
            bad.push(format!(
                "compression.saving_bytes is negative: {}",
                self.compression.saving_bytes
            ));
        }
        if bad.is_empty() {
            Ok(())
        } else {
            Err(format!("identity check failed: {}", bad.join("; ")))
        }
    }
}

/// Show a path with the start of the HOME variable replaced by `~`.
pub fn display_path(p: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME") {
        let home = Path::new(&home);
        if !home.as_os_str().is_empty()
            && let Ok(rest) = p.strip_prefix(home)
        {
            return if rest.as_os_str().is_empty() {
                "~".to_string()
            } else {
                format!("~/{}", rest.display())
            };
        }
    }
    p.display().to_string()
}

fn clamp(d: i128) -> i64 {
    i64::try_from(d).unwrap_or(if d < 0 { i64::MIN } else { i64::MAX })
}

fn signed(a: u64, b: u64) -> i64 {
    clamp(i128::from(a) - i128::from(b))
}

fn ratio(n: u64, d: u64) -> f64 {
    if d == 0 { 0.0 } else { n as f64 / d as f64 }
}

/// A writable store holds a lease; renew it about every 15 seconds.
const RENEW_EVERY: Duration = Duration::from_secs(15);

/// Body bytes of one entry in the given mode. A zip entry that does not decode in decoded
/// mode is stored unchanged and counted in `files.decode_failed`.
fn mode_body(
    cfg: &MeasureConfig,
    file: &CacheFile,
    bytes: Vec<u8>,
    limits: &Limits,
    acc: &mut Accounting,
) -> Vec<u8> {
    if cfg.mode != Mode::Decoded || file.class != cache::FileClass::Zip {
        return bytes;
    }
    let mut checked = 0u64;
    let mut identical = 0u64;
    let result = entry::decode_entry_with(&bytes, limits, |member, plain| {
        if cfg.check_reencode {
            checked += 1;
            let mut again = Vec::new();
            if zstd::stream::copy_encode(plain, &mut again, SCCACHE_ZSTD_LEVEL).is_ok()
                && again == member.data
            {
                identical += 1;
            }
        }
    });
    match result {
        Ok(decoded) => {
            if let Some(r) = acc.reencode.as_mut() {
                r.checked_members += checked;
                r.identical_members += identical;
            }
            let kinds = acc.members_by_kind.get_or_insert_with(BTreeMap::new);
            for m in &decoded.members {
                let t = kinds.entry(m.kind.to_string()).or_default();
                t.members += 1;
                t.stored_bytes += m.stored_len;
                t.decoded_bytes += m.decoded_len;
            }
            decoded.body
        }
        Err(_) => {
            acc.files.decode_failed += 1;
            bytes
        }
    }
}

/// Ingest the cache into a new store and total everything.
pub fn measure(cfg: &MeasureConfig) -> Result<Accounting> {
    let started = Instant::now();
    store::check_store_path(&cfg.cache, &cfg.store)?;
    let walk = cache::walk(&cfg.cache)?;
    let chunk_store = store::open_new_store(&cfg.store, cfg.profile, cfg.zstd_level)?;
    let limits = Limits::default();

    let mut acc = Accounting {
        schema: 1,
        cache_dir: display_path(&cfg.cache),
        mode: cfg.mode,
        profile: cfg.profile.to_string(),
        profile_bytes: ProfileBytes {
            min: cfg.profile.min,
            avg: cfg.profile.avg,
            max: cfg.profile.max,
        },
        zstd_level: cfg.zstd_level,
        members_by_kind: (cfg.mode == Mode::Decoded).then(BTreeMap::new),
        decode_limits: limits,
        reencode: (cfg.mode == Mode::Decoded && cfg.check_reencode).then(|| Reencode {
            level: SCCACHE_ZSTD_LEVEL,
            ..Reencode::default()
        }),
        ..Accounting::default()
    };
    acc.files.skipped = walk.skipped;

    let mut run = RunState::new(limits);
    let mut last_renew = Instant::now();

    for file in &walk.files {
        if last_renew.elapsed() >= RENEW_EVERY {
            chunk_store
                .renew()
                .map_err(|e| anyhow::anyhow!("renew store lease: {e}"))?;
            last_renew = Instant::now();
        }
        ingest_file(cfg, file, &chunk_store, &mut acc, &mut run)?;
    }
    acc.input_digest = run.digest.finalize().to_hex().to_string();

    store::close_store(chunk_store)?;
    let totals = packs::read_store(&cfg.store)?;

    acc.compression = Compression {
        objects: totals.objects,
        zstd_objects: totals.zstd_objects,
        raw_bytes: totals.raw,
        stored_bytes: totals.stored,
        saving_bytes: signed(totals.raw, totals.stored),
    };
    acc.stored_payload_bytes = totals.stored;
    acc.pack_payload_bytes = totals.payload;
    acc.index_bytes = totals.index_bytes;
    acc.packs = totals.packs;
    acc.lock_files = totals.lock_files;
    acc.store_apparent_bytes = totals.apparent;
    acc.store_allocated_bytes = totals.allocated;
    acc.manifest_bytes = signed(totals.raw, acc.chunks.unique_bytes);
    acc.chunk_dedup_saving_bytes = clamp(
        i128::from(acc.logical_bytes)
            - i128::from(acc.whole_entry_dups.bytes)
            - i128::from(acc.chunks.unique_bytes),
    );
    acc.ratios = Ratios {
        apparent_over_orig: ratio(acc.store_apparent_bytes, acc.orig_bytes),
        allocated_over_orig: ratio(acc.store_allocated_bytes, acc.orig_bytes),
        apparent_over_logical: ratio(acc.store_apparent_bytes, acc.logical_bytes),
    };
    acc.identities_ok = acc.check_identities().is_ok();
    acc.elapsed_s = started.elapsed().as_secs_f64();
    Ok(acc)
}

/// What a run remembers between files.
struct RunState {
    limits: Limits,
    digest: blake3::Hasher,
    seen_bodies: HashSet<[u8; 32]>,
    seen_canonical: HashSet<[u8; 32]>,
    seen_chunks: HashSet<chunk_store::ObjectId>,
}

impl RunState {
    fn new(limits: Limits) -> Self {
        RunState {
            limits,
            digest: blake3::Hasher::new(),
            seen_bodies: HashSet::new(),
            seen_canonical: HashSet::new(),
            seen_chunks: HashSet::new(),
        }
    }
}

fn ingest_file(
    cfg: &MeasureConfig,
    file: &CacheFile,
    chunk_store: &chunk_store::ChunkStore,
    acc: &mut Accounting,
    run: &mut RunState,
) -> Result<()> {
    let bytes =
        std::fs::read(&file.path).with_context(|| format!("read {}", file.path.display()))?;
    acc.files.counted += 1;
    match file.class {
        cache::FileClass::Zip => acc.files.zip += 1,
        cache::FileClass::Passthrough => acc.files.passthrough += 1,
    }
    acc.orig_bytes += bytes.len() as u64;
    acc.orig_allocated_bytes += file.allocated;
    let orig_hash = blake3::hash(&bytes);
    run.digest.update(file.rel.as_bytes());
    run.digest.update(&[0u8]);
    run.digest.update(orig_hash.as_bytes());

    let body = mode_body(cfg, file, bytes, &run.limits, acc);
    acc.logical_bytes += body.len() as u64;
    let body_hash = *blake3::hash(&body).as_bytes();
    if !run.seen_bodies.insert(body_hash) {
        acc.whole_entry_dups.count += 1;
        acc.whole_entry_dups.bytes += body.len() as u64;
    }
    let canonical = *entry::canonical_digest(&body, &run.limits).as_bytes();
    if !run.seen_canonical.insert(canonical) {
        acc.whole_entry_dups_canonical.count += 1;
        acc.whole_entry_dups_canonical.bytes += body.len() as u64;
    }
    store::put_body(chunk_store, &body, |id, len| {
        acc.chunks.refs += 1;
        if run.seen_chunks.insert(id) {
            acc.chunks.unique += 1;
            acc.chunks.unique_bytes += len;
        }
    })
    .with_context(|| format!("store {}", file.path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn consistent() -> Accounting {
        Accounting {
            schema: 1,
            orig_bytes: 1000,
            logical_bytes: 1000,
            whole_entry_dups: WholeEntryDups {
                count: 1,
                bytes: 100,
            },
            chunks: Chunks {
                refs: 10,
                unique: 5,
                unique_bytes: 600,
            },
            chunk_dedup_saving_bytes: 300,
            manifest_bytes: 20,
            compression: Compression {
                objects: 6,
                zstd_objects: 1,
                raw_bytes: 620,
                stored_bytes: 600,
                saving_bytes: 20,
            },
            stored_payload_bytes: 600,
            pack_payload_bytes: 600,
            index_bytes: 150,
            store_apparent_bytes: 750,
            ..Accounting::default()
        }
    }

    #[test]
    fn consistent_value_passes() {
        assert_eq!(consistent().check_identities(), Ok(()));
    }

    #[test]
    fn broken_h_plus_i_names_the_identity() {
        let mut a = consistent();
        a.store_apparent_bytes += 1;
        let msg = a.check_identities().unwrap_err();
        assert!(msg.contains("H + I"), "{msg}");
    }

    #[test]
    fn negative_saving_is_a_failure_not_a_panic() {
        let mut a = consistent();
        a.chunk_dedup_saving_bytes = -5;
        assert!(a.check_identities().unwrap_err().contains("negative"));
    }

    #[test]
    fn raw_mode_logical_must_equal_orig() {
        let mut a = consistent();
        a.orig_bytes = 999;
        assert!(a.check_identities().unwrap_err().contains("raw mode"));
    }

    #[test]
    fn display_path_replaces_home() {
        let home = std::env::var("HOME").unwrap();
        let p = Path::new(&home).join("x/y");
        assert_eq!(display_path(&p), "~/x/y");
        assert_eq!(display_path(Path::new("/elsewhere/z")), "/elsewhere/z");
    }
}
