#!/usr/bin/env bash
# Entry point of Lilith's compiled Super+Shift+I binding.
exec "${BASH_SOURCE[0]%/*}/shell.sh" call caffeine toggle
