#!/usr/bin/env bash
# Every --shot scene of the libewe build, in Ewe Dark and Ewe Light, into one
# folder — the same names scripts/mock-shots.sh gives the old page's
# reference shots, so the two can be put side by side (scripts/side.py).
#
#   scripts/shots.sh <binary> <folder> [scene…]
#
# <folder> holds theme-dark/ and theme-light/ (XDG_CONFIG_HOMEs with
# quickshell/theme-tokens.json, see shot.sh), and gets new/ and a throwaway
# home/ of its own. Narrow scenes (narrow-<w>-<scene>) lay the root out at <w>
# px inside cage's 1280 px output; side.py crops them. KOMBLE_DEMO_ICONS
# (.dev-mock/eep/icons) gives the eep apps their icons.
set -euo pipefail
bin=$(realpath "$1"); dir=$(realpath "$2"); shift 2
here=$(dirname "$(realpath "$0")")
scenes=("$@")
if [ ${#scenes[@]} -eq 0 ]; then
  scenes=(discover discover-popular discover-search discover-loading discover-empty discover-empty-all
    discover-repos discover-aur discover-eep discover-eepdown discover-noeep
    detail detail-repo detail-needs
    foryou foryou-picks foryou-picks-nomanifest foryou-empty
    narrow-700-discover narrow-560-discover narrow-700-foryou narrow-560-foryou
    narrow-700-detail narrow-560-detail
    plugins plugins-end plugins-none plugins-on plugins-off plugins-oldewe plugins-add plugins-new
    plugins-sheet-dock plugins-sheet-dock-armed plugins-sheet-sysmon plugins-sheet-clock
    plugins-sheet-weather plugins-sheet-notes plugins-sheet-vpn plugins-sheet-clipboard
    plugins-sheet-passwords plugins-sheet-media narrow-700-plugins narrow-560-plugins
    settings settings-end settings-eepnotready settings-advanced)
fi
mkdir -p "$dir/new" "$dir/home" "$dir/icon-cache"
for scene in "${scenes[@]}"; do
  for v in dark light; do
    case "$scene" in narrow-*) [ "$v" = light ] && continue ;; esac
    args=(--shot="$scene")
    case "$scene" in
      narrow-700-*) args+=(--shot-width=700) ;;
      narrow-560-*) args+=(--shot-width=560) ;;
    esac
    HOME="$dir/home" KOMBLE_ICON_CACHE="$dir/icon-cache" \
      "$here/shot.sh" "$bin" "$dir/theme-$v" "$dir/new/$scene-$v.png" "${args[@]}" >/dev/null
    echo "$scene-$v"
  done
done
