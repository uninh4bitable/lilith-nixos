#!/usr/bin/env bash
# Lilith supplies WAYLAND_DISPLAY and LILITH_SOCKET. Drain its status pipe until exit.
set -uo pipefail

cfg="${XDG_CONFIG_HOME:-$HOME/.config}"
shell="$cfg/birthday/shell"

# Lilith kills this script when it exits: that is the moment to end the session's units.
# LILITH_SOCKET and the Mesa-only EGL list (session.sh) are dropped from the user manager so
# nothing started after the session ends inherits a dead compositor socket.
cleanup() {
  systemctl --user stop graphical-session.target
  systemctl --user unset-environment LILITH_SOCKET __EGL_VENDOR_LIBRARY_FILENAMES
  exit 0
}
trap cleanup TERM INT HUP

dbus-update-activation-environment --systemd WAYLAND_DISPLAY DISPLAY XDG_CURRENT_DESKTOP \
  XDG_SESSION_TYPE XDG_SESSION_DESKTOP LILITH_SOCKET LILITH_PALETTE PATH \
  QT_QPA_PLATFORM QT_QPA_PLATFORMTHEME GDK_BACKEND MOZ_ENABLE_WAYLAND ELECTRON_OZONE_PLATFORM_HINT \
  XCURSOR_THEME XCURSOR_SIZE XDG_DATA_DIRS QT_PLUGIN_PATH
# Services (polkit agent, portals) must follow the compositor's EGL choice, or they wake the dGPU.
if [[ -n "${__EGL_VENDOR_LIBRARY_FILENAMES:-}" ]]; then
  dbus-update-activation-environment --systemd __EGL_VENDOR_LIBRARY_FILENAMES
else
  systemctl --user unset-environment __EGL_VENDOR_LIBRARY_FILENAMES
fi

# The user manager outlives a quick log out and in, and would start the units it read back then.
systemctl --user daemon-reload
# A bar stuck at its start limit is reset, then the session target pulls
# graphical-session.target (which refuses a manual start) and its units.
systemctl --user reset-failed birthday.service
systemctl --user try-restart birthday.service
systemctl --user start birthday-session.target
systemctl --user is-enabled --quiet birthday.service && systemctl --user start birthday.service

(sleep 1; exec "$shell/scripts/shell.sh" wall) &
# Keep lock and sleep hooks running even while a client inhibits idle.
systemctl --user start birthday-idle.service
wl-paste --type text --watch cliphist store &
wl-paste --type image --watch cliphist store &
systemctl --user start hyprpolkitagent
command -v fcitx5 >/dev/null && fcitx5 -d --replace >/dev/null 2>&1
command -v thunar >/dev/null && thunar --daemon >/dev/null 2>&1 &

# Drain the status pipe until the compositor goes away (EOF), then clean up.
cat >/dev/null
cleanup
