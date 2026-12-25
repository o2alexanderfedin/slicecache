//! A per-file zstd baseline for build outputs: what a cache that drops whole-file duplicates and
//! compresses each file with zstd level 1 would keep. The state is cumulative over runs, so a
//! series of builds gives the bytes such a cache holds after all of them. Against the disk bytes
//! of the chunk store, it splits the gain of zstd from the gain of chunk dedup.
//!
//! A cache entry of a compile holds the object and the files the compile writes beside it (the
//! dependency file, and `.dwo`, `.gcno`, `.su`, `.ci`, `.dia` when flags ask for them), plus
//! stdout and stderr. The baseline counts the object and these side files; stdout and stderr
//! are not files in the build folder, so they stay out.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The zstd level of the baseline.
pub const ZSTD_LEVEL: i32 = 1;

/// The cumulative state of the baseline. It holds content hashes, never paths.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// Object files over all runs, duplicates included.
    pub files: u64,
    /// Object files with content not seen before.
    pub distinct: u64,
    /// Sum of the sizes of the distinct files.
    pub raw_bytes: u64,
    /// Sum of the zstd level 1 sizes of the distinct files.
    pub zstd_bytes: u64,
    /// Side files (beside an object) over all runs, duplicates included.
    #[serde(default)]
    pub side_files: u64,
    /// Side files with content not seen before.
    #[serde(default)]
    pub side_distinct: u64,
    /// BLAKE3 of each distinct file, as hex.
    pub hashes: BTreeSet<String>,
}

/// What one run printed: the cumulative totals and what this run added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub files: u64,
    pub distinct: u64,
    pub raw_bytes: u64,
    pub zstd_bytes: u64,
    pub side_files: u64,
    pub side_distinct: u64,
    /// Object files found in this run.
    pub run_files: u64,
    /// Object files of this run with content not seen before.
    pub run_new: u64,
    /// The zstd bytes that this run added.
    pub run_zstd_bytes: u64,
}

/// Read the state; a missing file is an empty state.
pub fn load(path: &Path) -> Result<State> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .with_context(|| format!("parse the state {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
        Err(e) => Err(e).with_context(|| format!("read the state {}", path.display())),
    }
}

/// Write the state through a temporary file in the same folder, so a stop leaves the old state.
pub fn save(path: &Path, state: &State) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, serde_json::to_vec(state)?)
        .with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("rename to {}", path.display()))
}

/// The `*.o` files under DIR, sorted. Symbolic links are not followed.
pub fn object_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for entry in std::fs::read_dir(&d).with_context(|| format!("read {}", d.display()))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                todo.push(path);
            } else if kind.is_file() && path.extension().is_some_and(|e| e == "o") {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Extensions of the files that a compile writes beside its object, and that sccache or ccache
/// keep in the entry: the dependency file, split DWARF, coverage notes, stack usage, call graph
/// info, serialized diagnostics.
const SIDE: [&str; 6] = ["d", "dwo", "gcno", "su", "ci", "dia"];

/// The side files of OBJECT that exist: `<object>.d` (the name CMake gives the dependency
/// file), and `<stem>.<ext>` for each extension in [`SIDE`]. Sorted, each once.
pub fn side_files(object: &Path) -> Vec<PathBuf> {
    let mut cmake_d = object.as_os_str().to_owned();
    cmake_d.push(".d");
    let mut out: Vec<PathBuf> = std::iter::once(PathBuf::from(cmake_d))
        .chain(SIDE.iter().map(|ext| object.with_extension(ext)))
        .filter(|p| p != object)
        .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Add one file to the state; returns its zstd size when its content is new.
fn add_file(state: &mut State, path: &Path) -> Result<Option<u64>> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let hash = blake3::hash(&bytes).to_hex().to_string();
    if !state.hashes.insert(hash) {
        return Ok(None);
    }
    let packed = zstd::bulk::compress(&bytes, ZSTD_LEVEL)
        .with_context(|| format!("zstd {}", path.display()))?;
    state.raw_bytes += bytes.len() as u64;
    state.zstd_bytes += packed.len() as u64;
    Ok(Some(packed.len() as u64))
}

/// Add the object files of DIR, and the side files beside them, to the state.
pub fn add_dir(state: &mut State, dir: &Path) -> Result<Report> {
    let files = object_files(dir)?;
    let mut run_new = 0;
    let mut run_zstd_bytes = 0;
    for path in &files {
        state.files += 1;
        if let Some(packed) = add_file(state, path)? {
            state.distinct += 1;
            run_new += 1;
            run_zstd_bytes += packed;
        }
        for side in side_files(path) {
            state.side_files += 1;
            if let Some(packed) = add_file(state, &side)? {
                state.side_distinct += 1;
                run_zstd_bytes += packed;
            }
        }
    }
    Ok(Report {
        files: state.files,
        distinct: state.distinct,
        raw_bytes: state.raw_bytes,
        zstd_bytes: state.zstd_bytes,
        side_files: state.side_files,
        side_distinct: state.side_distinct,
        run_files: files.len() as u64,
        run_new,
        run_zstd_bytes,
    })
}

/// Load the state, add DIR, save the state, and return the report.
pub fn run(state_path: &Path, dir: &Path) -> Result<Report> {
    let mut state = load(state_path)?;
    let report = add_dir(&mut state, dir)?;
    save(state_path, &state)?;
    Ok(report)
}
