---
status: complete
---

# Quick task 20261224: README tables from the apples-to-apples matrix

## Result

- "Results at a glance" has three tables (Rust SliceFS v2.8.2, C SQLite 3.51.1, C++ abseil 0421b82). Each cell gives hits, wall time and CPU time; the peer cell of plain sccache and plain ccache says "needs a cache server".
- The bullets below the tables also say where the plain tools win: on a C/C++ hit they use about half the CPU of slicecache, and on the cold abseil build less CPU.
- The private-project numbers, the plain sccache second-clone figure and the abseil one-build disk figure are now in "Measured facts". The older Rust numbers were there already.
- No build or measurement ran in this task.

## Pull requests

- Rust matrix: https://github.com/o2alexanderfedin/slicecache/pull/86
- C and C++ matrix: https://github.com/o2alexanderfedin/slicecache/pull/87
- This README change: https://github.com/o2alexanderfedin/slicecache/pull/88
