#!/usr/bin/env bash
# Start the Rofacale session (Lilith + Birthday) from a TTY or a display manager
# (docs/LILITH.md). It is the only graphical session.
set -euo pipefail

PREFIX="${LILITH_PREFIX:-$HOME/.local/opt/lilith}"
CONF="${XDG_CONFIG_HOME:-$HOME/.config}/lilith"

# A display manager keeps no usable record of a failed session (SDDM overwrites its log at the
# next login), so this run and the one before it are logged here.
LOG_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/lilith"
mkdir -p "$LOG_DIR"
[[ -f "$LOG_DIR/session.log" ]] && mv -f "$LOG_DIR/session.log" "$LOG_DIR/session.log.old"
[[ -t 2 ]] && echo "lilith-session: logging to $LOG_DIR/session.log" >&2
exec >"$LOG_DIR/session.log" 2>&1
echo "lilith-session: start $(date -Is)"

if [[ ! -x "$PREFIX/bin/lilith" ]]; then
  echo "lilith-session: $PREFIX/bin/lilith is missing; build it with scripts/lilith/build.sh all" >&2
  exit 1
fi

export PATH="$PREFIX/bin:$HOME/.local/bin:$PATH"
export XDG_CURRENT_DESKTOP=Lilith XDG_SESSION_DESKTOP=lilith XDG_SESSION_TYPE=wayland
export MOZ_ENABLE_WAYLAND=1 ELECTRON_OZONE_PLATFORM_HINT=auto
export QT_QPA_PLATFORM='wayland;xcb' QT_QPA_PLATFORMTHEME=qt6ct
export GDK_BACKEND='wayland,x11' SDL_VIDEODRIVER='wayland,x11' CLUTTER_BACKEND=wayland
# Cursor: Birthday Parasite once it is generated, so other machines keep their default. Lilith,
# Xwayland and every client inherit it; startup.sh passes it to the user manager and D-Bus.
if [[ -f "${XDG_DATA_HOME:-$HOME/.local/share}/icons/Birthday-Parasite/index.theme" ]]; then
  export XCURSOR_THEME=Birthday-Parasite XCURSOR_SIZE=24
fi

# Render and scan out on the boot GPU (the iGPU). A second GPU joins only while a display is
# attached to one of its connectors, so on the internal panel the discrete GPU stays unopened
# and can reach runtime suspend. Card numbers can change between boots, so resolve them here.
drm_devices() {
  local card primary="" status
  local -a extra=()
  for card in /sys/class/drm/card[0-9]*; do
    [[ "${card##*/}" =~ ^card[0-9]+$ ]] || continue
    if [[ "$(cat "$card/device/boot_vga" 2>/dev/null)" == 1 ]]; then
      primary="/dev/dri/${card##*/}"
      continue
    fi
    for status in "$card"-*/status; do
      if [[ -r "$status" && "$(cat "$status")" == connected ]]; then
        extra+=("/dev/dri/${card##*/}")
        break
      fi
    done
  done
  [[ -n "$primary" ]] || return 0
  local IFS=:
  printf '%s\n' "$primary${extra[*]:+:${extra[*]}}"
}

if [[ -z "${WLR_DRM_DEVICES:-}" ]]; then
  devices="$(drm_devices)"
  [[ -n "$devices" ]] && export WLR_DRM_DEVICES="$devices"
fi

# libglvnd loads every EGL vendor in every EGL client, Lilith included, so the NVIDIA driver
# holds the dGPU open even when nothing renders or shows on it and it can never suspend.
# While no output of ours is on an NVIDIA card, EGL is Mesa only; Vulkan, VA-API and
# `prime-run` (GLX) still reach the dGPU (an EGL app: `env -u __EGL_VENDOR_LIBRARY_FILENAMES`).
drm_uses_nvidia() {
  local dev
  local -a list
  IFS=: read -ra list <<< "${WLR_DRM_DEVICES:-}"
  [[ ${#list[@]} -gt 0 ]] || return 0
  for dev in "${list[@]}"; do
    [[ "$(cat "/sys/class/drm/$(basename "$(realpath "$dev")")/device/vendor" 2>/dev/null)" == 0x10de ]] && return 0
  done
  return 1
}
mesa_egl=/usr/share/glvnd/egl_vendor.d/50_mesa.json
if [[ -z "${__EGL_VENDOR_LIBRARY_FILENAMES:-}" && -r "$mesa_egl" ]] && ! drm_uses_nvidia; then
  export __EGL_VENDOR_LIBRARY_FILENAMES="$mesa_egl"
fi

# What Super+D shows above the canvas, by the name of its window, and what starts it.
export LILITH_SPECIAL="com.discord.libdiscord discord-phoenix"

# Host-only additions (other GPUs, debugging): KEY=value lines, kept out of the repo.
if [[ -r "$CONF/session.local" ]]; then
  set -a
  # shellcheck source=/dev/null
  . "$CONF/session.local"
  set +a
fi

# The marker of scripts/parasite.sh sets motion and size, and wins over
# session.local. Never source it as shell code.
if [[ -f "$CONF/parasite" ]] && read -r profile pixels < "$CONF/parasite" &&
    [[ $profile =~ ^(loop|still)$ && $pixels =~ ^(24|48|72|96)$ ]]; then
  icons=${XDG_DATA_HOME:-$HOME/.local/share}/icons
  # A set staged by a session which could not show it. Its target is relative
  # to the icon root, so this rename is what publishes it.
  if staged=$(readlink "$icons/.birthday-parasite/next") && [[ -f $icons/$staged/cursors/default ]]; then
    mv -Tf "$icons/.birthday-parasite/next" "$icons/Birthday-Parasite" || true
  fi
  if [[ -f $icons/Birthday-Parasite/cursors/default ]]; then
    export XCURSOR_THEME=Birthday-Parasite XCURSOR_SIZE="$pixels"
  fi
fi

# The compositor's palette (written by the shell's theme export) is read at start-up.
export LILITH_PALETTE="$CONF/palette"

exec "$PREFIX/bin/lilith" -s "$CONF/startup.sh"
