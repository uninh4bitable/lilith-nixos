#!/usr/bin/env bash
# Puts the theme (config/zen) into the profile that Zen starts with. It is worn from the next start of Zen on.
#   install.sh [--remove] [PROFILE]
# Nothing that is not of this theme is overwritten: with a userChrome.css, userContent.css or user.js of your own it stops.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
from=$(cd "$here/../../config/zen" && pwd)
remove=
[[ "${1:-}" == --remove ]] && { remove=1; shift; }
profile=${1:-}
if [[ -z "$profile" ]]; then
  for home in "${XDG_CONFIG_HOME:-$HOME/.config}/zen" "$HOME/.zen"; do
    [[ -f "$home/profiles.ini" ]] || continue
    # The profile marked as the default one, or else the first.
    path=$(awk -F= '/^\[/ { p = "" } $1 == "Path" { p = $2; if (!first) first = p } $1 == "Default" && $2 == 1 && p { hit = p } END { print hit ? hit : first }' "$home/profiles.ini")
    [[ -n "$path" ]] || continue
    [[ "$path" == /* ]] && profile=$path || profile=$home/$path
    break
  done
fi
[[ -d "$profile" ]] || { echo "no profile of Zen found; start Zen once, or name the folder" >&2; exit 1; }

declare -A to=([userChrome.css]=chrome/userChrome.css [userContent.css]=chrome/userContent.css [user.js]=user.js)
if [[ -n "$remove" ]]; then
  for f in "${!to[@]}"; do cmp -s "$from/$f" "$profile/${to[$f]}" && rm "$profile/${to[$f]}"; done
  rm -rf "$profile/chrome/birthday"
  echo "removed from $profile; what user.js had set stays until it is reset in about:config"
  exit
fi
for f in "${!to[@]}"; do
  [[ ! -s "$profile/${to[$f]}" ]] || cmp -s "$from/$f" "$profile/${to[$f]}" || { echo "$profile/${to[$f]} is not of this theme: left alone, nothing installed" >&2; exit 1; }
done
mkdir -p "$profile/chrome/birthday"
for f in "$from"/birthday/*; do install -m 644 "$f" "$profile/chrome/birthday/"; done
for f in "${!to[@]}"; do install -m 644 "$from/$f" "$profile/${to[$f]}"; done
echo "installed in $profile"
