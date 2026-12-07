#!/usr/bin/env bash
# Every --shot scene of the app, in Ewe Dark and Ewe Light, into one folder —
# the same names the Tauri page's reference shots had (scripts/mock-shots.sh at
# the tag `tauri-final`), so two sets can be put side by side (scripts/side.py:
# an older build's shots as ref/, this one's as new/).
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
    settings settings-end settings-eepnotready settings-advanced toast-success
    ops-installing ops-failed ops-installed ops-installing-appimage ops-installing-repo
    ops-detail-installing ops-detail-updating ops-detail-confirm ops-detail-removing
    ops-foryou-installing ops-foryou-failed ops-needs-fixing conflict restart ops-restart-komble
    installed installed-needs installed-empty installed-nocards installed-menu installed-menu-armed
    installed-busy installed-many toast-error
    updates updates-end updates-uptodate updates-checking updates-nocontrib updates-restart updates-busy
    narrow-700-installed narrow-560-installed narrow-700-updates narrow-560-updates
    aur aur-search aur-searching aur-fetching aur-review aur-review-end aur-review-nokeys
    aur-building aur-building-end aur-error aur-error-end aur-queue aur-local
    wizard wizard-noname wizard-eep wizard-installing wizard-done wizard-error drop drop-other
    narrow-700-aur narrow-560-aur narrow-700-aur-review narrow-560-aur-review
    narrow-700-wizard narrow-560-wizard narrow-700-drop narrow-560-drop)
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
