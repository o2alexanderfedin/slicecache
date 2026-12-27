//! Split the call graph of a macOS `sample` file into regions (store read, store write, sync,
//! index, key, extract, disk cache) and leaf kinds (decode, check, copy, io, crc, alloc).
//!
//! These are shares of a sampling profile, not timed stages. The output holds only the fixed
//! region and kind names and counts: no frame text.

use anyhow::Result;
use serde_json::Value;

/// The kind of every split, so that a report says these are sampled shares.
pub const KIND: &str = "sampled shares";

/// Split the "Call graph:" section of a `sample` text file.
pub fn split(_text: &str) -> Result<Value> {
    todo!()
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
