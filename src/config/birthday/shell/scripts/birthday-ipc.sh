#!/usr/bin/env bash
# birthday-ipc.sh PANEL | open PANEL | close | launcher-query TEXT: what the keys ask the shell for.
exec "${BASH_SOURCE[0]%/*}/shell.sh" call cmd "$@"
