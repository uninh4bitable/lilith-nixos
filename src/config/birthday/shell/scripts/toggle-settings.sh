#!/usr/bin/env bash
# toggle-settings.sh [--open] [PAGE]: the settings; a page is opened even if they already are.
ask=toggle
if [[ "${1:-}" == --open ]]; then ask=open; shift; fi
exec "${BASH_SOURCE[0]%/*}/shell.sh" call panel "$ask" settings "$@"
