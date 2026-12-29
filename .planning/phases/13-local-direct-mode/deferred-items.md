# Phase 13: Deferred items

## From plan 13-02

### A project root with a space, a tab, `#` or `$` keeps its path in a stored `.d`

- **Found during:** plan 13-02 (review of the cherry-picked `mangle_depfile`).
- **What:** `mangle_depfile` (fork, `src/compiler/preprocessor_cache.rs`) looks for the tree root as raw bytes. A compiler writes such a root escaped for make in the `.d` (for example `a\ b/`), so the root is not found and the `.d` is stored with the full path of that folder. A direct hit in another folder then writes a `.d` that names the headers of the first folder, and make can miss an edit of a header there.
- **The other way is safe:** a compile whose own root needs escaping gets a miss when the stored `.d` holds the marker (`unmangle_depfile` returns None, kept from upstream).
- **Scope:** direct mode only (a normal hit keeps the `.d` that its own preprocessor run wrote). Direct mode is off by default until phase 16.
- **Fix to make:** in `outputs_to_cache_entry`, when the root needs make escaping, also replace the escaped spellings that GCC and Clang write, or store no `.d` root at all and make such a direct hit a miss in other folders. Add a test with a folder name that has a space. This needs its own issue before phase 16 turns direct mode on.
