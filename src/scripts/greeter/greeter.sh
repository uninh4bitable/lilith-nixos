#!/usr/bin/env bash
# The birthday SDDM login (docs/GREETER.md).
#   install             check, back up, install the theme (with Gallant and the cursor), the shared
#                       data dir and the SDDM conf; remove material-you, its conf, SDDM's QML cache
#                       and the three Qt5 packages only it used; then write the login's data as you
#   uninstall           remove what install put in place (fixed paths only)
#   rollback [ID|last]  restore material-you and the Qt5 packages from a backup, then uninstall
#                       ("last": the newest backup with something to restore)
#   status              what is installed
#   shaders             recompile the theme's shaders (the flags of make shaders)
# System changes run as root in one pkexec prompt per action. Nothing restarts SDDM: the new login
# shows at the next logout or reboot. Root never reads your files: what it installs arrives as a
# tar stream on stdin, made as you. Env: GREETER_ROOT prefixes every system path (tests),
# GREETER_PACMAN replaces pacman, GREETER_PCI the PCI devices, DOTFILES_TEST=1 runs the root part without pkexec and skips the
# check that the sddm user can read the files.
set -euo pipefail

SELF=$(realpath -- "${BASH_SOURCE[0]}")
SRC=$(cd -- "$(dirname -- "$SELF")/../.." && pwd -P)
ROOT=${GREETER_ROOT:-}
PACMAN=${GREETER_PACMAN:-pacman}
PCI=${GREETER_PCI:-/sys/bus/pci/devices}
QSB=${GREETER_QSB:-/usr/lib/qt6/bin/qsb}
QSB_FLAGS=(--glsl "100 es,120,150" --hlsl 50 --msl 12)

ID=birthday
THEMES=$ROOT/usr/share/sddm/themes
THEME_DIR=$THEMES/$ID
OLD_THEME=$THEMES/material-you
CONF_DIR=$ROOT/etc/sddm.conf.d
CONF=$CONF_DIR/10-birthday.conf
OLD_CONF=$CONF_DIR/10-material-you.conf
DATA_DIR=$ROOT/var/lib/birthday-greeter
SDDM_CACHE=$ROOT/var/lib/sddm/.cache
PKG_CACHE=$ROOT/var/cache/pacman/pkg
CURSOR=Birthday-Parasite
CURSOR_DIR=$ROOT/usr/share/icons/$CURSOR
# What programs without XCURSOR_THEME follow, root's included. pacman keeps edits to it.
CURSOR_DEFAULT=$ROOT/usr/share/icons/default/index.theme
MARKER=.birthday-greeter
QT5=(qt5-quickcontrols qt5-quickcontrols2 qt5-graphicaleffects)
WORK='' OWNED_DIR='' OWNER=''
# A backup root wrote is handed to you even when a step fails.
cleanup() {
  if [[ -n "$OWNED_DIR" ]]; then chown -R -- "$OWNER" "$OWNED_DIR" || true; fi
  if [[ -n "$WORK" ]]; then rm -rf -- "$WORK"; fi
}
trap cleanup EXIT

say() { printf 'greeter: %s\n' "$*"; }
# Point the system's default cursor from one theme to another, if it names the first.
default_cursor() {
  if grep -qx "Inherits=$1" -- "$CURSOR_DEFAULT" 2> /dev/null; then sed -i "s/^Inherits=$1\$/Inherits=$2/" -- "$CURSOR_DEFAULT"; fi
}
warn() { printf 'greeter: warning: %s\n' "$*" >&2; }
die() { printf 'greeter: %s\n' "$*" >&2; exit 1; }

data_home() { printf '%s' "${XDG_DATA_HOME:-$HOME/.local/share}"; }
# Kept apart from dotfiles/backups, which rollback.sh and doctor.sh read as their own.
backups() { printf '%s/dotfiles/greeter-backups' "${XDG_STATE_HOME:-$HOME/.local/state}"; }

# The Qt5 packages go only when removing them takes nothing else along. Prints the removable set.
qt5_removable() {
  local installed=() p listed
  for p in "${QT5[@]}"; do
    "$PACMAN" -Qq "$p" > /dev/null 2>&1 && installed+=("$p")
  done
  ((${#installed[@]})) || return 0
  listed=$("$PACMAN" -Rsp --print-format '%n' "${installed[@]}" 2> /dev/null | sort) || listed=''
  if [[ "$listed" == "$(printf '%s\n' "${installed[@]}" | sort)" ]]; then
    printf '%s\n' "${installed[@]}"
  else
    warn "removing ${installed[*]} would take other packages along: they stay"
  fi
}

# ---------------------------------------------------------------- as you

# A stale .qsb would draw the old effect: each must match a fresh compile of its .frag. Without
# qsb (qt6-shadertools is a dev package) the committed .qsb files, which validate.sh keeps
# current, are used as they are.
check_shaders() {
  local f n=0
  if [[ ! -x "$QSB" ]]; then
    warn "no qsb (qt6-shadertools): shaders not checked against their sources"
    return 0
  fi
  while IFS= read -r -d '' f; do
    n=$((n + 1))
    [[ -f "$f.qsb" ]] || die "missing ${f#"$SRC"/}.qsb (run: $0 shaders)"
    "$QSB" "${QSB_FLAGS[@]}" -o "$WORK/check.qsb" "$f" > /dev/null || die "qsb failed on ${f#"$SRC"/}"
    cmp -s "$WORK/check.qsb" "$f.qsb" || die "${f#"$SRC"/}.qsb is stale (run: $0 shaders)"
  done < <(find "$SRC/greeter" -name '*.frag' -print0)
  rm -f -- "$WORK/check.qsb"
  ((n > 0)) || die "no shaders under greeter/"
}

# What root installs, read as you: the theme (without fonts/), the conf template, Gallant with
# its LICENSE and the cursor theme (cursors/ with its links resolved, index.theme, cursor.theme;
# not the archives and scripts that ship beside them).
make_payload() {
  local dir=$1 fonts cursor f
  fonts="$(data_home)/fonts/gallant"
  cursor="$(data_home)/icons/$CURSOR"
  mkdir -p -- "$dir/theme" "$dir/fonts"
  tar -C "$SRC/greeter/$ID" --exclude=./fonts -cf - . | tar -C "$dir/theme" -xf -
  cp -- "$SRC/greeter/10-birthday.conf" "$dir/sddm.conf"
  if [[ -f "$fonts/GallantRasterTerm.ttf" && -f "$fonts/LICENSE" ]]; then
    cp -L -- "$fonts/GallantRasterTerm.ttf" "$fonts/LICENSE" "$dir/fonts/"
  else
    warn "Gallant not found in $fonts: the login uses the system monospace"
  fi
  if [[ -d "$cursor/cursors" ]]; then
    mkdir -p -- "$dir/cursor"
    cp -RL -- "$cursor/cursors" "$dir/cursor/"
    for f in index.theme cursor.theme; do
      if [[ -f "$cursor/$f" ]]; then cp -L -- "$cursor/$f" "$dir/cursor/"; fi
    done
  else
    say "no $CURSOR cursor in $(data_home)/icons: SDDM keeps its cursor"
  fi
}

as_root() {
  local action=$1 backup=${2:--}
  if [[ "${DOTFILES_TEST:-}" == 1 ]]; then
    "$SELF" --root "$action" "$(id -un)" "$HOME" "$backup"
  else
    say "a password dialog asks for admin rights ($action)"
    pkexec "$SELF" --root "$action" "$(id -un)" "$HOME" "$backup"
  fi
}

# The login's palette, settings and ASCII data, written as you (the data dir is yours).
export_data() {
  local py
  py="${XDG_CONFIG_HOME:-$HOME/.config}/birthday/shell/scripts/apply-app-theme.py"
  grep -q -- '--greeter' "$py" 2> /dev/null || py="$SRC/config/birthday/shell/scripts/apply-app-theme.py"
  if ! BIRTHDAY_GREETER_DIR="$DATA_DIR" python3 "$py" --greeter; then
    warn "no login data yet: the login shows Crimson Red until the shell exports a theme"
  fi
}

install_greeter() {
  local backup
  [[ -f "$SRC/greeter/$ID/Main.qml" && -f "$SRC/greeter/10-birthday.conf" ]] || die "theme sources missing in $SRC/greeter"
  WORK=$(mktemp -d)
  check_shaders
  mkdir -p -- "$(backups)"
  backup="$(backups)/$(date +%Y%m%dT%H%M%S)-$$"
  make_payload "$WORK/payload"
  tar -C "$WORK/payload" -cf - . | as_root install "$backup"
  say "backup: $backup"
  export_data
  "$PACMAN" -Qk sddm > /dev/null 2>&1 || warn "pacman -Qk sddm reports missing files"
  status
  say "the new login shows at the next logout or reboot"
}

uninstall_greeter() {
  as_root uninstall < /dev/null
}

# The one named, or the newest that holds material-you, else the newest that lists packages (an
# install that stopped before removing them leaves a later backup with the packages alone).
find_backup() {
  local id=$1 dir fallback=''
  if [[ "$id" == last ]]; then
    while IFS= read -r dir; do
      if [[ -f "$dir/material-you.tar" ]]; then
        printf '%s' "$dir"
        return 0
      fi
      if [[ -z "$fallback" && -s "$dir/packages.txt" ]]; then fallback=$dir; fi
    done < <(find "$(backups)" -mindepth 1 -maxdepth 1 -type d 2> /dev/null | sort -rV)
    [[ -n "$fallback" ]] || die "no backup with something to restore in $(backups)"
    printf '%s' "$fallback"
    return 0
  fi
  [[ "$id" =~ ^[0-9T]+-[0-9]+$ && -d "$(backups)/$id" ]] || die "no such backup: $id"
  printf '%s' "$(backups)/$id"
}

rollback_greeter() {
  local backup files=() f
  backup=$(find_backup "$1")
  for f in material-you.tar packages.txt; do
    if [[ -f "$backup/$f" ]]; then files+=("$f"); fi
  done
  ((${#files[@]})) || die "nothing to restore in $backup"
  say "restoring from $backup"
  tar -C "$backup" -cf - -- "${files[@]}" | as_root rollback "$backup"
}

status() {
  local f
  if [[ -f "$THEME_DIR/Main.qml" ]]; then say "theme:      $THEME_DIR"; else say "theme:      not installed"; fi
  if [[ -f "$THEME_DIR/fonts/GallantRasterTerm.ttf" ]]; then say "font:       Gallant"; else say "font:       system monospace"; fi
  if [[ -f "$CONF" ]]; then say "conf:       $(grep -h -E '^(Current|CursorTheme)=' "$CONF" | paste -sd' ')"; else say "conf:       none"; fi
  if grep -qx 'DisplayServer=wayland' "$CONF" 2> /dev/null; then say "display:    wayland (weston kiosk)"; else say "display:    x11"; fi
  if [[ -d "$DATA_DIR" ]]; then
    f=$(find "$DATA_DIR" -maxdepth 1 -type f \( -name '*.png' -o -name 'theme.conf.user' \) -printf '%f\n' | sort | paste -sd' ')
    say "data:       ${f:-empty (Crimson Red until the next export)}"
  else
    say "data:       no $DATA_DIR"
  fi
  if [[ -e "$CURSOR_DIR/$MARKER" ]]; then say "cursor:     $CURSOR"; else say "cursor:     SDDM's"; fi
  if [[ -e "$OLD_THEME" || -e "$OLD_CONF" ]]; then say "material-you: present"; else say "material-you: removed"; fi
  f=$(for p in "${QT5[@]}"; do "$PACMAN" -Qq "$p" 2> /dev/null || true; done | paste -sd' ')
  say "qt5:        ${f:-removed}"
}

shaders() {
  local f
  [[ -x "$QSB" ]] || die "qsb not found (qt6-shadertools)"
  while IFS= read -r -d '' f; do
    "$QSB" "${QSB_FLAGS[@]}" -o "$f.qsb.new" "$f" > /dev/null || { rm -f -- "$f.qsb.new"; die "qsb failed on $f"; }
    if cmp -s "$f.qsb.new" "$f.qsb"; then
      rm -f -- "$f.qsb.new"
    else
      mv -f -- "$f.qsb.new" "$f.qsb"
      say "rebuilt ${f#"$SRC"/}.qsb"
    fi
  done < <(find "$SRC/greeter" -name '*.frag' -print0)
}

# ---------------------------------------------------------------- as root

# Unpacks the stream on stdin into a private dir; only plain files and dirs are accepted.
unpack_stdin() {
  WORK=$(mktemp -d)
  tar -C "$WORK" --no-same-owner --no-same-permissions -xf - || die "unreadable payload"
  [[ -z "$(find "$WORK" ! -type f ! -type d -print -quit)" ]] || die "the payload holds links or special files"
}

# Only comments and the two [Theme] lines may reach /etc/sddm.conf.d.
conf_ok() {
  ! grep -v -x -E '[[:space:]]*(#.*)?|\[Theme\]|Current=birthday' -- "$1" > /dev/null
}

new_backup() {
  local dir=$1 user=$2 parent
  [[ "$dir" == /* && "$dir" != *..* ]] || die "bad backup path: $dir"
  parent=$(dirname -- "$dir")
  [[ -d "$parent" && ! -L "$parent" && "$(stat -c %U -- "$parent")" == "$user" ]] || die "bad backup dir: $parent"
  mkdir -m700 -- "$dir"
}

# Swaps a freshly built dir in place of the old one.
swap_in() {
  local new=$1 dest=$2
  chmod -R u=rwX,go=rX -- "$new"
  rm -rf -- "$dest"
  mv -- "$new" "$dest"
}

root_install() {
  local user=$1 group=$2 backup=$3 saved=() pkgs=() p v f cursor=0 bad=0
  unpack_stdin
  [[ -f "$WORK/theme/Main.qml" && -f "$WORK/theme/metadata.desktop" ]] || die "the payload has no theme"
  conf_ok "$WORK/sddm.conf" || die "greeter/10-birthday.conf holds more than [Theme] Current=birthday"
  [[ ! -L "$DATA_DIR" ]] || die "$DATA_DIR is a symlink: refusing"
  new_backup "$backup" "$user"
  OWNED_DIR=$backup OWNER="$user:$group"
  step() { printf '%s %s\n' "$(date -Is)" "$*" >> "$backup/steps.log"; say "$*"; }

  # 1. What goes away, for rollback.
  [[ -e "$OLD_THEME" ]] && saved+=("${OLD_THEME#"$ROOT"/}")
  [[ -e "$OLD_CONF" ]] && saved+=("${OLD_CONF#"$ROOT"/}")
  if ((${#saved[@]})); then
    tar -C "$ROOT/" -cf "$backup/material-you.tar" -- "${saved[@]}"
    step "backed up ${saved[*]}"
  fi
  if [[ -d "$SDDM_CACHE" ]]; then
    find "$SDDM_CACHE" -mindepth 1 -printf '%P\n' > "$backup/sddm-cache.list"
  fi
  mapfile -t pkgs < <(qt5_removable)
  for p in "${pkgs[@]}"; do
    v=$("$PACMAN" -Q "$p" | cut -d' ' -f2)
    f=$(find "$PKG_CACHE" -maxdepth 1 -name "$p-$v-*.pkg.tar.*" ! -name '*.sig' -printf '%f\n' 2> /dev/null | head -n1) || f=''
    printf '%s %s %s\n' "$p" "$v" "${f:--}" >> "$backup/packages.txt"
  done

  # 2. The theme, swapped in whole: Gallant in fonts/, the link to the shared data.
  install -d -m755 -- "$THEMES"
  rm -rf -- "$THEME_DIR.new"
  install -d -m755 -- "$THEME_DIR.new"
  cp -R -- "$WORK/theme/." "$THEME_DIR.new/"
  if [[ -f "$WORK/fonts/GallantRasterTerm.ttf" ]]; then
    install -d -m755 -- "$THEME_DIR.new/fonts"
    install -m644 -- "$WORK/fonts/GallantRasterTerm.ttf" "$WORK/fonts/LICENSE" "$THEME_DIR.new/fonts/"
  fi
  ln -sfn -- "$DATA_DIR/theme.conf.user" "$THEME_DIR.new/theme.conf.user"
  swap_in "$THEME_DIR.new" "$THEME_DIR"
  step "installed $THEME_DIR"

  # 3. The shared data dir: yours, so the shell can refresh the login without root.
  install -d -o "$user" -g "$group" -m755 -- "$DATA_DIR"
  step "data dir $DATA_DIR (owner $user)"

  # 4. The cursor, unless something else owns that name.
  if [[ -d "$WORK/cursor" ]]; then
    if [[ -e "$CURSOR_DIR" && ! -e "$CURSOR_DIR/$MARKER" ]]; then
      warn "$CURSOR_DIR is not ours: left as it is"
    else
      rm -rf -- "$CURSOR_DIR.new"
      install -d -m755 -- "$CURSOR_DIR.new"
      cp -R -- "$WORK/cursor/." "$CURSOR_DIR.new/"
      : > "$CURSOR_DIR.new/$MARKER"
      swap_in "$CURSOR_DIR.new" "$CURSOR_DIR"
      step "installed the $CURSOR cursor"
      default_cursor Adwaita "$CURSOR"
      # Themes an earlier version of this script put there.
      for f in "$ROOT"/usr/share/icons/*/"$MARKER"; do
        [[ -e "$f" && "${f%/*}" != "$CURSOR_DIR" ]] || continue
        rm -rf -- "${f%/*}"
        step "removed ${f%/*}"
      done
    fi
    cursor=1
  fi

  # 5. The conf. The login runs on Wayland under weston's kiosk shell, which SDDM starts with the
  # greeter and which ends with it, so no display server is left running behind the session (an
  # X11 greeter leaves its Xorg up). Without weston it stays on X11 rather than a blank screen.
  # Wayland comes first so the cursor lines still land in [Theme].
  # weston 16.0.93 takes the first EGL vendor, NVIDIA's, even when another GPU drives the screen, and
  # then cannot enable any output (a black login). There it gets Mesa's EGL only.
  local wayland=0 egl='' gpu
  for gpu in "$PCI"/*/; do
    [[ "$(cat -- "$gpu/boot_vga" 2> /dev/null)" == 1 && "$(cat -- "$gpu/vendor")" != 0x10de ]] || continue
    egl='/usr/bin/env __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json '
  done
  "$PACMAN" -Qq weston > /dev/null 2>&1 || "$PACMAN" -S --needed --noconfirm weston || true
  if "$PACMAN" -Qq weston > /dev/null 2>&1; then wayland=1; else warn "weston missing: the login stays on X11"; fi
  install -d -m755 -- "$CONF_DIR"
  {
    if ((wayland)); then
      printf '[General]\nDisplayServer=wayland\n\n[Wayland]\nCompositorCommand=%sweston --shell=kiosk\n\n' "$egl"
    fi
    cat -- "$WORK/sddm.conf"
    if ((cursor)); then printf 'CursorTheme=%s\nCursorSize=24\n' "$CURSOR"; fi
  } > "$CONF.new"
  chmod 644 -- "$CONF.new"
  mv -- "$CONF.new" "$CONF"
  step "wrote $CONF"

  # 6. material-you, its conf and SDDM's QML cache (it rebuilds itself).
  rm -rf -- "$OLD_THEME" "$OLD_CONF" "$SDDM_CACHE"
  step "removed material-you, its conf and SDDM's QML cache"
  if ((${#pkgs[@]})); then
    "$PACMAN" -Rns --noconfirm "${pkgs[@]}"
    step "removed ${pkgs[*]}"
  fi

  # 7. SDDM runs the greeter as the sddm user: it must read every file.
  if [[ "${DOTFILES_TEST:-}" != 1 ]]; then
    while IFS= read -r -d '' f; do
      runuser -u sddm -- test -r "$f" || { warn "sddm cannot read $f"; bad=1; }
    done < <(find "$THEME_DIR" "$CURSOR_DIR" -type f -print0 2> /dev/null)
    ((bad == 0)) || die "the sddm user cannot read some files"
    step "the sddm user reads every file"
  fi
}

root_uninstall() {
  rm -rf -- "$THEME_DIR" "$CONF" "$DATA_DIR"
  if [[ -e "$CURSOR_DIR/$MARKER" ]]; then
    rm -rf -- "$CURSOR_DIR"
    default_cursor "$CURSOR" Adwaita
  fi
  say "removed $THEME_DIR, $CONF and $DATA_DIR"
}

# Reinstalls the Qt5 packages from the repos, else from pacman's own cache (never from your
# backup dir), then restores material-you from the backup's tar (checked member by member) and
# removes this theme. The packages go first: if they cannot come back, nothing changes.
root_rollback() {
  local names=() files=() p v f allowed members types
  unpack_stdin
  allowed='(usr/share/sddm/themes/material-you(/.*)?|etc/sddm\.conf\.d/10-material-you\.conf)'
  if [[ -f "$WORK/material-you.tar" ]]; then
    members=$(tar -tf "$WORK/material-you.tar") || die "unreadable material-you.tar"
    types=$(tar -tvf "$WORK/material-you.tar" | cut -c1) || die "unreadable material-you.tar"
    if grep -q -v -x -E "$allowed" <<< "$members" || grep -q -E '(^|/)\.\.(/|$)' <<< "$members" \
      || [[ -n "$(tr -d -- '-d\n' <<< "$types")" ]]; then
      die "material-you.tar holds unexpected entries: nothing restored"
    fi
  fi
  if [[ -f "$WORK/packages.txt" ]]; then
    while read -r p v f; do
      [[ " ${QT5[*]} " == *" $p "* ]] || continue
      names+=("$p")
      if [[ "$f" != - && "$f" != */* && -f "$PKG_CACHE/$f" ]]; then files+=("$PKG_CACHE/$f"); fi
    done < "$WORK/packages.txt"
    if ((${#names[@]})); then
      if ! "$PACMAN" -S --needed --noconfirm "${names[@]}"; then
        ((${#files[@]})) || die "could not reinstall ${names[*]}: nothing restored"
        "$PACMAN" -U --needed --noconfirm "${files[@]}" || die "could not reinstall ${names[*]}: nothing restored"
      fi
      say "reinstalled ${names[*]}"
    fi
  fi
  if [[ -f "$WORK/material-you.tar" ]]; then
    tar -C "$ROOT/" --no-same-owner -xf "$WORK/material-you.tar"
    say "restored material-you and its conf"
  fi
  root_uninstall
}

root_main() {
  local action=$1 user=$2 backup=$4
  if [[ "${DOTFILES_TEST:-}" != 1 ]]; then
    ((EUID == 0)) || die "--root must run as root"
    [[ -n "${PKEXEC_UID:-}" && "$(id -u -- "$user")" == "$PKEXEC_UID" ]] || die "--root only runs through pkexec, for its caller"
  fi
  case $action in
    install) root_install "$user" "$(id -gn -- "$user")" "$backup" ;;
    uninstall) root_uninstall ;;
    rollback) root_rollback ;;
    *) die "--root: unknown action: $action" ;;
  esac
}

usage() { sed -n '2,15p' "$SELF" | sed 's/^# \{0,1\}//'; }

case ${1:-} in
  --root) shift; [[ $# -eq 4 ]] || die "--root ACTION USER HOME BACKUP"; root_main "$@" ;;
  install) install_greeter ;;
  uninstall) uninstall_greeter ;;
  rollback) rollback_greeter "${2:-last}" ;;
  status) status ;;
  shaders) shaders ;;
  -h | --help) usage ;;
  *) usage >&2; exit 2 ;;
esac
