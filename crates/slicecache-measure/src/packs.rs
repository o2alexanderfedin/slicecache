//! Read the tables of SliceFS pack files (`slfspak2`) and total a store directory.
//!
//! Pack layout: payload (`data length` bytes), then `count` table entries of 46 bytes,
//! then a 56-byte tail. A table entry holds, after the 33-byte id: offset, stored size,
//! raw size (u32 little endian) and a kind byte (1 = one zstd frame).

use anyhow::{Context, Result, bail, ensure};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const ENTRY: usize = 46;
const TAIL: usize = 56;
const MAGIC: &[u8; 8] = b"slfspak2";

/// Totals of one pack file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PackStats {
    pub count: u64,
    pub payload: u64,
    pub raw: u64,
    pub stored: u64,
    pub zstd_objects: u64,
    pub table_tail: u64,
}

fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    let bytes: [u8; 4] = b
        .get(at..at + 4)
        .and_then(|s| s.try_into().ok())
        .context("short field")?;
    Ok(u32::from_le_bytes(bytes))
}

/// Parse the tail and table of one pack file. Errors name the file.
pub fn read_pack(path: &Path) -> Result<PackStats> {
    let b = std::fs::read(path).with_context(|| format!("read pack {}", path.display()))?;
    parse_pack(&b).with_context(|| format!("pack {}", path.display()))
}

fn parse_pack(b: &[u8]) -> Result<PackStats> {
    ensure!(b.len() >= TAIL, "too short ({} bytes)", b.len());
    let t = &b[b.len() - TAIL..];
    ensure!(&t[..8] == MAGIC, "not a slfspak2 pack (bad magic)");
    let count = u32_at(t, 8)? as usize;
    let dlen = u32_at(t, 12)? as usize;
    let want = count
        .checked_mul(ENTRY)
        .and_then(|n| n.checked_add(dlen))
        .and_then(|n| n.checked_add(TAIL));
    ensure!(
        want == Some(b.len()),
        "length mismatch: file has {} bytes, tail says data {dlen} + {count} x {ENTRY} + {TAIL}",
        b.len()
    );
    let (mut raw, mut stored, mut nz) = (0u64, 0u64, 0u64);
    for i in 0..count {
        let e = &b[dlen + i * ENTRY..dlen + (i + 1) * ENTRY];
        stored += u64::from(u32_at(e, 37)?);
        raw += u64::from(u32_at(e, 41)?);
        if e[45] == 1 {
            nz += 1;
        }
    }
    Ok(PackStats {
        count: count as u64,
        payload: dlen as u64,
        raw,
        stored,
        zstd_objects: nz,
        table_tail: (count * ENTRY + TAIL) as u64,
    })
}

/// Totals of a store directory.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StoreTotals {
    pub packs: u64,
    pub objects: u64,
    pub payload: u64,
    pub raw: u64,
    pub stored: u64,
    pub zstd_objects: u64,
    /// Table and tail bytes of all packs: the only index a plain store has.
    pub index_bytes: u64,
    /// Sum of file lengths of every regular file in the store directory.
    pub apparent: u64,
    /// Sum of `st_blocks * 512` of every regular file in the store directory.
    pub allocated: u64,
    pub files: u64,
    pub lock_files: u64,
}

/// Walk a closed store directory and total its files and packs.
pub fn read_store(dir: &Path) -> Result<StoreTotals> {
    let mut t = StoreTotals::default();
    visit(dir, true, false, &mut t)?;
    Ok(t)
}

fn visit(dir: &Path, is_root: bool, in_pack: bool, t: &mut StoreTotals) -> Result<()> {
    let entries = std::fs::read_dir(dir).with_context(|| format!("read dir {}", dir.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| format!("read dir {}", dir.display()))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = std::fs::symlink_metadata(&path)
            .with_context(|| format!("stat {}", path.display()))?;
        if meta.is_dir() {
            let child_in_pack = in_pack || (is_root && name == "pack");
            visit(&path, false, child_in_pack, t)?;
        } else if meta.is_file() {
            t.files += 1;
            t.apparent += meta.len();
            t.allocated += meta.blocks() * 512;
            if name.starts_with("lock-") {
                t.lock_files += 1;
            }
            if in_pack {
                let p = read_pack(&path)?;
                t.packs += 1;
                t.objects += p.count;
                t.payload += p.payload;
                t.raw += p.raw;
                t.stored += p.stored;
                t.zstd_objects += p.zstd_objects;
                t.index_bytes += p.table_tail;
            }
        } else {
            bail!("unexpected entry in store: {}", path.display());
        }
    }
    Ok(())
}
