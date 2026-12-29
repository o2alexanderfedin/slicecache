#!/bin/sh
# client-time.sh PROGRAM ARGS...
# Runs one call of the cache client under /usr/bin/time -p and appends its real, user and sys
# times to "$CLIENT_TIMES_DIR/c.<pid>", so the harness can sum the client CPU of a build.
# Both arms of a pair use it, so both pay the same extra cost:
#   - CMake compiler launcher: "client-time.sh;<sccache>"
#   - RUSTC_WRAPPER: client-time.sh, with CLIENT_TIME_PROG=<sccache>
# CLIENT_TIME_PROG (optional) goes before the arguments. The exit status, stdout and stderr of
# the program pass through unchanged. See docs/measurements/profile.md.

if [ -z "${CLIENT_TIMES_DIR:-}" ] || [ ! -d "$CLIENT_TIMES_DIR" ]; then
  echo "client-time.sh: CLIENT_TIMES_DIR is not set or is not a folder" >&2
  exit 2
fi
if [ -n "${CLIENT_TIME_PROG:-}" ]; then
  exec /usr/bin/time -p -a -o "$CLIENT_TIMES_DIR/c.$$" "$CLIENT_TIME_PROG" "$@"
fi
if [ $# -eq 0 ]; then
  echo "usage: client-time.sh PROGRAM ARGS...   (or set CLIENT_TIME_PROG)" >&2
  exit 2
fi
exec /usr/bin/time -p -a -o "$CLIENT_TIMES_DIR/c.$$" "$@"
