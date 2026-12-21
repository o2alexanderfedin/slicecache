---
status: complete
---

# Summary 261221-lto

- Measured on probe crates with `-C linker-plugin-lto` and the remap: a crate that keeps the path as data holds it as 8-bit fields at bit offset 3 of its bitcode, not as plain bytes; an `include!`-only crate holds it nowhere, also with `-C debuginfo=2`. cargo gives `-C linker-plugin-lto` to dependencies when `lto = true`.
- The scan now searches 8-bit, 7-bit and VBR6 encodings at the 8 bit offsets for bitcode compiles. `test_rust_cargo_basedirs_out_dir_lto` fails with the bit search off (both crates hit) and passes with it.
- Recache: `test_rust_cargo_basedirs_out_dir_as_data` recaches in B and rebuilds A; it fails without the fix (A misses `dep`).
- Fork commits `68890b74` and a clippy fix in `linked.rs`; upstream PR #3208 has the same change (`a222ad96`, `9cf91fa6`) and replies to the four review comments.
