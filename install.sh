#!/usr/bin/env bash
# Lilith and Birthday: installer for a minimal NixOS.
#
# Run it as your normal user, on the installed minimal system, with network. It takes the disks as they are and formats
# nothing. NixOS builds the whole system from this repository before anything changes; the minimal one stays in the boot
# menu. Safe to run again: what is built already is not built twice.
#
#   ./install.sh             asks two things, then installs
#   ./install.sh --dry-run   the checks and what would be done; changes nothing
#   ./install.sh --yes       takes the defaults, asks nothing
#   ./install.sh --offline   does not look for the network: everything is in the Nix store already
set -Eeuo pipefail

HOST=victus
REPO=$(dirname -- "$(realpath -- "${BASH_SOURCE[0]}")")
DEST=$HOME/Projects/lilith-nixos # where `rebuild` and `upd` look for it
LOG=${XDG_STATE_HOME:-$HOME/.local/state}/lilith-nixos/install.log

DRY=0 YES=0 OFFLINE=0
while (($#)); do
  case $1 in
    -n | --dry-run) DRY=1 ;;
    -y | --yes) YES=1 ;;
    --offline) OFFLINE=1 ;;
    -h | --help) sed -n '2,12s/^# \{0,1\}//p' "$0"; exit 0 ;;
    *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
  esac
  shift
done

if [[ -t 1 && -z ${NO_COLOR:-} ]]; then
  R=$'\e[38;5;161m' RD=$'\e[38;5;88m' G=$'\e[32m' Y=$'\e[33m' D=$'\e[2m' B=$'\e[1m' O=$'\e[0m'
else
  R='' RD='' G='' Y='' D='' B='' O=''
fi
log() { if ((!DRY)); then printf '%s %s\n' "$(date +%T)" "$*" >> "$LOG"; fi; }
say() { printf '  %s\n' "$*"; log "$*"; }
ok() { printf '  %s✓%s %s\n' "$G" "$O" "$*"; log "ok $*"; }
warn() { printf '  %s!%s %s\n' "$Y" "$O" "$*"; log "warn $*"; }
die() { printf '%serror:%s %s\n' "$R" "$O" "$*" >&2; log "error $*"; exit 1; }
phase() { printf '\n%s%s━━ %s · %s%s\n' "$B" "$RD" "$1" "$2" "$O"; log "== $1 $2"; }
run() { printf '  %s$ %s%s\n' "$D" "$*" "$O"; log "\$ $*"; if ((!DRY)); then "$@"; fi; }
ask() { # question default -> the answer
  local a=''
  if ((!YES && !DRY)) && [[ -t 0 ]]; then read -r -p "  $B?$O $1 [$2] " a; fi
  printf '%s' "${a:-$2}"
}
trap 'die "failed at line $LINENO: $BASH_COMMAND. Nothing was switched; run it again once it is solved"' ERR
((DRY)) || mkdir -p "$(dirname "$LOG")"

printf '%s\n   ╻  ╻╻  ╻╺┳╸╻ ╻\n   ┃  ┃┃  ┃ ┃ ┣━┫\n   ┗━╸╹┗━╸╹ ╹ ╹ ╹%s\n%s   Lilith and Birthday on NixOS%s\n' "$R" "$O" "$D" "$O"

# ------------------------------------------------------------------
phase 1 preflight
((EUID != 0)) || die "run it as your normal user, not as root: sudo is asked for when it is needed"
[[ -e /etc/NIXOS ]] || die "this is not NixOS"
[[ $(findmnt -no FSTYPE /) != tmpfs ]] || die "this is the installation medium: install the minimal system, start it, and run this there"
[[ $(uname -m) == x86_64 ]] || die "x86_64 only"
(($(id -u) == 1000)) || die "run it as the first user of the system (uid 1000), not as $(id -un)"
[[ -d /sys/firmware/efi ]] || die "the system has to start through UEFI"
[[ $(findmnt -no FSTYPE /boot) == vfat ]] || die "the EFI partition has to be mounted at /boot"
ok "NixOS $(nixos-version 2> /dev/null | cut -d' ' -f1), UEFI"
mb() { df --output=avail -BM "$1" | tail -n1 | tr -dc 0-9; }
(($(mb /nix) >= 30000)) || die "30 GB free are needed for /nix, there are $(($(mb /nix) / 1000))"
(($(mb /boot) >= 250)) || die "250 MB free are needed on the EFI partition, there are $(mb /boot)"
ok "space: $(($(mb /nix) / 1000)) GB for the system, $(mb /boot) MB on the EFI partition"
[[ $REPO -ef $DEST || ! -e $DEST ]] || die "there is another copy in $DEST: run that one, or move it away"
if ((!OFFLINE)); then
  curl -fsS --max-time 15 -o /dev/null https://cache.nixos.org/nix-cache-info || die "no network (cache.nixos.org did not answer): connect with nmtui"
  ok "network"
fi

# ------------------------------------------------------------------
phase 2 hardware
pci() { cat "/sys/bus/pci/devices/$1/vendor" 2> /dev/null || true; }
if [[ $(pci 0000:00:02.0) == 0x8086 && $(pci 0000:01:00.0) == 0x10de ]]; then
  ok "Intel graphics for the screen, NVIDIA asleep until it is asked for (prime-run)"
else
  warn "the graphics are not those of the laptop that hosts/$HOST/default.nix is written for: look at it before you restart"
fi
if [[ -f /etc/nixos/hardware-configuration.nix ]]; then
  ok "disks: as in /etc/nixos/hardware-configuration.nix"
else
  warn "no /etc/nixos/hardware-configuration.nix: it will be made from what is mounted now"
fi

# ------------------------------------------------------------------
phase 3 "this machine"
zone=$(readlink /etc/localtime 2> /dev/null | sed -n 's|.*/zoneinfo/||p' || true)
name=$(ask "Name of this machine" "$(< /proc/sys/kernel/hostname)")
[[ $name =~ ^[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?$ ]] || die "'$name' is no host name"
zone=$(ask "Time zone, as in America/New_York" "${zone:-UTC}")
[[ $zone =~ ^[A-Za-z0-9_+/-]+$ && -e /etc/zoneinfo/$zone ]] || die "'$zone' is no time zone"
say "user $(id -un), machine $name, time zone $zone"
if ((!DRY)); then
  [[ $(ask "Start the installation?" yes) =~ ^[Yy] ]] || { say "nothing was changed"; exit 0; }
  sudo -n true 2> /dev/null || sudo -v || die "$(id -un) needs sudo: the group wheel and, without a terminal to type the password in, security.sudo.wheelNeedsPassword = false"
  # So that it does not ask again in the middle of the build.
  (while sleep 50; do sudo -n -v 2> /dev/null && kill -0 "$$" 2> /dev/null || exit 0; done) &
  trap 'kill %1 2> /dev/null || true' EXIT
  if [[ ! $REPO -ef $DEST ]]; then mkdir -p "$HOME/Projects" && cp -a "$REPO" "$DEST"; fi
  # Of this machine only: neither file is in git.
  here=$DEST/hosts/$HOST
  if [[ -f /etc/nixos/hardware-configuration.nix ]]; then
    cat /etc/nixos/hardware-configuration.nix > "$here/hardware-configuration.nix"
  else
    # shellcheck disable=SC2024  # the file is the user's
    sudo nixos-generate-config --show-hardware-config > "$here/hardware-configuration.nix"
  fi
  printf '{ user = "%s"; hostName = "%s"; timeZone = "%s"; }\n' "$(id -un)" "$name" "$zone" > "$here/machine.nix"
fi
ok "the repository stays in ${DEST/#$HOME/\~}"

# ------------------------------------------------------------------
phase 4 system
say "what nixpkgs has is downloaded, the rest is compiled here: Lilith, Birthday, the NVIDIA module"
offline=()
if ((OFFLINE)); then offline=(--offline); fi
run sudo nixos-rebuild boot --install-bootloader "${offline[@]}" --flake "path:$DEST#$HOST"
if ((DRY)); then printf '\n  Nothing was changed. Run ./install.sh to install.\n'; exit 0; fi

# ------------------------------------------------------------------
phase 5 verification
new=$(readlink -f /nix/var/nix/profiles/system)
for p in lilith birthday-shell; do [[ -x $new/sw/bin/$p ]] || die "$p is not in the new system"; done
[[ -e $new/etc/systemd/system/display-manager.service ]] || die "the new system has no login screen"
sudo test -e /boot/EFI/systemd/systemd-bootx64.efi || die "the boot loader is not on the EFI partition"
ok "Lilith, Birthday, the login screen and the boot loader are in place"

printf '\n  %sInstalled.%s Restart, and log in with the password you have now.\n' "$B" "$O"
printf '  If something is wrong, the minimal system is the older entry of the boot menu.\n  %slog: %s%s\n' "$D" "${LOG/#$HOME/\~}" "$O"
