#!/usr/bin/env python3
"""lazy-miss.py [SCCACHE [WORK [N]]]: does a miss wait for the disk sync of its put?

The script compiles N small C files (40 by default) one time each through the sccache server
of slicecache, first with SLICECACHE_DURABILITY=immediate and then with lazy. Each compile is a
miss and a put. For each mode it reads the stage records of the server (SLICECACHE_TIMINGS,
Phase 11) and the wall time of each compile.

SCCACHE is the sccache binary of slicecache (default target/debug/sccache). WORK is the work
folder (default $HOME/slicecache-measure/lazy-miss); the script refuses a folder outside
$HOME/slicecache-measure. It removes and makes only WORK/<mode>, and writes WORK/src and
WORK/result.json. HOME, TMPDIR, SCCACHE_DIR and the store of the server are inside WORK.

The sccache binary of slicecache always sets its own SCCACHE_SERVER_UDS (a Unix socket that
the store path names), so the server never uses a TCP port, and never port 4226.

The rule (roadmap success criterion 2 of Phase 12):
  (a) the lazy median put sync_us is below 1000 and below the immediate median;
  (b) the lazy median miss wall time is lower than the immediate one by at least half of the
      immediate median put sync time.
The script exits 0 only when (a) and (b) hold. It writes result.json also when the rule fails.
p95 and the largest values are reported with no rule on them.
"""
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import time

MODES = ("immediate", "lazy")


def die(text):
    print(f"lazy-miss: {text}", file=sys.stderr)
    sys.exit(2)


def p95(values):
    ordered = sorted(values)
    return ordered[max(0, -(-95 * len(ordered) // 100) - 1)]


def summary(values):
    if not values:
        return {"n": 0, "median": None, "p95": None, "max": None}
    return {
        "n": len(values),
        "median": statistics.median(values),
        "p95": p95(values),
        "max": max(values),
    }


def environment(work, mode):
    """Only the listed names. Nothing of the user's sccache, ccache or slicecache settings."""
    base = os.path.join(work, mode)
    empty = os.path.join(work, "empty.toml")
    return {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": os.path.join(base, "home"),
        # As the test harness (tests/common/cpp.rs): no XDG folder of the user.
        "XDG_CACHE_HOME": os.path.join(base, "home", "cache"),
        "XDG_CONFIG_HOME": os.path.join(base, "home", "config"),
        "XDG_DATA_HOME": os.path.join(base, "home", "data"),
        "TMPDIR": os.path.join(base, "tmp"),
        "SCCACHE_DIR": os.path.join(base, "sccache"),
        "SCCACHE_CONF": empty,
        "SCCACHE_IDLE_TIMEOUT": "0",
        "SLICECACHE_STORE": os.path.join(base, "store"),
        "SLICECACHE_CONFIG": empty,
        "SLICECACHE_MDNS": "false",
        "SLICECACHE_DURABILITY": mode,
        "SLICECACHE_TIMINGS": os.path.join(base, "timings.jsonl"),
    }


def server_answers(sccache, env):
    out = subprocess.run(
        [sccache, "--show-stats", "--stats-format=json"],
        env=env,
        capture_output=True,
        text=True,
    )
    # With no server, --show-stats answers with "effective_cache_mode": null and starts none.
    return out.returncode == 0 and re.search(r'"effective_cache_mode":\s*"', out.stdout)


def start_server(sccache, env, log):
    if server_answers(sccache, env):
        die("a server already answers for this store; stop it first")
    server_env = dict(env, SCCACHE_START_SERVER="1", SCCACHE_NO_DAEMON="1")
    server = subprocess.Popen([sccache], env=server_env, stdout=log, stderr=log)
    for _ in range(240):
        if server.poll() is not None:
            die(f"the server exited at its start (code {server.returncode}, see {log.name})")
        if server_answers(sccache, env):
            return server
        time.sleep(0.5)
    server.kill()
    die(f"the server does not start (see {log.name})")


def stop_server(sccache, env, server):
    """--stop-server, then wait for the server process: it ends after its last sync."""
    subprocess.run([sccache, "--stop-server"], env=env, capture_output=True)
    try:
        server.wait(timeout=120)
    except subprocess.TimeoutExpired:
        server.kill()
        server.wait()
        die("the server does not stop in 120 s")


def write_sources(src, count):
    os.makedirs(src, exist_ok=True)
    names = []
    for i in range(count):
        name = f"f{i:03}.c"
        with open(os.path.join(src, name), "w") as f:
            f.write(f"int value_{i}(int x) {{ return x * {i + 3} + {i * 7 + 1}; }}\n")
            f.write(f'const char *name_{i} = "file {i}";\n')
        names.append(name)
    return names


def run_mode(sccache, work, src, names, mode):
    base = os.path.join(work, mode)
    if os.path.exists(base):
        shutil.rmtree(base)
    env = environment(work, mode)
    for name in ("HOME", "TMPDIR", "SCCACHE_DIR"):
        os.makedirs(env[name])
    out = os.path.join(base, "out")
    os.makedirs(out)
    with open(os.path.join(base, "server.log"), "w") as log:
        server = start_server(sccache, env, log)
        walls = []
        try:
            for name in names:
                obj = os.path.join(out, name[:-2] + ".o")
                started = time.perf_counter()
                done = subprocess.run(
                    [sccache, "cc", "-c", name, "-o", obj],
                    cwd=src,
                    env=env,
                    capture_output=True,
                    text=True,
                )
                walls.append((time.perf_counter() - started) * 1000)
                if done.returncode != 0:
                    die(f"{mode}: the compile of {name} failed: {done.stderr.strip()}")
        finally:
            stop_server(sccache, env, server)
    puts = []
    with open(env["SLICECACHE_TIMINGS"]) as f:
        for line in f:
            record = json.loads(line)
            if record.get("op") == "put" and record.get("outcome") == "stored":
                puts.append(record)
    return {
        "puts": len(puts),
        "sync_us": summary([r["sync_us"] for r in puts]),
        "put_total_us": summary([r["total_us"] for r in puts]),
        "wall_ms": summary(walls),
    }


def main():
    home = os.environ.get("HOME") or die("HOME is not set")
    root = os.path.realpath(os.path.join(home, "slicecache-measure"))
    sccache = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/debug/sccache")
    work = sys.argv[2] if len(sys.argv) > 2 else os.path.join(root, "lazy-miss")
    count = int(sys.argv[3]) if len(sys.argv) > 3 else 40
    os.makedirs(root, exist_ok=True)
    work = os.path.realpath(work)
    if os.path.commonpath([root, work]) != root or work == root:
        die(f"the work folder must be inside {root}")
    if not os.access(sccache, os.X_OK):
        die(f"no sccache binary at {sccache}")
    if count < 1:
        die("the number of files must be at least 1")
    os.makedirs(work, exist_ok=True)
    open(os.path.join(work, "empty.toml"), "w").close()
    src = os.path.join(work, "src")
    if os.path.exists(src):
        shutil.rmtree(src)
    names = write_sources(src, count)

    started = time.strftime("%Y-%m-%d %H:%M:%S %Z")
    results = {mode: run_mode(sccache, work, src, names, mode) for mode in MODES}
    imm, lazy = results["immediate"], results["lazy"]
    print(f"start: {started}  files: {count}  binary: {sccache}")
    print(f"{'mode':<10} {'puts':>5} {'sync med us':>12} {'sync p95':>10} {'sync max':>10} "
          f"{'put med us':>11} {'wall med ms':>12} {'wall p95':>9}")
    for mode in MODES:
        r = results[mode]
        s, t, w = r["sync_us"], r["put_total_us"], r["wall_ms"]
        fmt = lambda v, spec: "-" if v is None else format(v, spec)  # noqa: E731
        print(f"{mode:<10} {r['puts']:>5} {fmt(s['median'], '12.0f')} {fmt(s['p95'], '10.0f')} "
              f"{fmt(s['max'], '10.0f')} {fmt(t['median'], '11.0f')} "
              f"{fmt(w['median'], '12.2f')} {fmt(w['p95'], '9.2f')}")

    ok = imm["puts"] > 0 and lazy["puts"] > 0
    rule_a = rule_b = False
    if ok:
        lazy_sync, imm_sync = lazy["sync_us"]["median"], imm["sync_us"]["median"]
        rule_a = lazy_sync < 1000 and lazy_sync < imm_sync
        gain = imm["wall_ms"]["median"] - lazy["wall_ms"]["median"]
        rule_b = gain >= 0.5 * imm_sync / 1000
    print(f"Lazy put sync median us: {lazy['sync_us']['median']}")
    print(f"Immediate put sync median us: {imm['sync_us']['median']}")
    print(f"Lazy miss wall median ms: {lazy['wall_ms']['median']:.2f}")
    print(f"Immediate miss wall median ms: {imm['wall_ms']['median']:.2f}")
    print(f"rule (a) lazy put sync: {'holds' if rule_a else 'fails'}")
    print(f"rule (b) miss wall time: {'holds' if rule_b else 'fails'}")
    with open(os.path.join(work, "result.json"), "w") as f:
        json.dump(
            {"start": started, "files": count, "binary": sccache, "modes": results,
             "rule_a": rule_a, "rule_b": rule_b},
            f,
            indent=2,
        )
    sys.exit(0 if rule_a and rule_b else 1)


if __name__ == "__main__":
    main()
