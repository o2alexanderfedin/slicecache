---
status: complete
---

# Quick task 261221-lto: check bitcode for OUT_DIR, keep recache per checkout

Bring the review fixes of mozilla/sccache#3208 into our fork (`slicecache-linked`):

1. With `-C linker-plugin-lto` (cargo `lto = true`), search the LLVM bitcode for the `OUT_DIR` bit by bit, instead of keying `OUT_DIR` verbatim.
2. With `SCCACHE_RECACHE`, store under the own key when the shared entry keeps another `OUT_DIR`.
3. Drop the dead dep-info filter; shorten the module comment; fix the unit test on Windows.
4. Add the upstream tests (OUT_DIR as data with recache, LTO).
