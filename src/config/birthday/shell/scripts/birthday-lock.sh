#!/usr/bin/env bash
# birthday-lock.sh [--instant | --suspend]: locks, and comes back once the session is shut (guard.rs).
exec "${BASH_SOURCE[0]%/*}/shell.sh" secure "$@"
