//! Compare two sccache directories key by key (MEAS-04).
//!
//! Both caches are only read. For each key that exists on both sides with different bytes,
//! the entry gets one verdict that says how the two zip entries differ. Member names are
//! compared as strings and are never used as file paths.

use crate::account::display_path;
use crate::cache::{self, CacheFile};
use crate::entry::{Limits, Member, decode_member, is_zip, read_members};
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// At most this many keys are listed in `only_a_keys` and `only_b_keys`.
const KEY_LIST_CAP: usize = 100;

/// How two different entries with the same key differ.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Same members with the same stored bytes; only the member order differs.
    OrderOnly,
    /// Same members, order and stored bytes; a zip header field (such as the unix mode) differs.
    HeaderOnly,
    /// Some member has different stored bytes.
    MemberBytesDiffer,
    /// The two entries do not hold the same member names.
    MemberSetDiffer,
    /// At least one side is not a zip.
    NonZipDiffer,
    /// At least one side is a zip that cannot be read.
    Unreadable,
}

/// One member whose stored bytes differ.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct MemberDiff {
    pub name: String,
    pub stored_equal: bool,
    /// Whether the decoded bytes are equal. `None` when a side does not decode.
    pub decoded_equal: Option<bool>,
}

/// One common key whose bytes differ.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct EntryDiff {
    pub key: String,
    pub verdict: Verdict,
    pub members_a: Vec<String>,
    pub members_b: Vec<String>,
    pub differing_members: Vec<MemberDiff>,
}

/// Key counts of the two sides.
#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyCounts {
    pub a: usize,
    pub b: usize,
    pub common: usize,
    pub only_a: usize,
    pub only_b: usize,
}

/// How many differing entries got each verdict.
#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct VerdictCounts {
    pub order_only: usize,
    pub header_only: usize,
    pub member_bytes_differ: usize,
    pub member_set_differ: usize,
    pub non_zip_differ: usize,
    pub unreadable: usize,
}

impl VerdictCounts {
    fn add(&mut self, v: Verdict) {
        match v {
            Verdict::OrderOnly => self.order_only += 1,
            Verdict::HeaderOnly => self.header_only += 1,
            Verdict::MemberBytesDiffer => self.member_bytes_differ += 1,
            Verdict::MemberSetDiffer => self.member_set_differ += 1,
            Verdict::NonZipDiffer => self.non_zip_differ += 1,
            Verdict::Unreadable => self.unreadable += 1,
        }
    }
}

/// The result of comparing two caches.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct CompareReport {
    pub schema: u32,
    pub a: String,
    pub b: String,
    pub keys: KeyCounts,
    pub only_a_keys: Vec<String>,
    pub only_b_keys: Vec<String>,
    /// Common keys with byte-identical entries.
    pub identical: usize,
    /// Common keys with different bytes.
    pub differ: usize,
    pub verdicts: VerdictCounts,
    /// One item per differing common key, in key order.
    pub entries: Vec<EntryDiff>,
    /// `identical`, `keys_equal_bytes_differ` or `keys_differ`.
    pub summary_verdict: String,
    pub cause: String,
}

fn by_key(dir: &Path) -> Result<BTreeMap<String, CacheFile>> {
    let walk = cache::walk(dir).with_context(|| format!("walk {}", dir.display()))?;
    Ok(walk.files.into_iter().map(|f| (f.rel.clone(), f)).collect())
}

/// Compare the caches `a` and `b`. Neither is changed.
pub fn compare(a: &Path, b: &Path, limits: &Limits) -> Result<CompareReport> {
    let files_a = by_key(a)?;
    let files_b = by_key(b)?;

    let only_a: Vec<&String> = files_a
        .keys()
        .filter(|k| !files_b.contains_key(*k))
        .collect();
    let only_b: Vec<&String> = files_b
        .keys()
        .filter(|k| !files_a.contains_key(*k))
        .collect();

    let mut identical = 0;
    let mut common = 0;
    let mut verdicts = VerdictCounts::default();
    let mut entries = Vec::new();
    for (key, fa) in &files_a {
        let Some(fb) = files_b.get(key) else { continue };
        common += 1;
        let bytes_a =
            std::fs::read(&fa.path).with_context(|| format!("read {}", fa.path.display()))?;
        let bytes_b =
            std::fs::read(&fb.path).with_context(|| format!("read {}", fb.path.display()))?;
        if bytes_a == bytes_b {
            identical += 1;
            continue;
        }
        let diff = classify(key, &bytes_a, &bytes_b, limits);
        verdicts.add(diff.verdict);
        entries.push(diff);
    }
    let differ = entries.len();

    let keys = KeyCounts {
        a: files_a.len(),
        b: files_b.len(),
        common,
        only_a: only_a.len(),
        only_b: only_b.len(),
    };
    let summary_verdict = if keys.only_a > 0 || keys.only_b > 0 {
        "keys_differ"
    } else if differ == 0 {
        "identical"
    } else {
        "keys_equal_bytes_differ"
    };
    let cause = cause_sentence(&keys, differ, &verdicts);
    Ok(CompareReport {
        schema: 1,
        a: display_path(a),
        b: display_path(b),
        keys,
        only_a_keys: only_a.into_iter().take(KEY_LIST_CAP).cloned().collect(),
        only_b_keys: only_b.into_iter().take(KEY_LIST_CAP).cloned().collect(),
        identical,
        differ,
        verdicts,
        entries,
        summary_verdict: summary_verdict.to_string(),
        cause,
    })
}

fn sorted_by_name(m: &[Member]) -> Vec<&Member> {
    let mut v: Vec<&Member> = m.iter().collect();
    v.sort_by(|x, y| x.name.as_bytes().cmp(y.name.as_bytes()));
    v
}

fn names(members: &[Member]) -> Vec<String> {
    members.iter().map(|m| m.name.clone()).collect()
}

/// Give two different byte strings of one key their verdict.
fn classify(key: &str, a: &[u8], b: &[u8], limits: &Limits) -> EntryDiff {
    let bare = |verdict, members_a, members_b| EntryDiff {
        key: key.to_string(),
        verdict,
        members_a,
        members_b,
        differing_members: Vec::new(),
    };
    if !is_zip(a) || !is_zip(b) {
        return bare(Verdict::NonZipDiffer, Vec::new(), Vec::new());
    }
    let (ma, mb) = match (read_members(a, limits), read_members(b, limits)) {
        (Ok(ma), Ok(mb)) => (ma, mb),
        (ra, rb) => {
            let n = |r: Result<Vec<Member>>| r.map(|m| names(&m)).unwrap_or_default();
            return bare(Verdict::Unreadable, n(ra), n(rb));
        }
    };
    let (names_a, names_b) = (names(&ma), names(&mb));

    // Pair the members by sorted name; the sort is stable, so a repeated name pairs in order.
    let (sa, sb) = (sorted_by_name(&ma), sorted_by_name(&mb));
    if sa.len() != sb.len() || sa.iter().zip(&sb).any(|(x, y)| x.name != y.name) {
        return bare(Verdict::MemberSetDiffer, names_a, names_b);
    }

    let differing_members: Vec<MemberDiff> = sa
        .iter()
        .zip(&sb)
        .filter(|(x, y)| x.data != y.data)
        .map(|(x, y)| {
            let decoded_equal = match (
                decode_member(&x.data, limits),
                decode_member(&y.data, limits),
            ) {
                (Ok(dx), Ok(dy)) => Some(dx == dy),
                _ => None,
            };
            MemberDiff {
                name: x.name.clone(),
                stored_equal: false,
                decoded_equal,
            }
        })
        .collect();
    if !differing_members.is_empty() {
        return EntryDiff {
            key: key.to_string(),
            verdict: Verdict::MemberBytesDiffer,
            members_a: names_a,
            members_b: names_b,
            differing_members,
        };
    }

    // Same names and same stored bytes. Only the order and the header fields are left.
    let modes_equal = sa.iter().zip(&sb).all(|(x, y)| x.unix_mode == y.unix_mode);
    let verdict = if names_a != names_b && modes_equal {
        Verdict::OrderOnly
    } else {
        Verdict::HeaderOnly
    };
    bare(verdict, names_a, names_b)
}

fn cause_sentence(keys: &KeyCounts, differ: usize, v: &VerdictCounts) -> String {
    let mut out = String::new();
    if keys.only_a > 0 || keys.only_b > 0 {
        out.push_str(&format!(
            "The key sets differ: {} keys only in A, {} keys only in B. ",
            keys.only_a, keys.only_b
        ));
    }
    if differ == 0 {
        out.push_str(&format!(
            "All {} common entries are byte-identical.",
            keys.common
        ));
    } else if v.order_only == differ {
        out.push_str(&format!(
            "All {differ} differing entries have the same members with the same bytes; \
             only the order of the members differs."
        ));
    } else {
        out.push_str(&format!(
            "Of {differ} differing entries: {} differ only in member order, {} only in a zip \
             header field, {} in member bytes, {} in the member set, {} are not zips, {} cannot be read.",
            v.order_only,
            v.header_only,
            v.member_bytes_differ,
            v.member_set_differ,
            v.non_zip_differ,
            v.unreadable
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::encode_entry;

    const M: u32 = 0o100_640;

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    /// Compare two caches that hold the one key `k/key` with the given bytes.
    fn one(a: &[u8], b: &[u8]) -> CompareReport {
        let ta = tempfile::tempdir().unwrap();
        let tb = tempfile::tempdir().unwrap();
        put(ta.path(), "k/key", a);
        put(tb.path(), "k/key", b);
        compare(ta.path(), tb.path(), &Limits::default()).unwrap()
    }

    fn entry(members: &[(&str, u32, &[u8])]) -> Vec<u8> {
        encode_entry(members, 3).unwrap()
    }

    #[test]
    fn identical_caches_are_identical() {
        let e = entry(&[("x", M, b"one"), ("y", M, b"two")]);
        let r = one(&e, &e);
        assert_eq!(r.keys.common, 1);
        assert_eq!(r.identical, r.keys.common);
        assert_eq!(r.differ, 0);
        assert_eq!(r.summary_verdict, "identical");
        assert!(r.entries.is_empty());
        assert!(!r.cause.is_empty());
    }

    #[test]
    fn swapped_member_order_is_order_only() {
        let a = entry(&[("x", M, b"one"), ("y", M, b"two")]);
        let b = entry(&[("y", M, b"two"), ("x", M, b"one")]);
        let r = one(&a, &b);
        assert_eq!(r.verdicts.order_only, 1);
        assert_eq!(r.summary_verdict, "keys_equal_bytes_differ");
        assert_eq!(r.entries[0].verdict, Verdict::OrderOnly);
        assert_eq!(r.entries[0].members_a, ["x", "y"]);
        assert_eq!(r.entries[0].members_b, ["y", "x"]);
        assert!(r.cause.contains("only the order of the members differs"));
    }

    #[test]
    fn changed_member_data_names_the_member() {
        let a = entry(&[("x", M, b"one"), ("y", M, b"two")]);
        let b = entry(&[("x", M, b"one"), ("y", M, b"TWO")]);
        let r = one(&a, &b);
        assert_eq!(r.verdicts.member_bytes_differ, 1);
        let d = &r.entries[0].differing_members;
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].name, "y");
        assert!(!d[0].stored_equal);
        assert_eq!(d[0].decoded_equal, Some(false));
    }

    #[test]
    fn same_data_at_another_zstd_level_has_equal_decoded_bytes() {
        let data = b"some data some data some data ".repeat(100);
        let a = encode_entry(&[("x", M, &data)], 1).unwrap();
        let b = encode_entry(&[("x", M, &data)], 19).unwrap();
        assert_ne!(a, b);
        let r = one(&a, &b);
        assert_eq!(r.entries[0].verdict, Verdict::MemberBytesDiffer);
        assert_eq!(r.entries[0].differing_members[0].name, "x");
        assert_eq!(r.entries[0].differing_members[0].decoded_equal, Some(true));
    }

    #[test]
    fn a_member_missing_on_one_side_is_member_set_differ() {
        let a = entry(&[("x", M, b"one"), ("y", M, b"two")]);
        let b = entry(&[("x", M, b"one")]);
        let r = one(&a, &b);
        assert_eq!(r.verdicts.member_set_differ, 1);
        assert_eq!(r.entries[0].members_a, ["x", "y"]);
        assert_eq!(r.entries[0].members_b, ["x"]);
    }

    #[test]
    fn another_unix_mode_is_header_only() {
        let a = entry(&[("x", 0o100_640, b"one")]);
        let b = entry(&[("x", 0o100_644, b"one")]);
        let r = one(&a, &b);
        assert_eq!(r.verdicts.header_only, 1);
        assert_eq!(r.entries[0].verdict, Verdict::HeaderOnly);
    }

    #[test]
    fn swapped_order_with_another_mode_is_header_only() {
        let a = entry(&[("x", 0o100_640, b"one"), ("y", M, b"two")]);
        let b = entry(&[("y", M, b"two"), ("x", 0o100_644, b"one")]);
        let r = one(&a, &b);
        assert_eq!(r.entries[0].verdict, Verdict::HeaderOnly);
    }

    #[test]
    fn differing_non_zips_are_non_zip_differ() {
        let r = one(b"\x02\x01\x00 one", b"\x02\x01\x00 two");
        assert_eq!(r.verdicts.non_zip_differ, 1);
        let zip = entry(&[("x", M, b"one")]);
        let r = one(&zip, b"\x02\x01\x00 two");
        assert_eq!(r.verdicts.non_zip_differ, 1);
    }

    #[test]
    fn a_broken_zip_is_unreadable() {
        let a = entry(&[("x", M, &b"one two three ".repeat(50))]);
        let b = a[..a.len() / 2].to_vec();
        assert!(is_zip(&b));
        let r = one(&a, &b);
        assert_eq!(r.verdicts.unreadable, 1);
        assert_eq!(r.entries[0].verdict, Verdict::Unreadable);
    }

    #[test]
    fn keys_on_one_side_make_keys_differ() {
        let ta = tempfile::tempdir().unwrap();
        let tb = tempfile::tempdir().unwrap();
        let e = entry(&[("x", M, b"one")]);
        put(ta.path(), "k/same", &e);
        put(tb.path(), "k/same", &e);
        put(ta.path(), "k/only-a", &e);
        put(tb.path(), "k/only-b", &e);
        put(ta.path(), "CACHEDIR.TAG", b"sig");
        let r = compare(ta.path(), tb.path(), &Limits::default()).unwrap();
        assert_eq!(
            r.keys,
            KeyCounts {
                a: 2,
                b: 2,
                common: 1,
                only_a: 1,
                only_b: 1
            }
        );
        assert_eq!(r.only_a_keys, ["k/only-a"]);
        assert_eq!(r.only_b_keys, ["k/only-b"]);
        assert_eq!(r.identical, 1);
        assert_eq!(r.summary_verdict, "keys_differ");
    }

    #[test]
    fn compare_does_not_change_the_caches() {
        let ta = tempfile::tempdir().unwrap();
        let tb = tempfile::tempdir().unwrap();
        put(ta.path(), "k/key", &entry(&[("x", M, b"one")]));
        put(tb.path(), "k/key", &entry(&[("x", M, b"two")]));
        let list = |d: &Path| cache::walk(d).unwrap().files.len();
        let before = (list(ta.path()), list(tb.path()));
        compare(ta.path(), tb.path(), &Limits::default()).unwrap();
        assert_eq!((list(ta.path()), list(tb.path())), before);
    }
}
