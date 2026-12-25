"""Turn the JSONL rows of cmake-front.sh into the Markdown tables of the report (phase 8).

    python3 -I scripts/measure/cmake-report.py RUNS.jsonl...

Stdlib only. One section per project and platform: the build table (hits against N, non-cacheable
compiles, disk_bytes/entry_bytes of slicecache, the per-file zstd baseline against disk_bytes, the
disk bytes each series commit added, wall and CPU time, load), then the non-cacheable reasons and
the smoke results. Invalid rows are marked. Rows of two machines (cmake-peer.sh) also get a peer
table: the bytes that came over the network against the entry bytes that came from the peer.
Rows of the ccache arm (kind ccache-helper, phase 9) also get a table of ccache's remote counters.
"""

import json
import sys


def mib(n):
    return "-" if n is None else "{:,.1f}".format(n / 1048576.0)


def ratio(a, b):
    if not a or not b:
        return "-"
    return "{:.3f}".format(float(a) / float(b))


def secs(v):
    return "-" if v is None else "{:.1f}".format(v)


def load_rows(paths):
    rows = []
    for p in paths:
        with open(p) as f:
            for line in f:
                line = line.strip()
                if line:
                    rows.append(json.loads(line))
    return rows


def build_table(rows):
    out = [
        "| Arm | Step | Commit | Rep | N | C/C++ hits | Misses | Not cacheable | Hit rate | "
        "Cache on disk (MiB) | disk/entry | baseline zstd/disk | Disk added (MiB) | Wall (s) | "
        "CPU (s) | of it server (s) | Jobs | Load before, after | Valid |",
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|",
    ]
    for r in rows:
        s = r.get("slicecache") or {}
        b = r.get("baseline") or {}
        nc = (sum((r.get("not_cached") or {}).values())
              if r.get("kind") in ("cache", "ccache", "ccache-helper") else None)
        disk = (s.get("disk_bytes") if r.get("kind") in ("cache", "ccache-helper")
                else r.get("ccache_dir_bytes"))
        lb = r.get("load_before")
        load = "-" if r.get("load") is None else (
            "{:.1f}".format(r["load"]) if lb is None else "{:.1f}, {:.1f}".format(lb, r["load"]))
        if r.get("host_load") is not None:  # an OrbStack machine: the load of the Mac too
            load += " (Mac: {})".format(host_load(r))
        hits = r.get("hits")
        rate = "-" if hits is None or not r["n"] else "{:.1%}".format(float(hits) / r["n"])
        out.append(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} "
            "| {} |".format(
                r.get("arm") or {"cache": "slicecache", "nocache": "none"}.get(r.get("kind"), "?"),
                r["step"],
                r["label"],
                r.get("rep", 1),
                r["n"],
                "-" if hits is None else hits,
                "-" if r.get("misses") is None else r["misses"],
                "-" if nc is None else nc,
                rate,
                mib(disk),
                ratio(s.get("disk_bytes"), s.get("entry_bytes")),
                ratio(b.get("zstd_bytes"), s.get("disk_bytes")),
                mib(r.get("disk_added")),
                secs(r.get("wall")),
                secs(r.get("cpu")),
                secs(r.get("cpu_server")),
                r.get("jobs", "-"),
                load,
                "yes" if r.get("valid") else "**no**: " + "; ".join(r.get("invalid_reasons", [])),
            )
        )
    return out


def store_table(rows):
    out = [
        "| After | Entries | Entry bytes (MiB) | Disk bytes (MiB) | disk/entry | "
        "Baseline files (distinct) | Baseline raw (MiB) | Baseline zstd-1 (MiB) | "
        "baseline zstd/disk | Evicted | Refused |",
        "|---|---|---|---|---|---|---|---|---|---|---|",
    ]
    for r in rows:
        if r.get("kind") != "cache":
            continue
        s = r.get("slicecache") or {}
        b = r.get("baseline") or {}
        out.append(
            "| {} {} #{} | {} | {} | {} | {} | {} ({}) | {} | {} | {} | {} | {} |".format(
                r["step"],
                r["label"],
                r.get("rep", 1),
                s.get("entries", "-"),
                mib(s.get("entry_bytes")),
                mib(s.get("disk_bytes")),
                ratio(s.get("disk_bytes"), s.get("entry_bytes")),
                b.get("files", "-"),
                b.get("distinct", "-"),
                mib(b.get("raw_bytes")),
                mib(b.get("zstd_bytes")),
                ratio(b.get("zstd_bytes"), s.get("disk_bytes")),
                s.get("evicted", "-"),
                s.get("refused", "-"),
            )
        )
    return out


def reasons(rows):
    total = {}
    for r in rows:
        for k, v in (r.get("not_cached") or {}).items():
            total.setdefault(k, {})[r["step"] + " " + r["label"] + " #" + str(r.get("rep", 1))] = v
    if not total:
        return ["No non-cacheable compiles in any row."]
    out = ["| Reason | Count per build |", "|---|---|"]
    for k in sorted(total):
        per = ", ".join("{}: {}".format(b, n) for b, n in sorted(total[k].items()))
        out.append("| `{}` | {} |".format(k, per))
    return out


def folder_split(rows):
    out = []
    for r in rows:
        sp = r.get("folder_split")
        if not sp:
            continue
        if not out:
            out = ["| Build | Misses | Kept per folder (path text) | of them with a path -D value | "
                   "Other misses | Compiles with a path -D value | Freed by rule K |",
                   "|---|---|---|---|---|---|---|"]
        out.append("| {} {} #{} | {} | {} | {} | {} | {} | {} |".format(
            r["step"], r["label"], r.get("rep", 1), sp.get("misses"), sp.get("kept_per_folder"),
            sp.get("kept_with_path_define"), sp.get("other_misses"),
            sp.get("compiles_with_path_define"), sp.get("freed_by_rule_k")))
    return out


def host_load(r):
    hb, h = r.get("host_load_before"), r.get("host_load")
    if h is None:
        return "-"
    return "{:.1f}".format(h) if hb is None else "{:.1f}, {:.1f}".format(hb, h)


def peer_table(rows):
    rows = [r for r in rows if r.get("machine")]
    if not rows:
        return []
    out = ["| Machine | Step | Rep | N | C/C++ hits | Misses | Bytes received (MiB) | "
           "Entry bytes from the peer (MiB) | received/from peer | Bad chunks | Peers | Wall (s) | "
           "CPU (s) | Load of the machine | Load of the Mac before, after | Toolchains equal | Valid |",
           "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"]
    for r in rows:
        kind = r.get("kind")
        recv, served = r.get("bytes_received"), r.get("bytes_served_peers")
        out.append("| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |".format(
            r["machine"], r["step"], r.get("rep", 1), r["n"],
            "-" if r.get("hits") is None else r["hits"],
            "-" if r.get("misses") is None else r["misses"],
            mib(recv) if kind in ("cache", "ccache-helper") else "-",
            mib(served) if kind in ("cache", "ccache-helper") else "-",
            ratio(recv, served), "-" if r.get("bad_chunks") is None else r["bad_chunks"],
            "-" if r.get("peers") is None else r["peers"], secs(r.get("wall")), secs(r.get("cpu")),
            "-" if r.get("load") is None else "{:.1f}".format(r["load"]), host_load(r),
            {True: "yes", False: "**no**"}.get(r.get("toolchain_equal"), "-"),
            "yes" if r.get("valid") else "**no**: " + "; ".join(r.get("invalid_reasons", []))))
    return out


def helper_table(rows):
    """The ccache arm: ccache's remote counters per build (the CPU of the helper is not counted)."""
    rows = [r for r in rows if r.get("kind") == "ccache-helper"]
    if not rows:
        return []
    out = ["| Machine | Step | Rep | N | Remote read hits | Remote read misses | Remote writes | "
           "Remote errors | Remote timeouts | Local writes | Hits (direct, preprocessed) | Misses | "
           "Wall (s) | CPU (s) | of it server (s) | Store on disk (MiB) | Jobs | Load before, after "
           "| Valid |",
           "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"]
    for r in rows:
        s = r.get("slicecache") or {}
        lb, ld = r.get("load_before"), r.get("load")
        load = "-" if ld is None else (
            "{:.1f}".format(ld) if lb is None else "{:.1f}, {:.1f}".format(lb, ld))
        if r.get("host_load") is not None:
            load += " (Mac: {})".format(host_load(r))
        out.append("| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} ({}, {}) | {} | {} | {} "
                   "| {} | {} | {} | {} | {} |".format(
                       r.get("machine") or "-", r["step"], r.get("rep", 1), r["n"],
                       r.get("remote_storage_read_hit"), r.get("remote_storage_read_miss"),
                       r.get("remote_storage_write"), r.get("remote_storage_error"),
                       r.get("remote_storage_timeout"), r.get("local_storage_write"),
                       r.get("hits"), r.get("direct_cache_hit"), r.get("preprocessed_cache_hit"),
                       r.get("misses"), secs(r.get("wall")), secs(r.get("cpu")),
                       secs(r.get("cpu_server")), mib(s.get("disk_bytes")), r.get("jobs", "-"),
                       load,
                       "yes" if r.get("valid") else "**no**: " + "; ".join(
                           r.get("invalid_reasons", []))))
    return out


def smoke(rows):
    base = None
    for r in rows:
        if r["step"] == "nocache" and r.get("smoke"):
            base = set(r["smoke"].get("failed", []))
    out = ["| Build | Tests | Failed | Failed only with the cache |", "|---|---|---|---|"]
    any_row = False
    for r in rows:
        sm = r.get("smoke")
        if not sm:
            continue
        any_row = True
        failed = sm.get("failed", [])
        extra = "-" if base is None or r["step"] == "nocache" else (
            ", ".join(sorted(set(failed) - base)) or "none")
        out.append("| {} {} {} #{} | {} | {} | {} |".format(
            r.get("arm", ""), r["step"], r["label"], r.get("rep", 1), sm.get("total", 0),
            ", ".join(failed) if failed else "none", extra))
    return out if any_row else []


def main(paths):
    rows = load_rows(paths)
    groups = {}
    for r in rows:
        groups.setdefault((r["project"], r["platform"]), []).append(r)
    for (project, platform), rs in sorted(groups.items()):
        first = rs[0]
        print("### {} on {} ({})".format(project, platform, first.get("compiler", "?")))
        print()
        print("slicecache {} ({}), {}.".format(
            first.get("slicecache_version", "?"), first.get("slicecache_sha", "?")[:10],
            first.get("cmake", "?")))
        print()
        print("\n".join(build_table(rs)))
        print()
        if any(r.get("kind") == "cache" for r in rs):
            print("Store after each build (slicecache stores plain entries; the baseline keeps "
                  "each distinct object file once, zstd level 1):")
            print()
            print("\n".join(store_table(rs)))
            print()
        print("Non-cacheable reasons:")
        print()
        print("\n".join(reasons(rs)))
        print()
        fs = folder_split(rs)
        if fs:
            print("Misses of the second folder (from the debug log of its server):")
            print()
            print("\n".join(fs))
            print()
        ht = helper_table(rs)
        if ht:
            print("ccache with slicecache as its remote storage (ccache's counters; in direct "
                  "mode ccache reads or writes two remote entries for each compile, the manifest "
                  "and the result):")
            print()
            print("\n".join(ht))
            print()
        pt = peer_table(rs)
        if pt:
            print("Two machines (bytes over the network; the load of the Mac, whose processor the "
                  "machines share):")
            print()
            print("\n".join(pt))
            print()
        sm = smoke(rs)
        if sm:
            print("Smoke test (the build's own tests):")
            print()
            print("\n".join(sm))
            print()


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit("usage: cmake-report.py RUNS.jsonl...")
    main(sys.argv[1:])
