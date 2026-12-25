#!/usr/bin/env bash
# Opt into Birthday Parasite at next login, or restore the pre-install settings.
# Enabling it again upgrades: a running session keeps its cursor until it ends.
# Never edit session.local, restart a service, or replace an existing theme.
set -euo pipefail
umask 077
icons=${XDG_DATA_HOME:-$HOME/.local/share}/icons
cache=${XDG_CACHE_HOME:-$HOME/.cache}/birthday
conf=${XDG_CONFIG_HOME:-$HOME/.config}/lilith
state=${XDG_STATE_HOME:-$HOME/.local/state}/birthday-parasite
default=$icons/default/index.theme
flag=$conf/parasite
theme=Birthday-Parasite
schema=org.gnome.desktop.interface

atomic_copy() {
  local tmp
  tmp=$(mktemp "$2.XXXXXXXX")
  cp -p "$1" "$tmp"
  mv -Tf "$tmp" "$2"
}

restore() {
  [[ -d $state ]] || { echo "No saved cursor settings" >&2; return 1; }
  if [[ -f $flag ]]; then
    cmp -s "$state/selected" "$flag" || { echo "Cursor selection changed. Keeping it." >&2; return 1; }
    rm -- "$flag"
  fi
  if [[ -f $state/gtk-theme ]]; then
    local current
    current=$(gsettings get "$schema" cursor-theme)
    if [[ $current == "'$theme-A'" || $current == "'$theme-B'" ]]; then
      gsettings set "$schema" cursor-theme "$(cat "$state/gtk-theme")"
    fi
    # One line per size this script or the generator has set.
    if grep -qx "$(gsettings get "$schema" cursor-size)" "$state/size"; then
      gsettings set "$schema" cursor-size "$(cat "$state/gtk-size")"
    fi
  fi
  if [[ ! -L $default ]] && cmp -s "$state/replacement" "$default"; then
    if [[ -f $state/previous ]]; then
      atomic_copy "$state/previous" "$default"
    else
      rm -- "$default"
    fi
  fi
  for name in "$theme-A" "$theme-B"; do
    if [[ $(readlink "$icons/$name" || :) == "$theme" ]]; then
      rm -- "$icons/$name"
    fi
  done
  rm -f -- "$icons"/.birthday-parasite/{next,reload}
  rm -f -- "$state"/{gtk-theme,gtk-size,size,selected,replacement,previous}
  rmdir "$state"
}

case ${1:-} in
  enable)
    profile=${2:-loop}
    size=${3:-24}
    # Whole multiples of the 24 px grid, so every cell stays square.
    [[ $profile =~ ^(loop|still)$ && $size =~ ^(24|48|72|96)$ ]] || exit 2
    if [[ -d $state && -f $flag ]] && cmp -s "$state/selected" "$flag"; then
      birthday-parasite stage "$icons" "$cache/app-theme.json" "$profile"
      grep -qx "$size" "$state/size" || echo "$size" >> "$state/size"
      printf '%s %s\n' "$profile" "$size" > "$state/selected"
      atomic_copy "$state/selected" "$flag"
      echo "Staged $theme ($profile, $size px) for the next Lilith login"
      exit
    fi
    for path in "$flag" "$state" "$icons/$theme-A" "$icons/$theme-B"; do
      [[ ! -e $path && ! -L $path ]] || { echo "$path already exists" >&2; exit 1; }
    done
    [[ ! -L $default && ( ! -e $default || -f $default ) ]] || { echo "Cannot back up $default" >&2; exit 1; }
    birthday-parasite render "$icons" "$cache/app-theme.json" "$profile"
    mkdir -p "$conf" "$icons/default" "$(dirname "$state")"
    mkdir "$state"
    trap 'restore' ERR
    printf '%s %s\n' "$profile" "$size" > "$state/selected"
    printf '%s\n' "$size" > "$state/size"
    printf '[Icon Theme]\nInherits=%s\n' "$theme" > "$state/replacement"
    if [[ -f $default ]]; then cp -p "$default" "$state/previous"; fi
    atomic_copy "$state/replacement" "$default"
    ln -s "$theme" "$icons/$theme-A"
    ln -s "$theme" "$icons/$theme-B"
    if command -v gsettings >/dev/null && gsettings get "$schema" cursor-size > "$state/gtk-size" 2>/dev/null; then
      gsettings get "$schema" cursor-theme > "$state/gtk-theme"
      gsettings set "$schema" cursor-size "$size"
      gsettings set "$schema" cursor-theme "$theme-A"
    fi
    atomic_copy "$state/selected" "$flag"
    trap - ERR
    echo "Selected $theme ($profile, $size px) for the next Lilith login"
    ;;
  rollback)
    restore
    echo "Restored the prior selection. Existing clients can finish using the generated files."
    ;;
  *) echo "usage: $0 enable [loop|still] [24|48|72|96] | rollback" >&2; exit 2 ;;
esac
