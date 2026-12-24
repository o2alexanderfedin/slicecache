---
status: complete
---

# Quick task 20261224: README tables from the apples-to-apples matrix

Goal: the "Results at a glance" section of README.md shows only numbers of one run per setup, same Mac, same limits, back to back.

1. Replace the old mixed tables with three tables: Rust (SliceFS), C (SQLite), C++ (abseil). Rows: the setups. Columns: cold, warm, other folder, peer, disk.
2. Source: `docs/measurements/matrix/rust.md` and `docs/measurements/matrix/c-cpp.md`.
3. Above the tables: the conditions and the setup of each tool, with links. Below: 3 to 5 plain bullets, also where a plain tool wins.
4. Move the old numbers that were only in that section (private project, plain sccache second clone, abseil one-build disk) to "Measured facts".
