# Phase 9: deferred items

- **First start of a new helper copy on macOS (found in 09-04).** After `slicecache setup`
  copies `ccache-storage-slicecache`, macOS checks the new file at its first start. On a loaded
  machine this took 22 s, longer than the 10 s that ccache waits for a helper, so the first
  ccache compile after an install can count `remote_storage_timeout` and miss (the build does
  not fail). A possible fix: setup runs the installed helper once (it exits 2 at once with no
  `CRSH_IPC_ENDPOINT`). Not done in this phase; the tests run the program once before a timed
  step (`common::cpp::warm_up`). **Done later:** setup now runs the new helper once right after
  the copy (`warm` in `setup.rs`, at most 30 s, failures ignored).
  Resolved: (PR #99)
- **Start race of the owner (found in 09-03).** When a server has started but has not yet
  bound its CRSH socket (it opens the store in the background), the helper's own
  `sccache --start-server` fails (exit 2: a server already runs). The helper then answers err
  for its 2 s fault memory. A possible fix: after a failed start, try to connect until the
  deadline when the sccache socket of the store answers.
  Resolved: (PR #100: after a failed start, the helper waits for the owner socket until the request deadline when the sccache socket answers)
- **Status:** resolved
