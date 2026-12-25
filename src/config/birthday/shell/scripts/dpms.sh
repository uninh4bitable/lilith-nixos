#!/usr/bin/env bash
set -euo pipefail
case "${1:-}" in
  on|off) exec lilithctl dpms "$1" ;;
  *) echo "usage: dpms.sh on|off" >&2; exit 1 ;;
esac
