#!/bin/sh
# Layout benchmark (make bench). Runs ggram with synthetic chats on a private headless
# Wayland compositor, so the window can be resized programmatically and nothing opens on
# the host session. No D-Bus, no TDLib, and its own data dir: the login session and the
# saved last chat stay untouched.
set -eu

cargo build --features bench

XDG_RUNTIME_DIR="$(mktemp -d)"
export XDG_RUNTIME_DIR
export XDG_DATA_HOME="$XDG_RUNTIME_DIR/data"
export WAYLAND_DISPLAY=ggram-bench
unset DBUS_SESSION_BUS_ADDRESS

mkdir -p "$XDG_DATA_HOME/ggram"
printf '[appearance]\nlanguage=en\n' >"$XDG_DATA_HOME/ggram/preferences.ini"

weston --backend=headless --width=1920 --height=1080 --refresh-rate=240000 \
  --socket="$WAYLAND_DISPLAY" --idle-time=0 >"$XDG_RUNTIME_DIR/weston.log" 2>&1 &
trap 'kill $!' EXIT
until [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]; do sleep 0.1; done

# Paint time isn't measured; the Cairo renderer needs no GPU on the headless output.
# BENCH_RUNNER wraps the binary (make bench-profile sets it to perf record).
GGRAM_BENCH="${GGRAM_BENCH:-layout}" GSK_RENDERER=cairo ${BENCH_RUNNER:-} "$CARGO_TARGET_DIR/debug/ggram"
