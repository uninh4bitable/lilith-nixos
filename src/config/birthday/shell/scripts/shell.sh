#!/usr/bin/env bash
# birthday-shell, wherever it is: a service or a key of the compositor may not have ~/.local/bin in
# its PATH. It is told which scripts and which PAM file are its own: those next to this one.
set -euo pipefail
BIRTHDAY_SCRIPTS=$(cd -- "${BASH_SOURCE[0]%/*}" && pwd)
export BIRTHDAY_SCRIPTS
exec "$(command -v birthday-shell || printf '%s' "$HOME/.local/bin/birthday-shell")" "$@"
