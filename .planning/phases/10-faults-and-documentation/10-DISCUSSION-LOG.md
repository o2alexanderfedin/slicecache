# Phase 10: Faults and Documentation - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-22
**Phase:** 10-faults-and-documentation
**Areas discussed:** Split and order, Meaning of the faults, Proof in a fault test, Slow injection, sccache time limits, Hung server, ccache matrix, Missing helper, Test files, Tests first, Docs shape, Docs content, Privacy
**Mode:** discuss in auto mode (no owner in the loop). Each gray area got the recommended option, written down as "accepted by default 2026-12-22, owner may override". Hard-to-reverse items go to the orchestrator as owner questions.

Owner decisions already made and not asked again: debug paths relative and shared; project root as basedir; `SLICECACHE_PROJECT_ROOT`; a user `SCCACHE_BASEDIRS` switches the path rule off; setup edits the shell profile; the order 6+7, 0.4.0, 8, 10 (sccache part), 9, 10 (ccache part); CUDA deferred; no HTTP; traits and DI, no globals.

---

## Split and order

| Option | Description | Selected |
|--------|-------------|----------|
| sccache faults and launcher docs now, in parallel; ccache faults and ccache docs after Phase 9 | Follows the owner's order; two plans can run at once | ✓ (accepted by default) |
| One plan set after Phase 9 | Waits for Phase 9; the sccache users wait for the docs | |
| Four plans (ccache docs apart from ccache faults) | One more agent; the docs need the test results anyway | |

**Notes:** Phase 9 has no plan files, so the ccache plan uses a precondition on a Phase 9 artifact, not `depends_on`.

---

## Meaning of the faults

| Option | Description | Selected |
|--------|-------------|----------|
| Stopped = no process answers; slow = a live process answers late; full = the size limit refuses a put | Each case can be made in a test with no product hook | ✓ (accepted by default) |
| Stopped also = a paused sccache server | The sccache client has no deadline; this needs a fork change in client code | |
| Full = a real full disk | Needs a small volume; root on Linux | |

---

## Proof in a fault test

| Option | Description | Selected |
|--------|-------------|----------|
| Exit 0 + byte-equal object + a visible sign of the fault + a time limit for slow | A green test cannot pass when the fault did not fire | ✓ (accepted by default) |
| Exit 0 only | A test can pass with no fault at all | |
| Exit 0 + the linked program runs | Weaker than byte-equal for objects; used only for option P | |

---

## Slow injection

| Option | Description | Selected |
|--------|-------------|----------|
| Held store lock, `SIGSTOP` of a real peer or owner, a sleeping compiler wrapper, paused-clock unit tests | No test code in the product | ✓ (accepted by default) |
| A fault variable in the product (`SLICECACHE_TEST_DELAY`) | A public knob that users can set by mistake | |
| An injected slow `Cache` decorator built into the binary behind a feature | The integration tests use the release-like binary; a feature build doubles the build | |

---

## sccache time limits

| Option | Description | Selected |
|--------|-------------|----------|
| Keep `PATIENCE` 5 s, `FIND_WAIT` 1 s, `COPY_WAIT` 30 s, `PUT_LIMIT` 60 s, fork read timeout 60 s | sccache has no 10 s limit; a large peer copy can need 30 s | ✓ (accepted by default) |
| Add a get deadline of about 5 s in `LateCache` | Cuts large copies from a slow peer | |
| Set `SCCACHE_CACHE_READ_TIMEOUT_SECS` lower in `SWITCHED_ON` | Same cost; changes a value that users of stock sccache know | |

---

## Hung server

| Option | Description | Selected |
|--------|-------------|----------|
| Out of CFLT-01; a documented limit; deadline deferred | Stock sccache behaves the same; a deadline would cut long compiles | ✓ (accepted by default) |
| A client deadline for the first answer of the server | Fork change in upstream client code; covers only part of the hang | |

---

## ccache matrix

| Option | Description | Selected |
|--------|-------------|----------|
| Add what Phase 9 does not test: paused owner during `put`, full store, owner and helper killed during a build, owner cannot start; check `remote_storage_timeout` = 0 | No duplicate tests; criterion 2 is a counter and a clock | ✓ (accepted by default) |
| Repeat the full matrix in Phase 10 | Duplicates Phase 9 tests | |

---

## Missing helper

| Option | Description | Selected |
|--------|-------------|----------|
| A documented limit; a test that a new shell after the helper is gone builds with plain ccache | The helper form (C9-01) cannot make it a miss | ✓ (accepted by default; owner question) |
| Switch to the `crsh:` URL | Nothing starts the store owner for ccache-only users | |

---

## Test files

| Option | Description | Selected |
|--------|-------------|----------|
| New `tests/cpp_faults.rs` and `tests/ccache_faults.rs`, shared helpers in `tests/common/cpp.rs` | The two plans do not share a test file; `tests/cpp.rs` (982 lines) stays as it is | ✓ (accepted by default) |
| Add to `tests/cpp.rs` | One big file; plan overlap | |

---

## Tests first

| Option | Description | Selected |
|--------|-------------|----------|
| Write and run each test at HEAD first; record red or green; fix only reds, never weaken a test; a fork change stops the plan | Many faults may already work (the Rust fault tests pass); this says so | ✓ (accepted by default) |
| Claim each test is red first | Not true for behavior that exists | |

---

## Docs shape

| Option | Description | Selected |
|--------|-------------|----------|
| New `docs/cpp.md` + short README part, links to the guide and the measurements | README is long; one page for C and C++ | ✓ (accepted by default) |
| All in README | README gets too long to read | |
| Two pages (launcher and ccache) | The limits and faults are the same for both | |

---

## Docs content

| Option | Description | Selected |
|--------|-------------|----------|
| The list of D-12 and D-13, including all items that Phases 6 and 7 gave to Phase 10 | Every promise of earlier phases is kept | ✓ (accepted by default) |
| Only what the roadmap names | Drops the compiler floor, CMake 3.17, the copied CMake cache | |

---

## Privacy

| Option | Description | Selected |
|--------|-------------|----------|
| No new data of the owner's private project in the docs | Same rule as Phases 8 and 8.1 | ✓ (accepted by default) |

---

## Claude's Discretion

- Names of tests, helpers and the wrapper; the number of sources; time margins.
- Section order and words of `docs/cpp.md`.
- Debugger commands only if a run shows they work.

## Deferred Ideas

- Client deadline for a hung server.
- A real full-disk test.
- IDE settings through `launchctl` or CMake presets; ccache settings in `ccache.conf`.
- The `crsh:` URL form.
- A compiler version check.
