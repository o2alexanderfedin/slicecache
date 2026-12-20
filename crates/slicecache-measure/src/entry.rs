//! The sccache 0.20.1 entry codec.
//!
//! An sccache entry is a zip whose members are declared "Stored" but each hold one zstd
//! frame (`cache_io.rs` in sccache). This module reads such entries, decodes the frames,
//! re-packs the plain bytes as a zip of Stored members, and writes entries in the sccache
//! shape (`encode_entry`, the re-encode side that a later phase needs).
//!
//! Every parse path returns an error and never panics on entry content. Member names are
//! only read and written back into an in-memory zip; they are never used as file paths.

use anyhow::{Context, Result, anyhow, bail};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, System, ZipArchive, ZipWriter};

/// Caps that keep a damaged or crafted entry from using all memory. The per-member cap and
/// the per-entry total together bound the memory one entry can take.
#[derive(serde::Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Largest size of one member, as stored or as decoded.
    pub max_member_decoded: u64,
    /// Largest number of members in one entry.
    pub max_members: usize,
    /// Largest sum of the member sizes of one entry, as stored and as decoded.
    pub max_entry_decoded: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_member_decoded: 1 << 30,
            max_members: 4096,
            max_entry_decoded: 4 << 30,
        }
    }
}

/// One zip member as stored in the entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub unix_mode: Option<u32>,
    /// The bytes as stored in the zip member (a zstd frame in an sccache entry).
    pub data: Vec<u8>,
}

/// Sizes of one decoded member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberInfo {
    pub name: String,
    pub kind: &'static str,
    pub stored_len: u64,
    pub decoded_len: u64,
}

/// A decoded entry: the re-packed zip bytes and the member sizes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub body: Vec<u8>,
    pub members: Vec<MemberInfo>,
}

/// True when the bytes start with the zip local-header magic `PK 0x03 0x04`.
pub fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(&[b'P', b'K', 3, 4])
}

/// Read the members of a zip entry in archive order.
///
/// Fails on a bad zip, a member that is not Stored, more members than
/// `limits.max_members`, a member longer than `limits.max_member_decoded`, or members
/// that together pass `limits.max_entry_decoded`.
pub fn read_members(bytes: &[u8], limits: &Limits) -> Result<Vec<Member>> {
    let mut ar = ZipArchive::new(Cursor::new(bytes)).context("open zip")?;
    if ar.len() > limits.max_members {
        bail!(
            "zip has {} members, more than the limit of {}",
            ar.len(),
            limits.max_members
        );
    }
    let mut out = Vec::with_capacity(ar.len());
    let mut total: u64 = 0;
    for i in 0..ar.len() {
        let file = ar
            .by_index(i)
            .with_context(|| format!("open zip member {i}"))?;
        if file.compression() != CompressionMethod::Stored {
            bail!("zip member {i} is not Stored");
        }
        if file.size() > limits.max_member_decoded {
            bail!(
                "zip member {i} declares {} bytes, more than the limit of {}",
                file.size(),
                limits.max_member_decoded
            );
        }
        total = total.saturating_add(file.size());
        if total > limits.max_entry_decoded {
            bail!(
                "zip members together are more than the limit of {} bytes",
                limits.max_entry_decoded
            );
        }
        let name = file
            .name()
            .map(std::borrow::Cow::into_owned)
            .map_err(|e| anyhow!("zip member {i} name: {e}"))?;
        let unix_mode = file.unix_mode();
        let mut data = Vec::new();
        file.take(limits.max_member_decoded.saturating_add(1))
            .read_to_end(&mut data)
            .with_context(|| format!("read zip member {i}"))?;
        if data.len() as u64 > limits.max_member_decoded {
            bail!(
                "zip member {i} is longer than the limit of {} bytes",
                limits.max_member_decoded
            );
        }
        out.push(Member {
            name,
            unix_mode,
            data,
        });
    }
    Ok(out)
}

/// Decode one zstd frame with the streaming decoder.
///
/// Fails when the output passes `limits.max_member_decoded`, or when the frame is bad.
pub fn decode_member(stored: &[u8], limits: &Limits) -> Result<Vec<u8>> {
    let decoder = zstd::stream::read::Decoder::new(stored).context("start zstd decoder")?;
    let mut out = Vec::new();
    decoder
        .take(limits.max_member_decoded.saturating_add(1))
        .read_to_end(&mut out)
        .context("decode zstd frame")?;
    if out.len() as u64 > limits.max_member_decoded {
        bail!(
            "decoded member is longer than the limit of {} bytes",
            limits.max_member_decoded
        );
    }
    Ok(out)
}

fn stored_options(unix_mode: Option<u32>) -> SimpleFileOptions {
    // The zip `time` feature is off, so the date is 1980-01-01 and repacks are repeatable.
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .system(System::Unix);
    match unix_mode {
        Some(m) => opts.unix_permissions(m),
        None => opts,
    }
}

/// Decode every member of an entry and re-pack the plain bytes as a zip of Stored members,
/// with the same names, unix modes and order.
pub fn decode_entry(bytes: &[u8], limits: &Limits) -> Result<Decoded> {
    decode_entry_with(bytes, limits, |_, _| {})
}

/// Like [`decode_entry`], and calls `visit(member, decoded_bytes)` for each member after it
/// decodes. When the function returns an error, some members may have been visited already.
pub fn decode_entry_with(
    bytes: &[u8],
    limits: &Limits,
    mut visit: impl FnMut(&Member, &[u8]),
) -> Result<Decoded> {
    if !is_zip(bytes) {
        bail!("not a zip entry");
    }
    let members = read_members(bytes, limits)?;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let mut infos = Vec::with_capacity(members.len());
    let mut total: u64 = 0;
    for member in &members {
        let plain = decode_member(&member.data, limits)
            .with_context(|| format!("decode member {:?}", member.name))?;
        total = total.saturating_add(plain.len() as u64);
        if total > limits.max_entry_decoded {
            bail!(
                "decoded members together are more than the limit of {} bytes",
                limits.max_entry_decoded
            );
        }
        visit(member, &plain);
        writer
            .start_file(member.name.as_str(), stored_options(member.unix_mode))
            .context("start repacked member")?;
        writer.write_all(&plain).context("write repacked member")?;
        infos.push(MemberInfo {
            kind: member_kind(&member.name),
            name: member.name.clone(),
            stored_len: member.data.len() as u64,
            decoded_len: plain.len() as u64,
        });
    }
    let body = writer.finish().context("finish repacked zip")?.into_inner();
    Ok(Decoded {
        body,
        members: infos,
    })
}

/// Write an entry in the sccache 0.20.1 shape: Stored members, unix system, the given unix
/// mode, each holding one zstd frame of the data at `level`.
pub fn encode_entry(members: &[(&str, u32, &[u8])], level: i32) -> Result<Vec<u8>> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, mode, data) in members {
        writer
            .start_file(*name, stored_options(Some(*mode)))
            .with_context(|| format!("start member {name:?}"))?;
        zstd::stream::copy_encode(*data, &mut writer, level)
            .with_context(|| format!("encode member {name:?}"))?;
    }
    Ok(writer.finish().context("finish zip")?.into_inner())
}

/// A digest of an entry that does not depend on member order.
///
/// When `read_members` succeeds: BLAKE3 over the members sorted by name of
/// name bytes, 0x00, unix mode as u32 LE (0 when absent), data length as u64 LE, data.
/// Otherwise: BLAKE3 of the body.
pub fn canonical_digest(body: &[u8], limits: &Limits) -> blake3::Hash {
    let mut members = match read_members(body, limits) {
        Ok(m) if is_zip(body) => m,
        _ => return blake3::hash(body),
    };
    members.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    let mut hasher = blake3::Hasher::new();
    for m in &members {
        hasher.update(m.name.as_bytes());
        hasher.update(&[0u8]);
        hasher.update(&m.unix_mode.unwrap_or(0).to_le_bytes());
        hasher.update(&(m.data.len() as u64).to_le_bytes());
        hasher.update(&m.data);
    }
    hasher.finalize()
}

/// The kind of a member by name: rlib, rmeta, obj, stderr, stdout or other.
pub fn member_kind(name: &str) -> &'static str {
    if name.ends_with(".rlib") {
        "rlib"
    } else if name.ends_with(".rmeta") {
        "rmeta"
    } else {
        match name {
            "obj" => "obj",
            "stderr" => "stderr",
            "stdout" => "stdout",
            _ => "other",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

    fn plain_members() -> Vec<(&'static str, u32, Vec<u8>)> {
        vec![
            (
                "libfoo-1.rlib",
                0o100_640,
                b"rlib data rlib data rlib data ".repeat(200),
            ),
            ("libfoo-1.rmeta", 0o100_640, b"meta ".repeat(50)),
            ("stderr", 0o100_644, Vec::new()),
        ]
    }

    fn encoded(level: i32) -> Vec<u8> {
        let owned = plain_members();
        let refs: Vec<(&str, u32, &[u8])> = owned
            .iter()
            .map(|(n, m, d)| (*n, *m, d.as_slice()))
            .collect();
        encode_entry(&refs, level).unwrap()
    }

    #[test]
    fn round_trip_keeps_names_order_modes_and_plain_bytes() {
        let entry = encoded(3);
        let decoded = decode_entry(&entry, &Limits::default()).unwrap();
        let back = read_members(&decoded.body, &Limits::default()).unwrap();
        let owned = plain_members();
        assert_eq!(back.len(), owned.len());
        for (m, (name, mode, data)) in back.iter().zip(&owned) {
            assert_eq!(m.name, *name);
            assert_eq!(m.unix_mode, Some(*mode));
            assert_eq!(&m.data, data);
        }
        assert_eq!(decoded.members.len(), 3);
        assert_eq!(decoded.members[0].kind, "rlib");
        assert_eq!(decoded.members[0].decoded_len, owned[0].2.len() as u64);
        assert!(decoded.members[0].stored_len < decoded.members[0].decoded_len);
    }

    #[test]
    fn repack_is_repeatable_and_dated_1980() {
        let entry = encoded(3);
        let a = decode_entry(&entry, &Limits::default()).unwrap();
        let b = decode_entry(&entry, &Limits::default()).unwrap();
        assert_eq!(a.body, b.body);
        let mut ar = ZipArchive::new(Cursor::new(a.body.as_slice())).unwrap();
        for i in 0..ar.len() {
            let f = ar.by_index(i).unwrap();
            let t = f.last_modified().expect("a date");
            assert_eq!((t.year(), t.month(), t.day()), (1980, 1, 1));
        }
    }

    #[test]
    fn encoded_members_are_stored_zstd_frames() {
        let entry = encoded(3);
        let mut ar = ZipArchive::new(Cursor::new(entry.as_slice())).unwrap();
        assert_eq!(ar.len(), 3);
        for i in 0..ar.len() {
            let mut f = ar.by_index(i).unwrap();
            assert_eq!(f.compression(), CompressionMethod::Stored);
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            assert!(data.starts_with(&ZSTD_MAGIC), "member {i}");
        }
    }

    #[test]
    fn non_zip_is_not_zip_and_is_an_error() {
        let bytes = [2u8, 1, 0, 9, 9, 9];
        assert!(!is_zip(&bytes));
        assert!(decode_entry(&bytes, &Limits::default()).is_err());
    }

    #[test]
    fn member_over_the_limit_is_an_error() {
        let big = vec![7u8; 10 * 1024];
        let entry = encode_entry(&[("obj", 0o100_640, &big)], 3).unwrap();
        let limits = Limits {
            max_member_decoded: 1024,
            ..Limits::default()
        };
        // The stored frame of 10 KiB of one byte value is small, so the decode cap is what trips.
        let err = decode_entry(&entry, &limits).unwrap_err();
        assert!(format!("{err:#}").contains("limit"), "{err:#}");
    }

    #[test]
    fn entry_total_over_the_limit_is_an_error() {
        let a = vec![7u8; 6 * 1024];
        let entry = encode_entry(&[("a", 0o100_640, &a), ("b", 0o100_640, &a)], 3).unwrap();
        let limits = Limits {
            max_entry_decoded: 10 * 1024,
            ..Limits::default()
        };
        // Each member is under the member cap; only the sum trips the entry cap.
        let err = decode_entry(&entry, &limits).unwrap_err();
        assert!(format!("{err:#}").contains("limit"), "{err:#}");
        assert!(decode_entry(&entry, &Limits::default()).is_ok());
    }

    #[test]
    fn too_many_members_is_an_error() {
        let entry = encoded(3);
        let limits = Limits {
            max_members: 2,
            ..Limits::default()
        };
        let err = decode_entry(&entry, &limits).unwrap_err();
        assert!(format!("{err:#}").contains("limit"), "{err:#}");
    }

    #[test]
    fn truncated_zip_is_an_error_not_a_panic() {
        let entry = encoded(3);
        assert!(entry.len() > 100);
        assert!(is_zip(&entry[..100]));
        assert!(decode_entry(&entry[..100], &Limits::default()).is_err());
        assert!(read_members(&entry[..100], &Limits::default()).is_err());
    }

    #[test]
    fn damaged_frame_is_an_error() {
        let frame = zstd::stream::encode_all(&b"hello hello hello"[..], 3).unwrap();
        assert!(decode_member(&frame, &Limits::default()).is_ok());
        assert!(decode_member(&frame[..frame.len() - 3], &Limits::default()).is_err());
        assert!(decode_member(&[1, 2, 3, 4, 5, 6, 7, 8], &Limits::default()).is_err());
    }

    #[test]
    fn canonical_digest_ignores_member_order() {
        let a = encode_entry(&[("x", 0o100_640, b"one"), ("y", 0o100_644, b"two")], 3).unwrap();
        let b = encode_entry(&[("y", 0o100_644, b"two"), ("x", 0o100_640, b"one")], 3).unwrap();
        assert_ne!(a, b);
        let l = Limits::default();
        assert_eq!(canonical_digest(&a, &l), canonical_digest(&b, &l));
        let c = encode_entry(&[("x", 0o100_640, b"one"), ("y", 0o100_644, b"TWO")], 3).unwrap();
        assert_ne!(canonical_digest(&a, &l), canonical_digest(&c, &l));
    }

    #[test]
    fn canonical_digest_of_a_non_zip_is_the_plain_hash() {
        let body = b"not a zip at all";
        assert_eq!(
            canonical_digest(body, &Limits::default()),
            blake3::hash(body)
        );
    }

    #[test]
    fn member_kind_maps_names() {
        assert_eq!(member_kind("libx.rlib"), "rlib");
        assert_eq!(member_kind("libx.rmeta"), "rmeta");
        assert_eq!(member_kind("obj"), "obj");
        assert_eq!(member_kind("stderr"), "stderr");
        assert_eq!(member_kind("stdout"), "stdout");
        assert_eq!(member_kind("foo.d"), "other");
        assert_eq!(member_kind("obj2"), "other");
    }
}
