#!/usr/bin/env bash
# Render the Phase 1 report tables as Markdown on stdout, from the published JSON only.
#
#   scripts/measure/render-tables.sh DATA_DIR      (for example docs/measurements/phase-01-dedup)
#
# Reads DATA_DIR/matrix.json and, when present, fill.tsv, determinism-builds.json and
# determinism-compare.json. Output is deterministic (no timestamps). Exit 1 when one cache has
# more than one input digest or a run has a failed identity. Compatible with macOS bash 3.2.
set -euo pipefail

DIR="${1:-}"
[ -n "$DIR" ] && [ -d "$DIR" ] || { echo "usage: $0 DATA_DIR" >&2; exit 2; }
M="$DIR/matrix.json"
[ -f "$M" ] || { echo "ERROR: missing $M" >&2; exit 1; }

jq -e '
  (group_by(.cache_label) | all(.[]; ([.[].input_digest] | unique | length) == 1)) and
  all(.[]; .identities_ok == true)' "$M" >/dev/null ||
  { echo "ERROR: $M mixes input digests inside one cache, or a run has a failed identity" >&2; exit 1; }

# Shared jq helpers: fixed-decimal formatting, MiB, row order.
read -r -d '' DEFS <<'JQ' || true
def fixed($d):
  . as $x
  | pow(10; $d) as $p
  | ($x * $p | round) as $n
  | (if $n < 0 then "-" else "" end) as $s
  | ($n | fabs | floor) as $a
  | ($a / $p | floor) as $i
  | ($a - $i * $p) as $f
  | $s + ($i | tostring)
    + (if $d > 0
       then "." + (($f | tostring) as $t | (if ($d - ($t | length)) > 0 then ("0" * ($d - ($t | length))) else "" end) + $t)
       else "" end);
def mib: . / 1048576 | fixed(1);
def r3: fixed(3);
def corder: if . == "fresh" then 0 else 1 end;
def morder: if . == "raw" then 0 else 1 end;
def porder: if . == "2/4/16" then 0 elif . == "4/8/32" then 1 else 2 end;
def sorted: sort_by([(.cache_label | corder), (.mode | morder), (.profile | porder), .zstd_level]);
def row: "| " + (map(tostring) | join(" | ")) + " |";
def table($head; $rows):
  ["| " + ($head | join(" | ")) + " |", "|" + ($head | map("---") | join("|")) + "|"] + ($rows | map(row)) | .[];
JQ

# emit [--arg NAME VALUE]... PROGRAM FILE
emit() {
  local a=()
  while [ "$1" = --arg ]; do
    a+=("$1" "$2" "$3")
    shift 3
  done
  local p="$1"
  shift
  jq -r ${a[@]+"${a[@]}"} "$DEFS $p" "$@"
}

# 1. Inputs
echo "### Inputs"
echo
emit '
  [group_by(.cache_label)[] | sorted | . as $g
   | ($g | map(select(.mode == "decoded")) | first) as $dec
   | $g[0]
   | [.cache_label, .files.counted, .files.zip, .files.passthrough, .files.skipped,
      (if $dec == null then "-" else $dec.files.decode_failed end),
      (.orig_bytes | mib), (.orig_allocated_bytes | mib), (.input_digest | .[0:12])]]
  | sort_by(.[0] | corder)
  | table(["cache", "files counted", "zip", "passthrough", "skipped", "decode failed (decoded mode)", "original MiB", "original allocated MiB", "input digest"]; .)
' "$M"
echo

# 2. Fill steps
if [ -f "$DIR/fill.tsv" ]; then
  echo "### Fill steps (fresh cache)"
  echo
  echo "| step | commit | rc | seconds | files after | MiB after |"
  echo "|---|---|---|---|---|---|"
  awk -F'\t' 'NR > 1 { printf "| %s | %s | %s | %s | %s | %.1f |\n", $1, substr($2, 1, 8), $3, $4, $5, $6 / 1048576 }' "$DIR/fill.tsv"
  echo
fi

# 3 and 4. Per cache: separated figures, sizes
for c in fresh aged; do
  if [ "$(jq --arg c "$c" '[.[] | select(.cache_label == $c)] | length' "$M")" = 0 ]; then
    continue
  fi
  echo "### $c: separated figures"
  echo
  emit --arg c "$c" '
    [.[] | select(.cache_label == $c)] | sorted
    | [.[] | [.mode, .profile, .zstd_level, (.logical_bytes | mib),
              .whole_entry_dups.count, (.whole_entry_dups.bytes | mib),
              .whole_entry_dups_canonical.count, (.whole_entry_dups_canonical.bytes | mib),
              (.chunk_dedup_saving_bytes | mib), (.manifest_bytes | mib),
              (.compression.saving_bytes | mib),
              "\(.compression.zstd_objects) / \(.compression.objects)"]]
    | table(["mode", "profile", "zstd", "logical MiB", "whole-entry dups", "whole-entry dup MiB", "canonical dups", "canonical dup MiB", "chunk dedup saving MiB", "manifest MiB", "compression saving MiB", "zstd objects / objects"]; .)
  ' "$M"
  echo
  echo "### $c: sizes"
  echo
  emit --arg c "$c" '
    [.[] | select(.cache_label == $c)] | sorted
    | [.[] | [.mode, .profile, .zstd_level, (.stored_payload_bytes | mib), (.index_bytes | mib),
              (.store_apparent_bytes | mib), (.store_allocated_bytes | mib), (.store_du_k * 1024 | mib),
              (.ratios.apparent_over_orig | r3), (.ratios.allocated_over_orig | r3), (.ratios.apparent_over_logical | r3),
              (.max_rss_bytes | mib), (.wall_s | fixed(1))]]
    | table(["mode", "profile", "zstd", "stored payload MiB", "index MiB", "apparent MiB", "allocated MiB", "store du MiB", "apparent/orig", "allocated/orig", "apparent/logical", "max RSS MiB", "seconds"]; .)
  ' "$M"
  echo
done

# 5. Decoded members by kind
if [ "$(jq '[.[] | select(.mode == "decoded" and .profile == "4/8/32" and .zstd_level == 1)] | length' "$M")" != 0 ]; then
  echo "### Decoded members by kind (4/8/32, zstd 1)"
  echo
  emit '
    [.[] | select(.mode == "decoded" and .profile == "4/8/32" and .zstd_level == 1)]
    | sort_by(.cache_label | corder)
    | [.[] | .cache_label as $c | .members_by_kind | to_entries | sort_by(.key)[]
       | [$c, .key, .value.members, (.value.stored_bytes | mib), (.value.decoded_bytes | mib)]]
    | table(["cache", "kind", "members", "stored MiB", "decoded MiB"]; .)
  ' "$M"
  echo
fi

# 6. Re-encode check
if [ "$(jq '[.[] | select(.mode == "decoded" and .profile == "4/8/32" and .zstd_level == 1 and .reencode != null)] | length' "$M")" != 0 ]; then
  echo "### Re-encode check (decoded, 4/8/32, zstd 1)"
  echo
  emit '
    [.[] | select(.mode == "decoded" and .profile == "4/8/32" and .zstd_level == 1 and .reencode != null)]
    | sort_by(.cache_label | corder)
    | [.[] | [.cache_label, .reencode.checked_members, .reencode.identical_members,
              (if .reencode.checked_members == 0 then "-" else (.reencode.identical_members / .reencode.checked_members | r3) end)]]
    | table(["cache", "checked members", "identical members", "identical share"]; .)
  ' "$M"
  echo
fi

# 7. Determinism
if [ -f "$DIR/determinism-builds.json" ] && [ -f "$DIR/determinism-compare.json" ]; then
  echo "### Determinism (MEAS-04)"
  echo
  jq -r -n --slurpfile b "$DIR/determinism-builds.json" --slurpfile c "$DIR/determinism-compare.json" "$DEFS"'
    $b[0] as $b | $c[0] as $c
    | [["commit", ($b.commit | .[0:8])],
       ["keys a", $c.keys.a], ["keys b", $c.keys.b], ["keys only a", $c.keys.only_a], ["keys only b", $c.keys.only_b],
       ["byte-identical", $c.identical], ["differ", $c.differ],
       ["order_only", $c.verdicts.order_only], ["header_only", $c.verdicts.header_only],
       ["member_bytes_differ", $c.verdicts.member_bytes_differ], ["member_set_differ", $c.verdicts.member_set_differ],
       ["non_zip_differ", $c.verdicts.non_zip_differ], ["unreadable", $c.verdicts.unreadable],
       ["summary verdict", $c.summary_verdict]]
    | table(["item", "value"]; .)
  '
fi
