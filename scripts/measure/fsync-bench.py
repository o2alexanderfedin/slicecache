#!/usr/bin/env python3
"""fsync-bench.py DIR [N] | --self-check: the time of the syncs in one group commit of slicecache.

The script repeats the sync steps of one SliceFS pack write and of one redb-like commit:

- One SliceFS pack write: write a file, sync it, rename it, sync the folder, rename it again
  (the last rename is not synced, as in SliceFS).
- One redb-like commit: two page writes, each followed by a data sync. This is an estimate of
  one redb commit (assumption A4 of the Phase 12 research).

The script uses the sync call of the Rust code on each OS:

- macOS: every sync is fcntl(F_FULLFSYNC). Rust File::sync_all and File::sync_data use
  F_FULLFSYNC on Apple systems. A plain fsync on macOS does not flush the drive cache, so it
  gives numbers that are too small.
- Linux: fsync for files and folders, fdatasync for the redb-like commit (Rust sync_data).

DIR must be on the disk of the store. The script writes and removes only x.part, x.new, x.pack
and x.db inside DIR. N is the number of counted runs, 40 by default. The first 3 runs are not
counted. The last line is "group median ms: <value>", where the group is one pack write of
64 KiB plus one redb-like commit.

--self-check does no disk write and times nothing. It checks the median and percentile code on
fixed numbers, prints the sync call of this OS and the load lines, and ends with "self-check ok".
"""
import fcntl
import os
import shutil
import statistics
import subprocess
import sys
import time

MACOS = sys.platform == "darwin"
NAMES = ("x.part", "x.new", "x.pack", "x.db")
WARMUP = 3


def file_sync(fd):
    """Sync data and metadata of a file or a folder (Rust sync_all)."""
    if MACOS:
        fcntl.fcntl(fd, fcntl.F_FULLFSYNC)
    else:
        os.fsync(fd)


def data_sync(fd):
    """Sync the data of a file (Rust sync_data)."""
    if MACOS:
        fcntl.fcntl(fd, fcntl.F_FULLFSYNC)
    else:
        os.fdatasync(fd)


def sync_call_name():
    return "F_FULLFSYNC" if MACOS else "fsync/fdatasync"


def millis(call):
    start = time.perf_counter()
    call()
    return (time.perf_counter() - start) * 1000.0


def folder_sync(path):
    fd = os.open(path, os.O_RDONLY)
    try:
        file_sync(fd)
    finally:
        os.close(fd)


def pack_write(folder, data):
    part, new, last = (os.path.join(folder, name) for name in ("x.part", "x.new", "x.pack"))
    fd = os.open(part, os.O_CREAT | os.O_WRONLY | os.O_TRUNC, 0o600)
    try:
        os.write(fd, data)
        file_sync(fd)
    finally:
        os.close(fd)
    os.rename(part, new)
    folder_sync(folder)
    os.rename(new, last)  # not synced, as in SliceFS


def commit_like(fd, offset, page):
    os.pwrite(fd, page, offset)
    data_sync(fd)
    os.pwrite(fd, page, 0)
    data_sync(fd)


def stats(times):
    """Return (median, p95, min, max) of a list of numbers."""
    times = sorted(times)
    p95 = times[min(len(times) - 1, int(len(times) * 0.95))]
    return statistics.median(times), p95, times[0], times[-1]


def row(label, times):
    median, p95, low, high = stats(times)
    print(f"{label:<28} median {median:8.2f}  p95 {p95:8.2f}  "
          f"min {low:8.2f}  max {high:8.2f}  (ms, n={len(times)})")


def process_count():
    if os.path.isdir("/proc") and not MACOS:
        return sum(1 for name in os.listdir("/proc") if name.isdigit())
    shown = subprocess.run(["ps", "-A", "-o", "pid="], capture_output=True, text=True)
    return sum(1 for line in shown.stdout.splitlines() if line.strip())


def print_load():
    one, five, fifteen = os.getloadavg()
    print(f"load avg: {one:.2f} {five:.2f} {fifteen:.2f}")
    print(f"processes: {process_count()}")


def run_tool(args):
    """Return the output of a tool, or an empty string when the tool is missing or fails."""
    try:
        shown = subprocess.run(args, capture_output=True, text=True)
    except OSError:
        return ""
    return shown.stdout.strip()


def print_file_system(folder):
    if shutil.which("findmnt"):
        shown = run_tool(["findmnt", "-T", folder, "-o", "TARGET,SOURCE,FSTYPE,OPTIONS"])
        print("file system:")
        print(shown or "findmnt gave nothing")
        return
    shown = run_tool(["df", "-P", folder])
    print("file system (df -P):")
    print(shown or "df gave nothing")
    lines = shown.splitlines()
    device = lines[-1].split()[0] if len(lines) > 1 else ""
    mounts = run_tool(["mount"]).splitlines()
    match = [line for line in mounts if device and line.startswith(device + " ")]
    print("mount: " + (match[0] if match else "no matching line"))


def self_check():
    median, p95, low, high = stats([5.0, 1.0, 3.0, 2.0, 4.0])
    assert (median, p95, low, high) == (3.0, 5.0, 1.0, 5.0), (median, p95, low, high)
    median, p95, low, high = stats([float(n) for n in range(1, 41)])
    assert (median, p95, low, high) == (20.5, 39.0, 1.0, 40.0), (median, p95, low, high)
    print(f"sync call: {sync_call_name()}")
    print_load()
    print("self-check ok")


def main():
    if len(sys.argv) == 2 and sys.argv[1] == "--self-check":
        self_check()
        return
    if len(sys.argv) not in (2, 3) or sys.argv[1].startswith("-"):
        print(__doc__.strip().splitlines()[0], file=sys.stderr)
        sys.exit(2)
    folder = sys.argv[1]
    runs = int(sys.argv[2]) if len(sys.argv) > 2 else 40
    os.makedirs(folder, exist_ok=True)
    print("start:", time.strftime("%Y-%m-%d %H:%M:%S %Z"))
    print("kernel:", os.uname().release)
    print("platform:", sys.platform)
    print("sync call:", sync_call_name())
    print("runs:", runs, f"(plus {WARMUP} not counted)")
    print("folder:", folder)
    print_file_system(folder)
    print_load()
    small, large = os.urandom(64 * 1024), os.urandom(1 << 20)
    page = os.urandom(4096)
    db_path = os.path.join(folder, "x.db")
    db = os.open(db_path, os.O_CREAT | os.O_RDWR, 0o600)
    os.ftruncate(db, 8 << 20)
    group = "group (pack 64 KiB + redb)"
    results = {"pack 64 KiB": [], "pack 1 MiB": [], "redb-like commit": [], group: []}
    try:
        for i in range(runs + WARMUP):
            a = millis(lambda: pack_write(folder, small))
            os.unlink(os.path.join(folder, "x.pack"))
            b = millis(lambda: pack_write(folder, large))
            os.unlink(os.path.join(folder, "x.pack"))
            c = millis(lambda: commit_like(db, (i % 1000) * 4096 + 4096, page))
            if i >= WARMUP:
                results["pack 64 KiB"].append(a)
                results["pack 1 MiB"].append(b)
                results["redb-like commit"].append(c)
                results[group].append(a + c)
    finally:
        os.close(db)
        for name in NAMES:
            try:
                os.unlink(os.path.join(folder, name))
            except FileNotFoundError:
                pass
    for label, times in results.items():
        row(label, times)
    print("end:", time.strftime("%Y-%m-%d %H:%M:%S %Z"))
    print_load()
    print(f"group median ms: {statistics.median(results[group]):.2f}")


if __name__ == "__main__":
    main()
