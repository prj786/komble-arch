#!/usr/bin/env bash
# Launch the libewe Komble (or any binary) inside a headless cage compositor
# (nothing appears on the real screen), under its own session bus (single
# instance never reaches the live desktop), with a given theme, and screenshot
# it with grim. Prints the RSS/PSS of the app and its helper processes, then
# closes it. ewe-apps' scripts/shot.sh, with Komble's variables passed through.
#
#   HOME=<fixture> scripts/shot.sh <binary> <theme-dir|-> <out.png> [app args…]
#
# <theme-dir> is an XDG_CONFIG_HOME holding quickshell/theme-tokens.json; `-`
# keeps the real one (read-only). Make one with
#   ../ewe/bin/ewe-theme build --conf /nonexistent --scheme ewe-light \
#     --json "$dir/quickshell/theme-tokens.json" --css /dev/null
# Always give it a throwaway HOME: XDG_DATA_HOME, XDG_CACHE_HOME and
# XDG_STATE_HOME are put under it, so nothing of the person's is read or written.
# SHOT_WAIT (seconds, default 2) is how long the window gets to settle.
# KOMBLE_DEMO_ICONS (the eep icons of .dev-mock/eep/icons) and
# KOMBLE_ICON_CACHE (where --shot scenes keep downloaded icons) pass through,
# and so do ICED_BACKEND and EWE_APPS_TRACE.
set -euo pipefail
bin=$1; theme=$2; out=$3; shift 3
[ -x "$bin" ] || { echo "no binary $bin" >&2; exit 1; }
rt=$(mktemp -d "/tmp/ks.XXXXXX")   # short: a Wayland socket path is at most 108 bytes
chmod 700 "$rt"
cleanup() {
  for m in "$rt/doc" "$rt/gvfs"; do fusermount3 -uz "$m" 2>/dev/null || true; done
  rm -rf "$rt" 2>/dev/null || true
}
trap cleanup EXIT
cfg_env=()
if [ "$theme" != "-" ]; then cfg_env=(XDG_CONFIG_HOME="$theme"); fi

env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$rt" WLR_BACKENDS=headless WLR_RENDERER=pixman \
  WLR_LIBINPUT_NO_DEVICES=1 LANG="${LANG:-C.UTF-8}" "${cfg_env[@]}" \
  XDG_DATA_HOME="$HOME/.local/share" XDG_CACHE_HOME="$HOME/.cache" XDG_STATE_HOME="$HOME/.local/state" \
  SHOT_WAIT="${SHOT_WAIT:-2}" OUT="$out" \
  ${KOMBLE_DEMO_ICONS:+KOMBLE_DEMO_ICONS="$KOMBLE_DEMO_ICONS"} \
  ${KOMBLE_ICON_CACHE:+KOMBLE_ICON_CACHE="$KOMBLE_ICON_CACHE"} \
  ${ICED_BACKEND:+ICED_BACKEND="$ICED_BACKEND"} ${EWE_APPS_TRACE:+EWE_APPS_TRACE="$EWE_APPS_TRACE"} \
  dbus-run-session -- cage -- bash -c '
    "$0" "$@" > "$OUT.log" 2>&1 &
    app=$!
    sleep "$SHOT_WAIT"
    grim "$OUT" && echo "shot: $OUT"
    descendants() { for c in $(pgrep -P "$1"); do echo "$c"; descendants "$c"; done; }
    echo "memory (kB) of $(basename "$0") and its helpers:"
    total_rss=0; total_pss=0
    for p in $app $(descendants $app); do
      [ -r /proc/$p/smaps_rollup ] || continue
      name=$(tr "\0" " " < /proc/$p/cmdline | cut -c1-70)
      rss=$(awk "/^Rss:/ {print \$2}" /proc/$p/smaps_rollup)
      pss=$(awk "/^Pss:/ {print \$2}" /proc/$p/smaps_rollup)
      total_rss=$((total_rss + rss)); total_pss=$((total_pss + pss))
      printf "  pid %-7s rss %-9s pss %-9s %s\n" "$p" "$rss" "$pss" "$name"
    done
    printf "  total        rss %-9s pss %-9s\n" "$total_rss" "$total_pss"
    kill $app 2>/dev/null; wait $app 2>/dev/null || true
  ' "$bin" "$@"
