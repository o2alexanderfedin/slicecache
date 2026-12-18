//! Walk an sccache directory: list the entry files, classify them, size them.
//!
//! The walk only reads. It never creates or changes anything under the cache.

use anyhow::{Context, Result};
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// First four bytes of a zip entry: `PK 0x03 0x04`.
const ZIP_MAGIC: [u8; 4] = [b'P', b'K', 3, 4];

/// What an entry file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileClass {
    /// A file that starts with the zip local-header magic.
    Zip,
    /// Any other file (for example the C/C++ preprocessor entries).
    Passthrough,
}

/// One regular file of the cache.
#[derive(Debug, Clone)]
pub struct CacheFile {
    /// Path relative to the cache root, with `/` separators.
    pub rel: String,
    pub path: PathBuf,
    /// Apparent size (`st_size`).
    pub len: u64,
    /// Allocated size (`st_blocks * 512`).
    pub allocated: u64,
    pub class: FileClass,
}

/// The result of a walk.
#[derive(Debug, Clone)]
pub struct CacheWalk {
    /// Counted files, sorted by `rel`.
    pub files: Vec<CacheFile>,
    /// Files that were seen and not counted (`CACHEDIR.TAG`).
    pub skipped: u64,
}

/// Walk `dir` and return its counted files, sorted by relative path.
pub fn walk(dir: &Path) -> Result<CacheWalk> {
    let mut files = Vec::new();
    let mut skipped = 0;
    visit(dir, "", &mut files, &mut skipped)?;
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(CacheWalk { files, skipped })
}

fn visit(dir: &Path, prefix: &str, out: &mut Vec<CacheFile>, skipped: &mut u64) -> Result<()> {
    let entries = std::fs::read_dir(dir).with_context(|| format!("read dir {}", dir.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| format!("read dir {}", dir.display()))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let meta =
            std::fs::symlink_metadata(&path).with_context(|| format!("stat {}", path.display()))?;
        if meta.is_dir() {
            visit(&path, &rel, out, skipped)?;
        } else if meta.is_file() {
            if name == "CACHEDIR.TAG" {
                *skipped += 1;
                continue;
            }
            let class = classify(&path)?;
            out.push(CacheFile {
                rel,
                path,
                len: meta.len(),
                allocated: meta.blocks() * 512,
                class,
            });
        }
    }
    Ok(())
}

fn classify(path: &Path) -> Result<FileClass> {
    let mut f = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut head = [0u8; 4];
    let mut got = 0;
    while got < head.len() {
        let n = f
            .read(&mut head[got..])
            .with_context(|| format!("read {}", path.display()))?;
        if n == 0 {
            break;
        }
        got += n;
    }
    Ok(if got == 4 && head == ZIP_MAGIC {
        FileClass::Zip
    } else {
        FileClass::Passthrough
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    #[test]
    fn walk_skips_cachedir_tag_and_counts_it() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "CACHEDIR.TAG", b"sig");
        write(t.path(), "preprocessor/CACHEDIR.TAG", b"sig");
        write(t.path(), "a/b/key", b"PK\x03\x04data");
        let w = walk(t.path()).unwrap();
        assert_eq!(w.skipped, 2);
        assert_eq!(w.files.len(), 1);
    }

    #[test]
    fn walk_sorts_by_rel_with_slashes() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "z/y/2", b"x");
        write(t.path(), "a/b/1", b"x");
        write(t.path(), "preprocessor/1/2/3/k", b"x");
        let rels: Vec<String> = walk(t.path())
            .unwrap()
            .files
            .into_iter()
            .map(|f| f.rel)
            .collect();
        assert_eq!(rels, ["a/b/1", "preprocessor/1/2/3/k", "z/y/2"]);
    }

    #[test]
    fn walk_classifies_by_zip_magic() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "zip", b"PK\x03\x04rest");
        write(t.path(), "other", b"\x02\x01\x00rest");
        write(t.path(), "short", b"PK");
        write(t.path(), "empty", b"");
        let w = walk(t.path()).unwrap();
        let class = |rel: &str| w.files.iter().find(|f| f.rel == rel).unwrap().class;
        assert_eq!(class("zip"), FileClass::Zip);
        assert_eq!(class("other"), FileClass::Passthrough);
        assert_eq!(class("short"), FileClass::Passthrough);
        assert_eq!(class("empty"), FileClass::Passthrough);
    }

    #[test]
    fn walk_reports_len_and_allocated() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), "f", &[7u8; 5000]);
        let w = walk(t.path()).unwrap();
        assert_eq!(w.files[0].len, 5000);
        assert!(w.files[0].allocated > 0);
        assert_eq!(w.files[0].allocated % 512, 0);
    }
}
