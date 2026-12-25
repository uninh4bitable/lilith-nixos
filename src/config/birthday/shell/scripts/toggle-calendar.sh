#!/usr/bin/env bash
# toggle-calendar.sh [--open]: the calendar.
ask=toggle
[[ "${1:-}" == --open ]] && ask=open
exec "${BASH_SOURCE[0]%/*}/shell.sh" call panel "$ask" calendar
