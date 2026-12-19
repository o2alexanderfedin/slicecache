---
phase: "2"
slug: "local-cache-daemon"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-18"
---

# Phase 2 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Source: 02-CONTEXT.md and the facts in 02-01 to 02-04 (research is off for this phase).

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust built-in test harness (`cargo test`), `tempfile` 3 |
| **Config file** | `rust-toolchain.toml` (1.100.1, exists); `clippy.toml` and `scripts/check-architecture.sh` come in 02-01 T3 |
| **Quick run command** | `cargo test -p slicecache-core --locked` (in memory, virtual clock; from 02-02 on) |
| **Full suite command** | `scripts/check-architecture.sh && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked` |
| **Estimated runtime** | not measured; the first build of the new dependencies took about 30 s in a spike, and each sync on disk costs about 0.1 s |

---

## Sampling Rate

- **After every task commit:** Run the `<automated>` command of the task
- **After every plan wave:** Run the full suite command
- **Before `/gsd-verify-work`:** Full suite green on macOS, and the `rust` CI job green on Linux
- **Max feedback latency:** 60 seconds

---

## Per-Task Verification Map

All cargo commands run from the repo root with `PATH="$HOME/.cargo/bin:$PATH"` first. Only one positional test filter is allowed. A filter that matches nothing exits 0, so "0 passed" counts as a failure.

| Task | Requirement | Behavior | Threat Ref | Test Type | Automated Command | File Exists | Status |
|------|-------------|----------|------------|-----------|-------------------|-------------|--------|
| 02-01 T1 | CORE-02, CORE-03, CORE-04 | put then get through the real daemon, byte-identical (0 B, 1 B, 40 KiB, 3 MiB + 1 B); an unknown key is a miss | T-02-03, T-02-04 | end to end | `cargo test -p slicecache --locked --test daemon put_then_get_is_byte_identical_over_the_socket` | ❌ W0 | ⬜ pending |
| 02-01 T2 | CORE-05 | SIGKILL after a put and during puts; second daemon refused; stale, live and foreign socket path; modes 0600 and 0700; 103-byte limit; disconnect in a put | T-02-01, T-02-02, T-02-05, T-02-06, T-02-07 | process | `cargo test -p slicecache --locked --test daemon` | ❌ W0 | ⬜ pending |
| 02-01 T3 | CORE-01, CORE-02 | no forbidden dependency of the core, no static items, no direct time or environment; measurement tool unchanged | T-02-SC | lint + suite | full suite command | ❌ W0 | ⬜ pending |
| 02-02 T1 | CORE-05, CORE-06 | get rules (late missing or damaged chunk, I/O error, replaced entry), size limit, bounded memory, chunker by namespace, virtual clock | T-02-08, T-02-10, T-02-11 | unit, in memory | `cargo test -p slicecache-core --locked` | ❌ W0 | ⬜ pending |
| 02-02 T2 | CORE-05 | group commit: one sync for a group, no early success, failed sync, failed index commit, old epoch, wait on the clock | T-02-09 | unit, virtual clock | `cargo test -p slicecache-core --locked && cargo test -p slicecache --locked --test daemon` | ❌ W0 | ⬜ pending |
| 02-02 T3 | CORE-02, CORE-06 | peers asked after a local miss, no Transport call without peers, maintenance loop, counters, all eight traits | T-02-12 | unit + suite | full suite command | ❌ W0 | ⬜ pending |
| 02-03 T1 | CORE-03 | store.json, refused folders are not changed, several chunk sizes in one store, same root as the SliceFS writer | T-02-13 | integration | `cargo test -p slicecache-store-slicefs --locked && cargo test -p slicecache --locked --test daemon` | ❌ W0 | ⬜ pending |
| 02-03 T2 | CORE-05, CORE-06 | lease renewal on the virtual clock; reopen after a lost lease and after a failed sync; epochs; a reopen during a flush fails the put; a lasting damage costs one reopen | T-02-15, T-02-16, T-02-17 | integration, virtual clock | `cargo test -p slicecache-store-slicefs --locked` | ❌ W0 | ⬜ pending |
| 02-03 T3 | CORE-05, CORE-06 | lost pack, changed byte, damaged index on the real daemon; the index opens again after a failed commit, a failed read and a full disk; one contract for both implementations of a trait | T-02-14, T-02-16, T-02-21 | process + unit + contract | full suite command | ❌ W0 | ⬜ pending |
| 02-04 T1 | CORE-01 | flag over environment over TOML over default; default store; bad files | T-02-18 | process | `cargo test -p slicecache --locked --test config && cargo test -p slicecache --locked --test daemon` | ❌ W0 | ⬜ pending |
| 02-04 T2 | CORE-07 | stats in text and JSON; totals; zero after a restart | T-02-19, T-02-20 | process + contract | `cargo test -p slicecache --locked --test stats && cargo test --workspace --locked follows_the_contract` | ❌ W0 | ⬜ pending |
| 02-04 T3 | all | README matches the binary; whole suite | T-02-SC | doc gate + suite | full suite command | ❌ W0 | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

There is no separate Wave 0 plan: each task writes its tests first.

- [ ] `crates/slicecache/tests/common/mod.rs`: the `Daemon` harness (02-01 T1). Short temp folders below /tmp, own HOME and XDG folders, no `SLICECACHE_*` from outside, waits for the ready line, kills its child on drop
- [ ] `crates/slicecache-core/src/virtual_clock.rs` and `mem.rs` (02-02 T1): needed by all later timing and fault tests
- [ ] `crates/slicecache-core/src/contract.rs` (02-03 T3): one check for MemStore and SliceStore, one for MemIndex and RedbIndex

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| README commands | CORE-01, CORE-07 | The text has to match what a person sees | Run each command of "Try the local daemon" with `--store` set to a new temp folder (02-04 T3) |

Not covered by a test: power loss. The tests kill the process, not the machine. An entry whose pack is lost in a power failure is a miss (02-03 T3 tests a lost pack).

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 60s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
