#!/usr/bin/env bash
# take-screenshot.sh [region|window|screen]: what Lilith's keys for it start.
exec "${BASH_SOURCE[0]%/*}/shell.sh" shot "${1:-region}"
