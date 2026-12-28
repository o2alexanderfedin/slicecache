//! Split the call graph of a macOS `sample` file into regions (store read, store write, sync,
//! index, key, extract, disk cache) and leaf kinds (decode, check, copy, io, crc, alloc).
//!
//! These are shares of a sampling profile, not timed stages. The output holds only the fixed
//! region and kind names and counts: no frame text.
//!
//! A line of the call graph is `<indent><tree marks> <count> <frame>  (in <image>) ...`, where
//! the tree marks are `+`, `!`, `:`, `|` and spaces. The column of the count is the depth: the
//! parent of a node is the nearest line above it with a smaller column. The self samples of a
//! node (its count minus the counts of its children) are the samples whose top of stack is that
//! frame.

use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

/// The kind of every split, so that a report says these are sampled shares.
pub const KIND: &str = "sampled shares";

/// The regions, in output order. A self sample goes to the region of its nearest ancestor frame
/// (the frame itself included) that matches a rule, else to `other`.
const REGIONS: [&str; 8] = [
    "store_read",
    "store_write",
    "sync",
    "index",
    "key",
    "extract",
    "disk_cache",
    "other",
];

/// The leaf kinds, in output order.
const KINDS: [&str; 7] = ["decode", "check", "copy", "io", "crc", "alloc", "other"];

/// Leaves where a thread waits; their samples are idle and not in the region shares.
/// `__fcntl` matches all `fcntl` calls; in the samples almost all of them are the F_FULLFSYNC wait
/// of `File::sync_all`. `__psynch_mutexwait` is a lock wait.
const IDLE: [&str; 11] = [
    "__psynch_cvwait",
    "__psynch_mutexwait",
    "__fcntl",
    "semaphore_wait_trap",
    "kevent",
    "__semwait",
    "mach_msg",
    "__select",
    "__wait4",
    "__workq_kernreturn",
    "__ulock_wait",
];

/// The section headers that end the call graph.
const END: [&str; 3] = [
    "Total number in stack",
    "Sort by top of stack",
    "Binary Images",
];

/// The region of one frame, if it matches a rule.
fn region_of(frame: &str) -> Option<usize> {
    let has = |s: &str| frame.contains(s);
    let name = if has("ChunkStore") && has("sync") {
        "sync"
    } else if (has("BlobReader") && has("read_at")) || (has("ChunkStore") && has("open")) {
        "store_read"
    } else if has("BlobWriter") {
        "store_write"
    } else if has("ActionCache") {
        "index"
    } else if has("generate_hash_key") || (has("Digest") && has("update_from_file")) {
        // The file hashing of a key runs on the blocking pool, without generate_hash_key above.
        "key"
    } else if has("extract_objects") {
        "extract"
    } else if has("DiskCache") || has("lru_disk_cache") {
        "disk_cache"
    } else {
        return None;
    };
    REGIONS.iter().position(|&r| r == name)
}

/// The kind of a leaf frame.
fn kind_of(frame: &str) -> usize {
    let has = |s: &str| frame.contains(s);
    // `read` and `pread` match only as whole symbol names (with leading underscores and a
    // `_nocancel` end), since `pthread` and `thread_start` also hold "read".
    let symbol = frame.trim_start_matches('_');
    let symbol = symbol
        .strip_suffix("_nocancel")
        .or_else(|| symbol.strip_suffix("$NOCANCEL"))
        .unwrap_or(symbol);
    // zstd spends much of its decode time in its Huffman (`HUF_`) and FSE (`FSE_`) parts.
    let name = if has("ZSTD_") || has("HUF_") || has("FSE_") {
        "decode"
    } else if has("blake3") {
        "check"
    } else if has("memmove") || has("memcpy") {
        "copy"
    } else if matches!(symbol, "read" | "pread" | "readv" | "preadv") {
        "io"
    } else if has("crc32") {
        "crc"
    } else if has("malloc")
        || has("realloc")
        || symbol == "free"
        || has("_free")
        || symbol.starts_with("free_")
    {
        "alloc"
    } else {
        "other"
    };
    KINDS
        .iter()
        .position(|&k| k == name)
        .unwrap_or(KINDS.len() - 1)
}

/// One line of the call graph: the column of its count, the count and the frame name.
fn parse_line(line: &str) -> Option<(usize, u64, &str)> {
    let column = line.find(|c: char| !matches!(c, ' ' | '+' | '!' | ':' | '|'))?;
    let rest = &line[column..];
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if digits == 0 || !rest[digits..].starts_with(' ') {
        return None;
    }
    let count = rest[..digits].parse().ok()?;
    let frame = rest[digits..].trim_start();
    let name = frame.split("  (in ").next().unwrap_or(frame).trim_end();
    Some((column, count, name))
}

struct Node {
    count: u64,
    children: u64,
    region: Option<usize>,
    kind: usize,
    idle: bool,
}

/// Split the "Call graph:" section of a `sample` text file.
pub fn split(text: &str) -> Result<Value> {
    let mut lines = text.lines();
    if !lines.any(|l| l.trim() == "Call graph:") {
        bail!("the sample file has no \"Call graph:\" section");
    }
    let mut nodes: Vec<Node> = Vec::new();
    // The open ancestors: (column, node index).
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for line in lines {
        let trimmed = line.trim_start();
        if END.iter().any(|h| trimmed.starts_with(h)) {
            break;
        }
        let Some((column, count, name)) = parse_line(line) else {
            continue;
        };
        while stack.last().is_some_and(|&(c, _)| c >= column) {
            stack.pop();
        }
        let parent = stack.last().map(|&(_, i)| i);
        if let Some(p) = parent {
            nodes[p].children += count;
        }
        let region = region_of(name).or_else(|| parent.and_then(|p| nodes[p].region));
        nodes.push(Node {
            count,
            children: 0,
            region,
            kind: kind_of(name),
            idle: IDLE.iter().any(|w| name.contains(w)),
        });
        stack.push((column, nodes.len() - 1));
    }

    let other = REGIONS.len() - 1;
    let mut busy = 0u64;
    let mut idle = 0u64;
    let mut per_region = vec![[0u64; KINDS.len()]; REGIONS.len()];
    let mut kinds = [0u64; KINDS.len()];
    for node in &nodes {
        let own = node.count.saturating_sub(node.children);
        if own == 0 {
            continue;
        }
        if node.idle {
            idle += own;
            continue;
        }
        busy += own;
        per_region[node.region.unwrap_or(other)][node.kind] += own;
        kinds[node.kind] += own;
    }

    let kind_map = |counts: &[u64; KINDS.len()]| -> Value {
        let map: Map<String, Value> = KINDS
            .iter()
            .zip(counts)
            .map(|(k, n)| (k.to_string(), json!(n)))
            .collect();
        Value::Object(map)
    };
    let mut regions = Map::new();
    for (name, counts) in REGIONS.iter().zip(&per_region) {
        let samples: u64 = counts.iter().sum();
        let share = if busy == 0 {
            0.0
        } else {
            (samples as f64 / busy as f64 * 1e6).round() / 1e6
        };
        regions.insert(
            name.to_string(),
            json!({ "share": share, "samples": samples, "kinds": kind_map(counts) }),
        );
    }
    Ok(json!({
        "kind": KIND,
        "busy": busy,
        "idle": idle,
        "regions": regions,
        "kinds": kind_map(&kinds),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 100 busy and 70 idle samples in the layout of `sample`, with made-up frames.
    const GRAPH: &str = "\
Analysis of sampling fake (pid 1) every 1 millisecond
Process:         fake [1]

Call graph:
    150 Thread_1   DispatchQueue_1: com.apple.main-thread  (serial)
    + 150 start  (in dyld) + 3457  [0x1]
    +   150 fake::main::h00  (in fake) + 1  [0x2]
    +     50 __psynch_cvwait  (in libsystem_kernel.dylib) + 10  [0x3]
    +     100 fake::worker::h01  (in fake) + 5  [0x4]
    +       40 _$LT$fake_store..Reader$u20$as$u20$fake_api..BlobReader$GT$::read_at::h02  (in fake) + 9  [0x5]
    +       ! 30 ZSTD_decompressDCtx  (in fake) + 1  [0x6]
    +       ! 10 blake3::hash::h03  (in fake) + 1  [0x7]
    +       25 _$LT$fake_store..Writer$u20$as$u20$fake_api..BlobWriter$GT$::write::h04  (in fake) + 1  [0x8]
    +       ! 20 _platform_memmove  (in libsystem_platform.dylib) + 1  [0x9]
    +       ! 5 _malloc_zone_malloc  (in libsystem_malloc.dylib) + 1  [0xa]
    +       15 _$LT$fake_store..Store$u20$as$u20$fake_api..ChunkStore$GT$::sync::h05  (in fake) + 1  [0xb]
    +       ! 15 std::fs::File::sync_all::h06  (in fake) + 1  [0xc]
    +       !   15 fcntl  (in libsystem_kernel.dylib) + 10  [0xd]
    +       10 fake::compiler::generate_hash_key::_$u7b$$u7b$closure$u7d$$u7d$::h07  (in fake) + 1  [0xe]
    +       : 4 __pread_nocancel  (in libsystem_kernel.dylib) + 10  [0xf]
    +       : 6 pthread_mutex_lock  (in libsystem_pthread.dylib) + 10  [0x10]
    +       10 fake::spin::h08  (in fake) + 1  [0x11]
    20 Thread_2
    + 20 thread_start  (in libsystem_pthread.dylib) + 15  [0x12]
    +   20 kevent  (in libsystem_kernel.dylib) + 10  [0x13]

Total number in stack (recursive counted multiple, when >=5):
        5       fake::not_a_node  (in fake) + 1  [0x14]

Sort by top of stack, same collapsed (when >= 5):
        __psynch_cvwait  (in libsystem_kernel.dylib)        50
";

    #[test]
    fn sample_counts_busy_and_idle_samples() {
        let s = split(GRAPH).unwrap();
        assert_eq!(s["kind"], KIND);
        assert_eq!(s["busy"], 100);
        assert_eq!(s["idle"], 70);
    }

    #[test]
    fn sample_splits_busy_samples_into_regions_by_nearest_ancestor() {
        let s = split(GRAPH).unwrap();
        let r = &s["regions"];
        let share = |name: &str| r[name]["share"].as_f64().unwrap();
        assert!((share("store_read") - 0.40).abs() < 1e-9);
        assert!((share("store_write") - 0.25).abs() < 1e-9);
        assert!((share("sync") - 0.15).abs() < 1e-9);
        assert!((share("key") - 0.10).abs() < 1e-9);
        assert!((share("other") - 0.10).abs() < 1e-9);
        assert_eq!(r["store_read"]["samples"], 40);
        assert_eq!(r["index"]["samples"], 0);
        assert_eq!(r["extract"]["samples"], 0);
        assert_eq!(r["disk_cache"]["samples"], 0);
    }

    #[test]
    fn sample_counts_leaf_kinds_per_region() {
        let s = split(GRAPH).unwrap();
        let k = |region: &str, kind: &str| s["regions"][region]["kinds"][kind].as_u64().unwrap();
        assert_eq!(k("store_read", "decode"), 30);
        assert_eq!(k("store_read", "check"), 10);
        assert_eq!(k("store_write", "copy"), 20);
        assert_eq!(k("store_write", "alloc"), 5);
        assert_eq!(k("sync", "other"), 15);
        // `__pread_nocancel` is io; `pthread_mutex_lock` holds "read" but is not io.
        assert_eq!(k("key", "io"), 4);
        assert_eq!(k("key", "other"), 6);
        assert_eq!(s["kinds"]["decode"], 30);
        assert_eq!(s["kinds"]["io"], 4);
    }

    #[test]
    fn sample_self_count_is_the_count_minus_the_children() {
        let text = "Call graph:\n    10 Thread_1\n    + 10 a  (in x)\n    +   7 b  (in x)\n    +   ! 2 blake3_x  (in x)\n";
        let s = split(text).unwrap();
        // a: 10 - 7 = 3, b: 7 - 2 = 5, blake3_x: 2.
        assert_eq!(s["busy"], 10);
        assert_eq!(s["kinds"]["check"], 2);
        assert_eq!(s["kinds"]["other"], 8);
    }

    #[test]
    fn sample_zstd_huffman_and_fse_leaves_are_decode_and_free_is_a_whole_word() {
        let text = "Call graph:\n    10 Thread_1\n    + 10 a  (in x)\n    +   3 HUF_decompress4X1_usingDTable_internal  (in x)\n    +   2 FSE_decompress_wksp  (in x)\n    +   1 _free  (in x)\n    +   1 free_tiny  (in x)\n    +   1 szone_free_definite_size  (in x)\n    +   2 freeze_list  (in x)\n";
        let s = split(text).unwrap();
        assert_eq!(s["kinds"]["decode"], 5);
        assert_eq!(s["kinds"]["alloc"], 3);
        assert_eq!(s["kinds"]["other"], 2);
    }

    #[test]
    fn sample_semaphore_wait_is_idle_and_file_digest_is_key_in_v0_names() {
        // `sample` prints Rust v0 names mangled. The file hashing of a key runs on the tokio
        // blocking pool, so generate_hash_key is not its ancestor; Digest::update_from_file is.
        let text = "Call graph:\n    10 Thread_1\n    + 10 a  (in x)\n    +   4 semaphore_wait_trap  (in libsystem_kernel.dylib) + 10  [0x1]\n    +   6 _RNvMNtCsiHqlOmTX6ou_7sccache4utilNtB2_6Digest16update_from_file  (in sccache) + 1  [0x2]\n    +     5 read  (in libsystem_kernel.dylib) + 10  [0x3]\n";
        let s = split(text).unwrap();
        assert_eq!(s["idle"], 4);
        assert_eq!(s["busy"], 6);
        assert_eq!(s["regions"]["key"]["samples"], 6);
        assert_eq!(s["regions"]["key"]["kinds"]["io"], 5);
    }

    #[test]
    fn sample_fcntl_and_mutex_waits_are_idle_in_every_region() {
        // `File::sync_all` waits in `__fcntl` (F_FULLFSYNC) under the store sync and under the
        // index commit; a thread that waits for a lock sits in `__psynch_mutexwait`.
        let text = "Call graph:\n    20 Thread_1\n    + 20 a  (in x)\n    +   8 _$LT$s..Store$u20$as$u20$api..ChunkStore$GT$::sync::h1  (in x)\n    +   ! 6 __fcntl  (in libsystem_kernel.dylib) + 10  [0x1]\n    +   ! 2 blake3_x  (in x)\n    +   5 _$LT$s..Index$u20$as$u20$api..ActionCache$GT$::put::h2  (in x)\n    +   ! 4 __fcntl  (in libsystem_kernel.dylib) + 10  [0x2]\n    +   ! 1 write  (in libsystem_kernel.dylib) + 10  [0x3]\n    +   7 _pthread_mutex_firstfit_lock_wait  (in libsystem_pthread.dylib) + 1  [0x4]\n    +     7 __psynch_mutexwait  (in libsystem_kernel.dylib) + 10  [0x5]\n";
        let s = split(text).unwrap();
        assert_eq!(s["idle"], 17);
        assert_eq!(s["busy"], 3);
        assert_eq!(s["regions"]["sync"]["samples"], 2);
        assert_eq!(s["regions"]["index"]["samples"], 1);
        assert_eq!(s["regions"]["other"]["samples"], 0);
    }

    #[test]
    fn sample_without_call_graph_is_an_error() {
        assert!(split("no graph here\n").is_err());
    }

    #[test]
    fn sample_output_holds_no_frame_text() {
        let text = split(GRAPH).unwrap().to_string();
        for frame in [
            "fake",
            "Thread",
            "ZSTD",
            "BlobReader",
            "blake3::",
            "kevent",
            "0x",
        ] {
            assert!(!text.contains(frame), "{frame} in {text}");
        }
    }
}
