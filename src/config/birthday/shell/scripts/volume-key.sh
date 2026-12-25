#!/usr/bin/env bash
# volume-key.sh up|down: what the keys of the volume start.
exec "${BASH_SOURCE[0]%/*}/shell.sh" volume "$@"
