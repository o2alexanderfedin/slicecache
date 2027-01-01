#!/usr/bin/env bash
# Shared guards for the Phase 1 measurement scripts (fill-sccache.sh, determinism.sh).
# Sourced, never run. It defines functions only. Compatible with macOS bash 3.2 and BSD tools.
# It also works when it is sourced by hand from zsh: no code here depends on word splitting of
# an unquoted parameter, and the folder of this file comes from BASH_SOURCE or, in zsh, from $0.
#
# Safety rules enforced here (threat model T-01-06 to T-01-10 of plan 01-02):
#   - no sccache server ever uses the aged cache as its directory
#   - the default sccache port 4226 is never started, checked or stopped
#   - rm -rf runs only on strict descendants of the data root
#   - the data root is never "/", $HOME, inside the repo, or inside the aged cache

AGED_CACHE="${HOME}/Library/Caches/Mozilla.sccache"
DEFAULT_SCCACHE_PORT=4226
EXPECTED_CACHE_SIZE=53687091200
SERVER_UP=0
# The file of lib.sh, read while it is sourced (bash: BASH_SOURCE; zsh: $0 of the sourced file).
MEASURE_LIB_FILE="${BASH_SOURCE[0]:-$0}"

die() {
  echo "ERROR: $*" >&2
  exit 1
}

# Physical absolute path of an existing directory.
phys() {
  (cd "$1" 2>/dev/null && pwd -P)
}

# Physical absolute path of any path, even when it does not exist yet: the nearest
# existing ancestor is resolved with pwd -P and the missing tail is appended as written.
phys_any() {
  local p="$1" tail="" base parent
  case "$p" in
    /*) ;;
    *) p="$(pwd -P)/$p" ;;
  esac
  while [ ! -d "$p" ]; do
    base="$(basename "$p")"
    parent="$(dirname "$p")"
    case "$base" in
      "" | "." | "..") die "refusing a path with a '.' or '..' tail: $1" ;;
    esac
    tail="/$base$tail"
    p="$parent"
    [ "$p" = "/" ] && break
  done
  p="$(phys "$p")" || die "cannot resolve $1"
  if [ "$p" = "/" ]; then
    printf '%s\n' "${tail:-/}"
  else
    printf '%s%s\n' "$p" "$tail"
  fi
}

# path_within CHILD PARENT: success when CHILD equals PARENT or lies inside it.
path_within() {
  case "$1" in
    "$2" | "$2"/*) return 0 ;;
  esac
  return 1
}

# True when the (resolved) path equals or lies inside the aged cache.
in_aged_cache() {
  local p aged
  p="$(phys_any "$1")" || die "cannot resolve $1"
  aged="$(phys_any "$AGED_CACHE")" || die "cannot resolve the aged cache path"
  [ -n "$p" ] && [ -n "$aged" ] || die "empty resolved path"
  path_within "$p" "$aged" || path_within "$p" "$AGED_CACHE"
}

# Print the data root. Created when missing, after all refusal checks passed.
# SLICECACHE_MEASURE_ROOT is for these scripts only, not a setting of slicecache: its --help does
# not show it.
measure_root() {
  local root repo home
  root="${SLICECACHE_MEASURE_ROOT:-$HOME/slicecache-measure}"
  [ -n "$root" ] || die "empty data root"
  root="$(phys_any "$root")" || die "cannot resolve the data root"
  [ -n "$root" ] || die "empty resolved data root"
  home="$(phys "$HOME")" || die "cannot resolve HOME"
  [ "$root" != "/" ] || die "data root must not be /"
  [ "$root" != "$home" ] || die "data root must not be HOME"
  repo="$(cd "$(dirname "$MEASURE_LIB_FILE")" && git rev-parse --show-toplevel 2>/dev/null || true)"
  if [ -n "$repo" ]; then
    repo="$(phys "$repo")" || die "cannot resolve the repo root"
    if path_within "$root" "$repo"; then
      die "data root $root lies inside the repo $repo"
    fi
  fi
  if in_aged_cache "$root"; then
    die "data root $root equals or lies inside the aged cache"
  fi
  mkdir -p "$root" || die "cannot create the data root $root"
  printf '%s\n' "$root"
}

# Pin the toolchain and check it: rustc 1.100.1 and sccache 0.20.x (RESEARCH Pitfall 1).
require_toolchain() {
  export PATH="$HOME/.cargo/bin:$PATH"
  export RUSTUP_TOOLCHAIN=1.100.1
  local r s
  r="$(rustc -V 2>&1)" || die "rustc not usable: $r"
  case "$r" in
    "rustc 1.100.1 "*) ;;
    *) die "wrong toolchain: '$r' (need rustc 1.100.1)" ;;
  esac
  s="$(sccache --version 2>&1)" || die "sccache not usable: $s"
  case "$s" in
    "sccache 0.20."*) ;;
    *) die "wrong sccache: '$s' (need sccache 0.20.x)" ;;
  esac
}

# Die when DIR equals or lies inside the aged cache.
refuse_aged_dir() {
  if in_aged_cache "$1"; then
    die "$1 equals or lies inside the aged cache; it is read-only input and never an SCCACHE_DIR"
  fi
}

# Remove PATH only when it is a strict descendant of the data root. Absent is fine.
safe_rm_under_root() {
  local p="$1" root target
  [ -n "$p" ] || die "safe_rm_under_root: empty path"
  [ -e "$p" ] || [ -L "$p" ] || return 0
  root="$(measure_root)" || die "cannot resolve the data root"
  target="$(phys_any "$p")" || die "cannot resolve $p"
  [ -n "$root" ] && [ -n "$target" ] || die "safe_rm_under_root: empty root or target"
  case "$target" in
    "$root"/*) ;;
    *) die "refusing to delete $target: not a strict descendant of the data root $root" ;;
  esac
  if in_aged_cache "$target"; then
    die "refusing to delete $target: inside the aged cache"
  fi
  rm -rf -- "${target:?}"
}

# Stop the server on SCCACHE_SERVER_PORT; "not running" is fine. Never port 4226.
server_stop() {
  [ -n "${SCCACHE_SERVER_PORT:-}" ] || die "server_stop: SCCACHE_SERVER_PORT is not set"
  [ "$SCCACHE_SERVER_PORT" != "$DEFAULT_SCCACHE_PORT" ] || die "server_stop: refusing the default port $DEFAULT_SCCACHE_PORT"
  sccache --stop-server >/dev/null 2>&1 || true
  SERVER_UP=0
}

# Print "<cache_location>|<max_cache_size>" from the server on SCCACHE_SERVER_PORT.
server_info() {
  sccache --show-stats --stats-format json 2>/dev/null | jq -r '"\(.cache_location)|\(.max_cache_size)"'
}

# Silent check: success when the running server uses DIR and the 50G limit.
server_location_ok() {
  local dir info loc size
  dir="$(phys "$1")" || return 1
  info="$(server_info)" || return 1
  loc="${info%|*}"
  size="${info##*|}"
  case "$loc" in
    *"\"$dir\""*) ;;   # sccache prints: Local disk: "<dir>"; the quotes stop a prefix match
    *) return 1 ;;
  esac
  [ "$size" = "$EXPECTED_CACHE_SIZE" ]
}

# Die unless the running server writes to DIR (Pitfall 3: the server fixes its settings at start).
server_check() {
  local dir info
  dir="$(phys "$1")" || die "server_check: $1 does not exist"
  info="$(server_info)" || die "server_check: cannot read server stats on port ${SCCACHE_SERVER_PORT:-?}"
  echo "server check: port ${SCCACHE_SERVER_PORT:-?} cache_location='${info%|*}' max_cache_size=${info##*|}"
  server_location_ok "$dir" || die "server on port ${SCCACHE_SERVER_PORT:-?} does not use $dir with a 50G limit"
}

# Start a dedicated server on PORT with cache directory DIR and export the build environment.
server_start() {
  local port="${1:-}" dir="${2:-}"
  [ -n "$port" ] || die "server_start: empty port"
  [ "$port" != "$DEFAULT_SCCACHE_PORT" ] || die "server_start: refusing the default port $DEFAULT_SCCACHE_PORT"
  [ -n "$dir" ] || die "server_start: empty directory"
  refuse_aged_dir "$dir"
  mkdir -p "$dir"
  dir="$(phys "$dir")"
  export SCCACHE_SERVER_PORT="$port"
  export SCCACHE_DIR="$dir"
  export SCCACHE_CACHE_SIZE=50G
  export SCCACHE_IDLE_TIMEOUT=0
  export RUSTC_WRAPPER=sccache
  export CARGO_INCREMENTAL=0
  # A server left by a killed run may hold another directory: stop it, then start ours.
  sccache --stop-server >/dev/null 2>&1 || true
  sccache --start-server >/dev/null 2>&1 || die "could not start the sccache server on port $port"
  SERVER_UP=1
  server_check "$dir"
}

# One JSON object {files, apparent_bytes, allocated_bytes, du_k} over regular files except CACHEDIR.TAG.
plain_size() {
  local dir="$1" du_k
  if [ ! -d "$dir" ]; then
    printf '{"files":0,"apparent_bytes":0,"allocated_bytes":0,"du_k":0}\n'
    return 0
  fi
  du_k="$(du -sk "$dir" | awk '{print $1}')"
  find "$dir" -type f ! -name CACHEDIR.TAG -exec stat -f '%z %b' {} + 2>/dev/null |
    awk -v duk="$du_k" '
      { n++; a += $1; b += $2 }
      END { printf "{\"files\":%d,\"apparent_bytes\":%.0f,\"allocated_bytes\":%.0f,\"du_k\":%d}\n", n, a, b * 512, duk }'
}

# Replace a leading $HOME with ~.
display_path() {
  case "$1" in
    "$HOME") printf '~\n' ;;
    "$HOME"/*) printf '~%s\n' "${1#"$HOME"}" ;;
    *) printf '%s\n' "$1" ;;
  esac
}

# Replace every occurrence of the $HOME value in FILE with ~ (published files must not carry home paths).
scrub_home() {
  HOME_V="$HOME" perl -pi -e 's/\Q$ENV{HOME_V}\E/~/g' "$1"
}

now_iso() {
  date -u +"%Y-%m-%dT%H:%M:%SZ"
}

load_avg() {
  if [ -r /proc/loadavg ]; then # Linux
    awk '{print $1, $2, $3}' /proc/loadavg
  else
    sysctl -n vm.loadavg | tr -d '{}' | awk '{$1=$1; print}'
  fi
}

# ---------------------------------------------------------------------------
# Row validity and the measurement gate (plan 11-04, docs/measurements/profile.md).
# Settings (environment, with defaults):
#   LOAD_START          (24)    a build starts at this 1-minute load or less, or after the wait
#   GATE_WAIT_MIN       (30)    the gate waits at most this many minutes for the load to fall
#   MEASURE_NO_LOAD_WAIT (0)    1: never wait for the load (as --no-wait); the owner's decision of
#                               2026-12-27 for a machine that is always busy (profile.md, "The gate")
#   LOAD_PAIR_MAX       (8)     the mean loads of the two arms of a pair may differ by this much
#   MEASURE_QUIET_HOURS (00-06) local hours with no measurement build; "none" turns it off
# Test inputs (only for test-lib.sh): GATE_PS_FILE, GATE_SELF_PID, GATE_NOW_HM, GATE_LOAD.

# load_rule JOBS NICE MEAN_LOAD [OTHER_ARM_MEAN_LOAD]
# Returns 0 and prints nothing when the row is valid. Else prints one reason per line and returns 1.
# MEAN_LOAD is the mean of the 1-minute load before and after the build of the row.
load_rule() {
  if [ $# -lt 3 ]; then
    echo "usage: load_rule JOBS NICE MEAN_LOAD [OTHER_ARM_MEAN_LOAD]" >&2
    return 2
  fi
  local pair=0 other=""
  if [ $# -ge 4 ]; then
    pair=1
    other="$4"
  fi
  awk -v jobs="$1" -v nice="$2" -v mean="$3" -v pair="$pair" -v other="$other" \
    -v max="${LOAD_PAIR_MAX:-8}" '
    function num(s) { return s ~ /^-?[0-9]+(\.[0-9]+)?$/ }
    BEGIN {
      bad = 0
      if (!num(jobs) || jobs + 0 > 8) { print "jobs above 8"; bad = 1 }
      else if (jobs + 0 > 4 && (!num(nice) || nice + 0 < 15)) { print "jobs above 4 without nice 15"; bad = 1 }
      if (!num(mean) || (pair && !num(other))) { print "no load value"; bad = 1 }
      else if (pair) {
        d = mean - other
        if (d < 0) d = -d
        d = sprintf("%.3f", d) + 0
        if (d > max + 0) { printf "mean load differs from the other arm by %g (more than %g)\n", d, max; bad = 1 }
      }
      exit bad
    }'
}

# The pids of other measurement processes, one line "pid command" each, from a file in
# "ps -axo pid=,ppid=,command=" format. The own run is the top-most process of the ppid chain of
# SELF (SELF included) whose command is a measurement script, and all its descendants; when no
# process of the chain matches, the own run is SELF and its descendants.
_gate_others() {
  awk -v self="$2" '
    function is_meas(c) {
      if (c ~ /scripts\/measure\// && (c ~ /\.sh/ || c ~ /\.py/)) return 1
      if (c ~ /cmake-front\.sh|rust-matrix\.sh|run-matrix\.sh|cmake-peer\.sh|night2\/drive\.sh/) return 1
      return 0
    }
    {
      pid = $1; ppid = $2
      cmd = $0
      sub(/^[ \t]*[0-9]+[ \t]+[0-9]+[ \t]*/, "", cmd)
      n++; P[n] = pid; PP[pid] = ppid; C[pid] = cmd
    }
    END {
      root = self
      p = self; steps = 0
      while (p != "" && (p in PP) && steps < 10000) {
        if (is_meas(C[p])) root = p
        if (PP[p] == p) break
        p = PP[p]; steps++
      }
      for (i = 1; i <= n; i++) {
        q = P[i]
        if (!is_meas(C[q])) continue
        own = 0; steps = 0
        while (q != "" && steps < 10000) {
          if (q == root) { own = 1; break }
          if (!(q in PP) || PP[q] == q) break
          q = PP[q]; steps++
        }
        if (!own) print P[i] " " C[P[i]]
      }
    }' "$1"
}

# Check 1 of measure_gate. Prints the reason and returns 1 when another measurement runs.
_gate_check_others() {
  local psf="${GATE_PS_FILE:-}" tmp="" others
  if [ -z "$psf" ]; then
    tmp="$(mktemp "${TMPDIR:-/tmp}/gate-ps.XXXXXX")" || { echo "gate: cannot create a temp file"; return 1; }
    # A plain redirect, not a command substitution: a subshell has the same command line
    # as the script and would match. -ww: do not cut long command lines at the terminal width.
    if ! ps -axww -o pid=,ppid=,command= >"$tmp"; then
      rm -f "${tmp:?}"
      echo "gate refused: cannot read the process list"
      return 1
    fi
    psf="$tmp"
  fi
  if [ ! -s "$psf" ]; then
    [ -n "$tmp" ] && rm -f "${tmp:?}"
    echo "gate refused: the process list is empty"
    return 1
  fi
  others="$(_gate_others "$psf" "${GATE_SELF_PID:-$$}")"
  [ -n "$tmp" ] && rm -f "${tmp:?}"
  if [ -n "$others" ]; then
    echo "gate refused: another measurement runs:"
    printf '%s\n' "$others" | sed 's/^/  pid /'
    return 1
  fi
  return 0
}

_gate_load() {
  if [ -n "${GATE_LOAD:-}" ]; then
    printf '%s\n' "$GATE_LOAD"
  else
    load_avg | awk '{print $1}'
  fi
}

# _gate_above LOAD START: true when LOAD is empty or above START.
_gate_above() {
  awk -v l="$1" -v s="$2" 'BEGIN { exit !(l == "" || l + 0 > s + 0) }'
}

# Minutes of the day of "HH" or "HH:MM" (hours 0-23, minutes 0-59).
_gate_minutes() {
  awk -v t="$1" 'BEGIN {
    if (t !~ /^[0-9][0-9]?(:[0-9][0-9])?$/) exit 1
    split(t, a, ":")
    if (a[1] + 0 > 23 || a[2] + 0 > 59) exit 1
    print (a[1] + 0) * 60 + (a[2] + 0) }'
}

# measure_gate MINUTES [--no-wait]
# Returns 0 when a build of MINUTES expected minutes may start. Else prints the reason and returns 1.
# Checks: 1. no other measurement process; 2. the load (waits at most GATE_WAIT_MIN minutes in
# 60 s steps above LOAD_START, then lets the build start at any load); 3. quiet hours, with the
# time after any wait. The load never makes the gate refuse. The gate never retries a build.
measure_gate() {
  local minutes="${1:-}" nowait=0 load start waited=0 maxwait now_hm now q qse
  case "$minutes" in
    "" | *[!0-9]*)
      echo "usage: measure_gate MINUTES [--no-wait]   (MINUTES: expected duration of the build)" >&2
      return 2 ;;
  esac
  if [ $# -ge 2 ]; then
    if [ "$2" = "--no-wait" ]; then
      nowait=1
    else
      echo "usage: measure_gate MINUTES [--no-wait]" >&2
      return 2
    fi
  fi
  # The test hooks GATE_PS_FILE, GATE_SELF_PID, GATE_LOAD and GATE_NOW_HM work only under
  # test-lib.sh (GATE_TEST=1). A value that is left in the environment must not turn a check off.
  if [ "${GATE_TEST:-0}" != 1 ]; then
    unset GATE_PS_FILE GATE_SELF_PID GATE_LOAD GATE_NOW_HM
  fi
  start="${LOAD_START:-24}"
  maxwait="${GATE_WAIT_MIN:-30}"
  case "${MEASURE_NO_LOAD_WAIT:-0}" in
    1 | true | yes) nowait=1 ;;
    0 | false | no | "") ;;
    *) echo "gate: MEASURE_NO_LOAD_WAIT='$MEASURE_NO_LOAD_WAIT' is not 1, true or yes; the gate waits for the load" ;;
  esac

  # 1. Other measurements.
  _gate_check_others || return 1

  # 2. The load.
  load="$(_gate_load)"
  if _gate_above "$load" "$start"; then
    if [ "$nowait" = 1 ]; then
      echo "gate: load $load is above LOAD_START $start (no wait)"
    else
      while [ "$waited" -lt "$maxwait" ] && _gate_above "$load" "$start"; do
        sleep 60
        waited=$((waited + 1))
        _gate_check_others || return 1
        load="$(_gate_load)"
      done
      if _gate_above "$load" "$start"; then
        echo "gate: start at load $load after a $waited-minute wait"
      else
        echo "gate: load $load after a $waited-minute wait"
      fi
    fi
  else
    echo "gate: load $load"
  fi

  # 3. Quiet hours, with the time after any wait.
  q="${MEASURE_QUIET_HOURS:-00-06}"
  [ "$q" = "none" ] && return 0
  if ! qse="$(_gate_quiet "$q")"; then
    echo "gate refused: MEASURE_QUIET_HOURS='$q' is not HH-HH or HH:MM-HH:MM with two different times (or none)"
    return 1
  fi
  if [ -n "${GATE_NOW_HM:-}" ]; then
    now_hm="$GATE_NOW_HM"
    now="$(_gate_minutes "$now_hm")" || { echo "gate refused: GATE_NOW_HM='$now_hm' is not HH:MM"; return 1; }
    now=$(((now + waited) % 1440))
  else
    now_hm="$(date +%H:%M)"
    now="$(_gate_minutes "$now_hm")"
  fi
  # qse is "START END"; split by hand, because zsh does not split an unquoted parameter.
  if _gate_overlaps "$now" "$minutes" "${qse% *}" "${qse#* }"; then
    echo "gate refused: quiet hours $q: a build of $minutes minutes from $now_hm local time overlaps them"
    return 1
  fi
  return 0
}

# _gate_quiet Q: prints "START END" (minutes of the day) of the quiet hours Q (HH-HH or
# HH:MM-HH:MM). Exactly one dash, two valid times, and start != end; else returns 1.
_gate_quiet() {
  local q="$1" qs="" qe=""
  case "$q" in
    *-*-* | -* | *-) return 1 ;;
    *-*) qs="$(_gate_minutes "${q%%-*}")" && qe="$(_gate_minutes "${q#*-}")" || return 1 ;;
    *) return 1 ;;
  esac
  [ "$qs" != "$qe" ] || return 1
  echo "$qs $qe"
}

# _gate_overlaps NOW MINUTES START END: true when NOW to NOW + MINUTES (minutes of the day)
# overlaps START to END, also across 00:00.
_gate_overlaps() {
  awk -v n="$1" -v m="$2" -v s="$3" -v e="$4" 'BEGIN {
    if (e < s) e += 1440
    for (k = -1; k <= 1; k++)
      if (n < e + 1440 * k && n + m > s + 1440 * k) exit 0
    exit 1 }'
}

# measure_overrun START_HM MINUTES: the check after a build that started at START_HM (local
# HH:MM) and ran MINUTES minutes. Returns 1 and prints the reason when the build ran into the
# quiet hours (MEASURE_QUIET_HOURS): its expected minutes were too few, and the driver must stop.
measure_overrun() {
  local start q qse
  q="${MEASURE_QUIET_HOURS:-00-06}"
  [ "$q" = "none" ] && return 0
  start="$(_gate_minutes "$1")" || { echo "gate overrun check: start time '$1' is not HH:MM"; return 1; }
  case "${2:-}" in "" | *[!0-9]*) echo "gate overrun check: minutes '${2:-}' is not a whole number"; return 1 ;; esac
  qse="$(_gate_quiet "$q")" || { echo "gate overrun check: MEASURE_QUIET_HOURS='$q' is not valid"; return 1; }
  # qse is "START END"; split by hand, because zsh does not split an unquoted parameter.
  if _gate_overlaps "$start" "$2" "${qse% *}" "${qse#* }"; then
    echo "gate overrun: the build from $1 local time ran $2 minutes and ran into the quiet hours $q"
    return 1
  fi
  return 0
}

# gate_after_build START_HM T0 FILE WHAT: measure_overrun for a build that started at START_HM
# (local HH:MM) and at epoch second T0. On an overrun it prints the reason, writes it with the
# UTC time and WHAT (the script and step) to FILE, and returns 1: the caller then starts no
# further build.
gate_after_build() {
  local min out
  min=$((($(date +%s) - $2 + 59) / 60))
  out="$(measure_overrun "$1" "$min")" && return 0
  printf '%s\n' "$out"
  {
    printf '%s\n' "$out"
    echo "time_utc: $(now_iso)"
    echo "script: $4 (ran; no further build starts)"
  } >"$3"
  return 1
}

# scale_minutes MINUTES K N: the expected minutes of N compiles when MINUTES is the estimate for
# K of them: ceil(MINUTES * N / K), never below MINUTES. K = 0 keeps MINUTES.
scale_minutes() {
  local v
  for v in "${1:-}" "${2:-}" "${3:-}"; do
    case "$v" in "" | *[!0-9]*) echo "usage: scale_minutes MINUTES K N (whole numbers)" >&2; return 2 ;; esac
  done
  awk -v m="$1" -v k="$2" -v n="$3" 'BEGIN {
    if (k == 0) { print m; exit }
    v = m * n / k; c = int(v); if (c < v) c++
    if (c < m) c = m
    print c }'
}

# privacy_scan ROWS SHAS HITS: the check before clang2rust rows go public. Prints the reason and
# returns 1 when ROWS holds a home path, a commit SHA of SHAS (each line of 7 or more
# characters: the full SHAs and their 7-character prefixes), or an output name of HITS (the
# name or its file name). A missing SHAS or HITS file refuses too.
privacy_scan() {
  python3 -I - "$1" "$2" "$3" <<'PY'
import os, sys
rows, shas, hits = sys.argv[1:4]
for f in (shas, hits):
    if not os.path.exists(f):
        sys.exit("refusing the copy: " + os.path.basename(f) + " is missing")
text = open(rows).read()
bad = []
if "/Users/" in text or "/home/" in text:
    bad.append("a home path")
for s in open(shas).read().split():
    if len(s) >= 7 and s in text:
        bad.append("a commit SHA")
        break
for line in open(hits).read().splitlines():
    line = line.strip()
    if line and (line in text or os.path.basename(line) in text):
        bad.append("a sampled output name")
        break
if bad:
    sys.exit("refusing the copy: " + ", ".join(bad))
PY
}

# pair_verdict ROWS MODE: the stop rule of Phase 15 (docs/measurements/profile.md, "Rules for
# Phase 15"). MODE is cold-ccache, cold-abseil, cold-rust or cold-rust-rest. ROWS holds the pair
# rows (fields pair_n, pair_order, pair_arm, valid, cpu, wall, and in cold-ccache the optional
# helper.cpu_s of the slicecache row); a missing or empty file means no pairs. Prints one line per
# pair, one "combined" line, one "verdict:" line and, last, one "next:" line ("next: stop" or
# "next: pair N ORDER=ab|ba"). Rows whose pair_mode is not MODE are skipped (rows with no
# pair_mode are kept). Returns 2 on a bad MODE, and 1 on a line that is not JSON or on a pair
# that has one arm two times.
# cold-rust-rest (plan 15-13, "Gap closure round 2 of RUST-02" in profile.md) rates condition 3 of
# RUST-02: per pair G wall rest = (slicecache wall - reference wall - E) / reference wall, with
# E = (profile.stages.all.key.sum_s + profile.stages.all.cache_write.sum_s) / jobs of the
# slicecache row (a pair with no such sum or no jobs is not usable). The usable pairs are combined
# as in the other modes. At most +5% (noise or no gap): condition 3 holds; +10% or more: it fails;
# both stop. Else the next pair: pair 1 ORDER=ba, pair 2 ORDER=ab, pair 3 ORDER=ba; after 3 pairs
# "cannot tell" and stop.
# warm-abseil (plan 16-03, DIR-08, profile.md "Rules for Phase 16") rates the slicecache warm build
# (the binary of the switch commit at its default) against the stock sccache warm build of abseil:
# per pair G cpu = (slicecache cpu - stock cpu) / stock cpu x 100; G wall is printed, not rated.
# It needs PAIR_FILL_ROWS, the rows file with the fill (its last row with driver_step cold and
# slicecache.direct_puts above 0); else it returns 1 with no "next:" line, also with no pair, so
# that pair_run stops before any build. A pair is usable when both rows are valid with full_hits
# true, and the slicecache row is not a verify row (verify_direct), has direct_setting other than
# "false", direct_hits of at least 90% of direct_puts of the fill and no direct miss of kind changed
# or fault. Misses with no entry do not make a pair unusable: a compile whose entry a rule refused
# is such a miss in each warm build, by design. Only the first reason is printed. Combined G cpu:
# one value, the mean of two, the median of three (the first 3 usable pairs). With fewer than 3
# pairs counted: at most +5.00% gives "DIR-08 met", +15.00% or more "DIR-08 not met", both stop;
# else the next pair (pair 1 ORDER=ab, pair 2 ORDER=ba, pair 3 ORDER=ab). With 3 pairs counted:
# at most +10.00% gives "DIR-08 met", else "DIR-08 not met"; no usable pair gives "no usable pair";
# all stop. The rule is one-sided (a negative G is met). A pair counts also when it is not usable.
pair_verdict() {
  case "${2:-}" in
    cold-ccache | cold-abseil | cold-rust | cold-rust-rest | warm-abseil) ;;
    *) echo "usage: pair_verdict ROWS cold-ccache|cold-abseil|cold-rust|cold-rust-rest|warm-abseil" >&2; return 2 ;;
  esac
  python3 -I - "$1" "$2" <<'PY'
import json, os, sys
path, mode = sys.argv[1:3]
rows = []
if os.path.exists(path):
    for i, line in enumerate(open(path), 1):
        if not line.strip():
            continue
        try:
            rows.append(json.loads(line))
        except ValueError:
            print("pair_verdict: line %d of %s is not JSON" % (i, path), file=sys.stderr)
            sys.exit(1)

def num(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool)

pairs = {}
for r in rows:
    n = r.get("pair_n")
    if not num(n):
        continue
    # A row of another pair mode is not part of this rule (a row with no pair_mode is kept).
    if r.get("pair_mode") not in (None, mode):
        continue
    pairs.setdefault(int(n), []).append(r)

def comb(v):
    # One value, the mean of two, the median of three.
    if len(v) == 1:
        return v[0]
    if len(v) == 2:
        return (v[0] + v[1]) / 2.0
    return sorted(v)[len(v) // 2]

if mode == "warm-abseil":
    # The DIR-08 rule (see the comment above the function). The fill is read first, also with no
    # pair, so that pair_run stops before it builds anything.
    fp = os.environ.get("PAIR_FILL_ROWS", "")
    if not fp:
        print("pair_verdict: warm-abseil needs PAIR_FILL_ROWS (the rows file with the fill row, driver_step cold)",
              file=sys.stderr)
        sys.exit(1)
    fill = None
    if os.path.exists(fp):
        for i, line in enumerate(open(fp), 1):
            if not line.strip():
                continue
            try:
                r = json.loads(line)
            except ValueError:
                print("pair_verdict: line %d of %s is not JSON" % (i, fp), file=sys.stderr)
                sys.exit(1)
            if r.get("driver_step") == "cold":
                fill = r
    if fill is None:
        print("pair_verdict: no fill row (driver_step cold) in %s" % fp, file=sys.stderr)
        sys.exit(1)

    def cnt(o, k):
        # A missing number counts as 0.
        v = o.get(k) if isinstance(o, dict) else None
        return v if num(v) else 0

    puts = cnt(fill.get("slicecache"), "direct_puts")
    if puts <= 0:
        print("pair_verdict: the fill row in %s has no direct entry (slicecache.direct_puts is 0 or missing)" % fp,
              file=sys.stderr)
        sys.exit(1)

    def pct(g):
        return "n/a" if g is None else "%+.2f%%" % g

    usable = []  # (cpu G, wall G) per usable pair, in pair order
    for n in sorted(pairs):
        group = pairs[n]
        arm = {}
        for r in group:
            a = r.get("pair_arm")
            if a in arm:
                print("pair_verdict: pair %d of %s has the arm %s two times" % (n, path, a), file=sys.stderr)
                sys.exit(1)
            arm[a] = r
        s, ref = arm.get("slicecache"), arm.get("reference")
        order = next((r.get("pair_order") for r in group if r.get("pair_order")), "?")
        st = s.get("slicecache") if s is not None else None
        gc = gw = None
        why = ""
        if s is None or ref is None:
            why = "incomplete"
        else:
            sc, rc, sw, rw = s.get("cpu"), ref.get("cpu"), s.get("wall"), ref.get("wall")
            if num(sc) and num(rc) and rc != 0:
                gc = (sc - rc) * 100.0 / rc
            if num(sw) and num(rw) and rw != 0:
                gw = (sw - rw) * 100.0 / rw
            hits = cnt(st, "direct_hits")
            if s.get("valid") is not True or ref.get("valid") is not True:
                why = "row not valid"
            elif gc is None:
                why = "no cpu"
            elif s.get("full_hits") is not True or ref.get("full_hits") is not True:
                why = "not full hits"
            elif s.get("verify_direct") is True:
                why = "verify row"
            elif s.get("direct_setting") == "false":
                why = "direct mode off"
            elif hits * 10 < puts * 9:
                why = "direct hits below 90%% of the fill entries (%d of %d)" % (hits, puts)
            elif cnt(st, "direct_misses_changed") + cnt(st, "direct_misses_fault") > 0:
                why = "changed or fault misses"
        line = "pair %d ORDER=%s: G cpu %s, G wall %s (not rated); " % (n, order, pct(gc), pct(gw))
        if isinstance(st, dict):
            a, b, c, d = (cnt(st, k) for k in ("direct_misses_no_entry", "direct_misses_changed",
                                               "direct_misses_fault", "direct_misses_not_allowed"))
            line += "direct hits %d, direct misses %d (no entry %d, changed %d, fault %d, not allowed %d)" % (
                cnt(st, "direct_hits"), a + b + c + d, a, b, c, d)
        else:
            line += "direct hits n/a, direct misses n/a"
        if why:
            line += "; not usable: " + why
        else:
            usable.append((gc, gw))
        print(line)
    cc = None
    if not usable:
        print("combined: no usable pair")
    else:
        u = usable[:3]
        how = {1: "one", 2: "mean"}.get(len(u), "median")
        cc = comb([x[0] for x in u])
        ws = [x[1] for x in u]
        cw = comb(ws) if None not in ws else None
        print("combined (%d usable, %s): G cpu %s, G wall %s (not rated)" % (len(u), how, pct(cc), pct(cw)))
    counted = len(pairs)
    # On the exact (not rounded) combined G cpu.
    if counted >= 3:
        if cc is None:
            print("verdict: no usable pair")
        else:
            print("verdict: DIR-08 met" if cc <= 10.0 else "verdict: DIR-08 not met")
        print("next: stop")
    elif cc is not None and cc <= 5.0:
        print("verdict: DIR-08 met")
        print("next: stop")
    elif cc is not None and cc >= 15.0:
        print("verdict: DIR-08 not met")
        print("next: stop")
    else:
        print("verdict: cannot tell yet" if counted else "verdict: no pair yet")
        nn = counted + 1
        print("next: pair %d ORDER=%s" % (nn, "ab" if nn % 2 else "ba"))
    sys.exit(0)

def band(g):
    if g >= 10:
        return "repeats"
    if -5 <= g <= 5:
        return "noise"
    if g < -5:
        return "no gap"
    return "cannot tell"

def fmt(g):
    # The band uses the exact G. One decimal, or more when the rounded number would fall in
    # another band (+9.96 is printed as +9.96, not as +10.0 beside "cannot tell").
    if g is None:
        return "n/a"
    for d in range(1, 7):
        t = "%+.*f" % (d, g)
        if band(float(t)) == band(g):
            break
    return "%s%% (%s)" % (t, band(g))

def stage_sum(r, name):
    # profile.stages.all.NAME.sum_s of row r, or None.
    v = r.get("profile")
    for k in ("stages", "all", name, "sum_s"):
        if not isinstance(v, dict):
            return None
        v = v.get(k)
    return v if num(v) else None

usable = []  # (cpu G, wall G, wall rest G) per usable pair, in pair order
for n in sorted(pairs):
    group = pairs[n]
    arm = {}
    for r in group:
        a = r.get("pair_arm")
        if a in arm:
            print("pair_verdict: pair %d of %s has the arm %s two times" % (n, path, a), file=sys.stderr)
            sys.exit(1)
        arm[a] = r
    s, ref = arm.get("slicecache"), arm.get("reference")
    order = next((r.get("pair_order") for r in group if r.get("pair_order")), "?")
    gc = gw = gr = None
    why = ""
    if s is None or ref is None:
        why = "incomplete"
    else:
        scpu = s.get("cpu")
        if mode == "cold-ccache" and num(scpu):
            h = s.get("helper")
            if isinstance(h, dict) and num(h.get("cpu_s")):
                scpu = scpu + h["cpu_s"]
        rc, rw, sw = ref.get("cpu"), ref.get("wall"), s.get("wall")
        if num(scpu) and num(rc) and rc != 0:
            gc = (scpu - rc) * 100.0 / rc
        if num(sw) and num(rw) and rw != 0:
            gw = (sw - rw) * 100.0 / rw
        if s.get("valid") is not True or ref.get("valid") is not True:
            why = "row not valid"
        elif gc is None or gw is None:
            why = "no cpu or wall"
        elif mode == "cold-rust-rest":
            ks, cs, j = stage_sum(s, "key"), stage_sum(s, "cache_write"), s.get("jobs")
            if ks is None or cs is None:
                why = "no stage sums"
            elif not num(j) or j <= 0:
                why = "no jobs"
            else:
                gr = (sw - rw - (ks + cs) / float(j)) * 100.0 / rw
    line = "pair %d ORDER=%s: G cpu %s, G wall %s" % (n, order, fmt(gc), fmt(gw))
    if mode == "cold-rust-rest":
        line += ", G wall rest %s" % fmt(gr)
    h = s.get("helper") if s is not None else None
    if mode == "cold-ccache" and isinstance(h, dict) and h.get("cpu_partial") is True:
        line += "; the helper CPU is partial (not in G cpu)"
    if why:
        line += "; not usable: " + why
    else:
        usable.append((gc, gw, gr))
    print(line)

k = len(usable)
if k == 0:
    print("combined: no usable pair")
    cc = cw = cr = None
else:
    # Never more than 3 pairs: with more usable pairs (rows edited by hand), the first 3 are
    # used, and the label names the 3.
    k3 = min(k, 3)
    how = {1: "one", 2: "mean"}.get(k3, "median")
    cc = comb([u[0] for u in usable[:3]])
    cw = comb([u[1] for u in usable[:3]])
    if mode == "cold-rust-rest":
        cr = comb([u[2] for u in usable[:3]])
        print("combined (%d usable, %s): G wall rest %s" % (k3, how, fmt(cr)))
    else:
        print("combined (%d usable, %s): G cpu %s, G wall %s" % (k3, how, fmt(cc), fmt(cw)))

counted = len(pairs)
words = {"repeats": "the gap repeats", "noise": "the gap was noise", "no gap": "no gap"}
if mode == "cold-rust":
    print("verdict: not used (RUST-02 uses the stage rule)")
    print("next: pair 1 ORDER=ba" if counted == 0 else "next: stop")
    sys.exit(0)
if mode == "cold-rust-rest":
    # Condition 3 of RUST-02 by G wall rest; the orders are ba, ab, ba.
    br = band(cr) if cr is not None else None
    if br in ("noise", "no gap"):
        print("verdict: condition 3 holds")
        print("next: stop")
    elif br == "repeats":
        print("verdict: condition 3 fails")
        print("next: stop")
    elif counted >= 3:
        print("verdict: cannot tell")
        print("next: stop")
    else:
        print("verdict: cannot tell" if counted else "verdict: no pair yet")
        nn = counted + 1
        print("next: pair %d ORDER=%s" % (nn, "ab" if nn == 2 else "ba"))
    sys.exit(0)
verdict = None
if cc is not None:
    bc, bw = band(cc), band(cw)
    if mode == "cold-abseil":
        if bc == "repeats" and bw == "repeats":
            verdict = words["repeats"]
        elif bc in ("noise", "no gap") and bw in ("noise", "no gap"):
            verdict = words["noise"] if bc == bw == "noise" else words["no gap"]
    elif bw != "cannot tell":
        verdict = words[bw]
if verdict is not None:
    print("verdict: " + verdict)
    print("next: stop")
elif counted >= 3:
    print("verdict: cannot tell")
    print("next: stop")
else:
    print("verdict: cannot tell" if counted else "verdict: no pair yet")
    nn = counted + 1
    print("next: pair %d ORDER=%s" % (nn, "ab" if nn % 2 else "ba"))
PY
}

# verify_verdict FILLROWS VERIFYROWS PROJECT: the verify rule of D9 (plan 16-03, DIR-02, profile.md
# "Rules for Phase 16"). The fill row is the last row of FILLROWS with driver_step cold and project
# PROJECT; the verify rows are the last rows of VERIFYROWS with driver_step verify-warm and
# verify-folder, project PROJECT and verify_direct true. A missing or empty file has no rows; a
# missing number counts as 0. Prints, in this order: "fill: ...", "verify-warm: ...",
# "verify-folder: ..." (or "...: no row"), "coverage: C of P direct entries checked (xx.x%)", an
# "explain: ..." line when verify_failed or direct_remove_failed of the verify rows is above 0, and
# last "verify: V". V, in this order: "no fill" (no fill row, or direct_puts 0), "no verify row" (no
# verify-warm row), "mismatch" (verify_mismatches above 0 in a verify row), "no verify row" (no
# verify-folder row), "not covered" (verify_checks of the warm row below 90% of direct_puts of the
# fill), else "pass". Returns 0 for each verdict, 2 on a bad call, and 1 on a line that is not JSON.
verify_verdict() {
  [ "$#" = 3 ] || { echo "usage: verify_verdict FILLROWS VERIFYROWS PROJECT" >&2; return 2; }
  python3 -I - "$1" "$2" "$3" <<'PY'
import json, os, sys
fillpath, verpath, project = sys.argv[1:4]

def rows(path):
    out = []
    if os.path.exists(path):
        for i, line in enumerate(open(path), 1):
            if not line.strip():
                continue
            try:
                out.append(json.loads(line))
            except ValueError:
                print("verify_verdict: line %d of %s is not JSON" % (i, path), file=sys.stderr)
                sys.exit(1)
    return out

def num(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool)

def cnt(r, k):
    st = r.get("slicecache") if isinstance(r, dict) else None
    v = st.get(k) if isinstance(st, dict) else None
    return v if num(v) else 0

fill = None
for r in rows(fillpath):
    if r.get("driver_step") == "cold" and r.get("project") == project:
        fill = r
ver = {}
for r in rows(verpath):
    d = r.get("driver_step")
    if d in ("verify-warm", "verify-folder") and r.get("project") == project and r.get("verify_direct") is True:
        ver[d] = r

if fill is None:
    print("fill: no row")
else:
    st = fill.get("slicecache")
    na = st.get("direct_not_allowed") if isinstance(st, dict) else None
    print("fill: direct_puts %d, direct_dropped %d, direct_not_allowed %s" % (
        cnt(fill, "direct_puts"), cnt(fill, "direct_dropped"),
        json.dumps(na if isinstance(na, dict) else {}, sort_keys=True)))
for d in ("verify-warm", "verify-folder"):
    r = ver.get(d)
    if r is None:
        print("%s: no row" % d)
    else:
        print("%s: checks %d, mismatches %d, failed %d, remove failed %d, direct hits %d, "
              "direct misses no entry %d, changed %d, fault %d" % (
                  d, cnt(r, "verify_checks"), cnt(r, "verify_mismatches"), cnt(r, "verify_failed"),
                  cnt(r, "direct_remove_failed"), cnt(r, "direct_hits"), cnt(r, "direct_misses_no_entry"),
                  cnt(r, "direct_misses_changed"), cnt(r, "direct_misses_fault")))
puts = cnt(fill, "direct_puts") if fill is not None else 0
warm = ver.get("verify-warm")
checks = cnt(warm, "verify_checks") if warm is not None else 0
if puts > 0:
    print("coverage: %d of %d direct entries checked (%.1f%%)" % (checks, puts, checks * 100.0 / puts))
else:
    print("coverage: n/a (the fill has no direct entry)")
failed = sum(cnt(r, "verify_failed") for r in ver.values())
removef = sum(cnt(r, "direct_remove_failed") for r in ver.values())
if failed or removef:
    print("explain: verify_failed %d, direct_remove_failed %d (read the warning lines in the server log)" % (failed, removef))
if puts <= 0:
    v = "no fill"
elif warm is None:
    v = "no verify row"
elif any(cnt(r, "verify_mismatches") > 0 for r in ver.values()):
    v = "mismatch"
elif "verify-folder" not in ver:
    v = "no verify row"
elif checks * 10 < puts * 9:
    v = "not covered"
else:
    v = "pass"
print("verify: " + v)
PY
}

# profile_needs_stats KIND: 0 when the profile of a row of KIND gets --stats (the record check):
# the arms with a slicecache server, cache (sccache) and ccache-helper (ccache through the helper).
profile_needs_stats() {
  case "${1:-}" in
    cache | ccache-helper) return 0 ;;
    *) return 1 ;;
  esac
}

# helper_facts LOG SINCE: the facts of the ccache helper log (`<unix seconds> pid <pid>: <text>`)
# from SINCE (unix seconds) on, also in LOG.1 after a rotation. Prints pid=<pid of the last start
# line, or empty>, starts=N, exits=N, faults=N, last_exited=1 when the pid of the last start line
# logged an "exit:" line after it (else 0), then the first 5 faults as "fault: <text>". A line
# whose text does not start with "start:" or "exit:" is a fault. A missing log is not an error.
helper_facts() {
  local log="${1:-}" since="${2:-0}"
  # Each file on its own, quoted: a path with a space stays one name, also in zsh; a missing
  # LOG.1 (the normal case) is not read, so cat does not fail under pipefail.
  {
    [ ! -f "$log.1" ] || cat -- "$log.1"
    [ ! -f "$log" ] || cat -- "$log"
  } | awk -v since="$since" '
    $1 ~ /^[0-9]+$/ && $2 == "pid" && $1 + 0 >= since + 0 {
      i = index($0, ": ")
      if (i == 0) next
      text = substr($0, i + 2)
      p = $3; sub(/:$/, "", p)
      if (index(text, "start:") == 1) { starts++; pid = p; lastx = 0 }
      else if (index(text, "exit:") == 1) { exits++; if (p == pid) lastx = 1 }
      else { faults++; if (faults <= 5) ft[faults] = text }
    }
    END {
      printf "pid=%s\nstarts=%d\nexits=%d\nfaults=%d\nlast_exited=%d\n", pid, starts, exits, faults, lastx
      for (k = 1; k <= faults && k <= 5; k++) printf "fault: %s\n", ft[k]
    }'
}

# helper_cpu FACTS [NAME]: the CPU of the ccache helper, from FACTS (the output of helper_facts).
# Prints cpu_s=<seconds, or empty> and cpu_partial=0|1. It reads the CPU (ps cputime) only when
# exactly one helper started, that helper logged no exit, it still lives, and the file name of its
# program is NAME (default ccache-storage-slicecache; a pid that the OS gave to another process
# does not count). cpu_partial=1 when a helper ran but its whole CPU cannot be read; cpu_s is then empty.
helper_cpu() {
  local facts="${1:?}" name="${2:-ccache-storage-slicecache}" pid starts lastx cmd cpu=""
  pid=$(sed -n 's/^pid=//p' "$facts")
  starts=$(sed -n 's/^starts=//p' "$facts")
  lastx=$(sed -n 's/^last_exited=//p' "$facts")
  if [ "${starts:-0}" = 1 ] && [ "${lastx:-0}" = 0 ] && [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
    # The file name of the first word of the command line: ps -o comm= cuts the name to 15
    # characters on Linux, so ccache-storage-slicecache would never match there.
    cmd=$(ps -o args= -p "$pid" 2>/dev/null || true)
    cmd=${cmd%% *}
    case "${cmd##*/}" in
      "$name") cpu=$(cputime_s "$(ps -o cputime= -p "$pid" 2>/dev/null | tr -d ' ')") || cpu="" ;;
    esac
  fi
  printf 'cpu_s=%s\n' "$cpu"
  if [ "${starts:-0}" -gt 0 ] && [ -z "$cpu" ]; then echo "cpu_partial=1"; else echo "cpu_partial=0"; fi
}

# fault_scrub FILE WORK HOME...: FILE (the output of helper_facts) to stdout, with the paths taken
# out of the "fault: " lines: WORK becomes $WORK, each HOME (give the plain and the physical form)
# becomes ~, and each other absolute path becomes <path> (for example a socket under
# /var/folders). The other lines pass unchanged.
fault_scrub() {
  python3 -I - "$@" <<'PY'
import re, sys
src, work = sys.argv[1:3]
homes = sorted((h for h in sys.argv[3:] if h and h != "/"), key=len, reverse=True)
for line in open(src):
    if line.startswith("fault: "):
        t = line[len("fault: "):]
        if work and work != "/":
            t = t.replace(work, "$WORK")
        for h in homes:
            t = t.replace(h, "~")
        # An absolute path that does not follow $WORK, ~ or a word character.
        t = re.sub(r"(?<![\w$~./-])/[^\s,;:'\"()\[\]]+", "<path>", t)
        line = "fault: " + t
    sys.stdout.write(line)
PY
}

# cputime_s TEXT: a `ps -o cputime=` value ([[dd-]hh:]mm:ss.ss) in seconds. Empty or bad text
# prints nothing and returns 1.
cputime_s() {
  printf '%s\n' "${1:-}" | awk '
    {
      t = $0; d = 0
      if (t !~ /^([0-9]+-)?([0-9]+:)?[0-9]+:[0-9]+(\.[0-9]+)?$/) exit 1
      if (index(t, "-")) { d = substr(t, 1, index(t, "-") - 1); t = substr(t, index(t, "-") + 1) }
      n = split(t, p, ":")
      s = d * 86400
      if (n == 3) s += p[1] * 3600 + p[2] * 60 + p[3]
      else s += p[1] * 60 + p[2]
      printf "%.10g\n", s
      ok = 1
    }
    END { exit ok ? 0 : 1 }'
}

# edit_file_from_metadata WS: reads `cargo metadata` JSON on stdin and prints the source file of
# the largest workspace member, relative to WS (plan 15-09, the edit loop of rust-matrix.sh). Of
# each member it takes the first lib target (else the first bin target); the largest member is the
# one whose folder of that src_path holds the most bytes of .rs files (recursive). Ties: the first
# by package name. A failure prints a reason and returns 1.
edit_file_from_metadata() {
  python3 -I -c '
import json, os, sys
ws = os.path.realpath(sys.argv[1])
try:
    meta = json.load(sys.stdin)
except ValueError as e:
    sys.exit("edit_file: no cargo metadata JSON: %s" % e)
members = set(meta.get("workspace_members") or [])
libs = {"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"}
best = None
for p in sorted(meta.get("packages") or [], key=lambda p: p.get("name", "")):
    if p.get("id") not in members:
        continue
    ts = p.get("targets") or []
    t = [x for x in ts if libs & set(x.get("kind") or [])] or [x for x in ts if "bin" in (x.get("kind") or [])]
    if not t:
        continue
    src = os.path.realpath(t[0]["src_path"])
    size = 0
    for d, _, names in os.walk(os.path.dirname(src)):
        for n in names:
            if n.endswith(".rs"):
                size += os.path.getsize(os.path.join(d, n))
    if best is None or size > best[0]:
        best = (size, src)
if best is None:
    sys.exit("edit_file: no workspace member with a lib or bin target")
if not best[1].startswith(ws + os.sep):
    sys.exit("edit_file: %s is not in the workspace %s" % (best[1], ws))
print(os.path.relpath(best[1], ws))
' "$1"
}

# edit_file WS: edit_file_from_metadata on `cargo metadata --no-deps --offline` of WS (no build).
edit_file() {
  local meta
  meta=$(cd "$1" && cargo metadata --no-deps --format-version 1 --offline) ||
    { echo "edit_file: cargo metadata failed in $1" >&2; return 1; }
  printf '%s\n' "$meta" | edit_file_from_metadata "$1"
}
