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

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a pack: payload, table (id 33 zero bytes, offset, stored, raw, kind), tail.
    fn build_pack(objects: &[(u32, u32, u8)]) -> Vec<u8> {
        let dlen: u32 = objects.iter().map(|o| o.0).sum();
        let mut b = vec![0u8; dlen as usize];
        let mut off = 0u32;
        for &(stored, raw, kind) in objects {
            let mut e = vec![0u8; 33];
            e.extend(off.to_le_bytes());
            e.extend(stored.to_le_bytes());
            e.extend(raw.to_le_bytes());
            e.push(kind);
            b.extend(e);
            off += stored;
        }
        let mut tail = b"slfspak2".to_vec();
        tail.extend((objects.len() as u32).to_le_bytes());
        tail.extend(dlen.to_le_bytes());
        tail.extend([0u8; 40]);
        b.extend(tail);
        b
    }

    fn write_tmp(b: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("pk");
        std::fs::write(&p, b).unwrap();
        (t, p)
    }

    #[test]
    fn read_pack_totals_a_known_pack() {
        let (_t, p) = write_tmp(&build_pack(&[(100, 400, 1), (50, 50, 0)]));
        let s = read_pack(&p).unwrap();
        assert_eq!(
            s,
            PackStats {
                count: 2,
                payload: 150,
                raw: 450,
                stored: 150,
                zstd_objects: 1,
                table_tail: 2 * 46 + 56,
            }
        );
    }

    #[test]
    fn read_pack_rejects_wrong_magic() {
        let mut b = build_pack(&[(10, 10, 0)]);
        let n = b.len();
        b[n - 56] = b'X';
        let (_t, p) = write_tmp(&b);
        let err = read_pack(&p).unwrap_err();
        assert!(format!("{err:#}").contains("pk"), "{err:#}");
        assert!(format!("{err:#}").contains("magic"), "{err:#}");
    }

    #[test]
    fn read_pack_rejects_short_file() {
        let (_t, p) = write_tmp(&[0u8; 20]);
        let err = read_pack(&p).unwrap_err();
        assert!(format!("{err:#}").contains("pk"), "{err:#}");
        assert!(format!("{err:#}").contains("too short"), "{err:#}");
    }

    #[test]
    fn read_pack_rejects_length_mismatch() {
        let mut b = build_pack(&[(10, 10, 0)]);
        b.insert(0, 0); // one extra byte of payload that the tail does not know
        let (_t, p) = write_tmp(&b);
        let err = read_pack(&p).unwrap_err();
        assert!(format!("{err:#}").contains("pk"), "{err:#}");
        assert!(format!("{err:#}").contains("length mismatch"), "{err:#}");
    }

    #[test]
    fn read_store_sums_packs_and_counts_locks() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("pack/ab")).unwrap();
        std::fs::write(t.path().join("lock-pack"), b"").unwrap();
        let pack = build_pack(&[(100, 400, 1)]);
        std::fs::write(t.path().join("pack/ab/p1"), &pack).unwrap();
        let s = read_store(t.path()).unwrap();
        assert_eq!(s.packs, 1);
        assert_eq!(s.lock_files, 1);
        assert_eq!(s.files, 2);
        assert_eq!(s.apparent, pack.len() as u64);
        assert_eq!(s.index_bytes, 46 + 56);
        assert_eq!(s.stored + s.index_bytes, s.apparent);
    }
}
