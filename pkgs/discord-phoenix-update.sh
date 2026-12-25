#!/usr/bin/env bash
# Writes the newest stable Discord Phoenix into discord-phoenix.json: address and checksum as Discord publishes them.
set -euo pipefail
json=$(dirname -- "$(realpath -- "$0")")/discord-phoenix.json
new=$(curl -fsS --max-time 30 'https://updates.discord.com/distributions/phoenix/manifests/latest?channel=stable&platform=linux&arch=x64' |
  jq -e 'if .required_modules != [] then error("it needs modules now") else .full end
    | (.host_version | map(tostring) | join(".")) as $v
    | if (.url | test("^https://(stable\\.dl2|dl)\\.discordapp\\.net/distro/phoenix/stable/linux/x64/\($v)/full\\.distro$")) | not
      then error("unexpected address: \(.url)") end
    | if (.package_sha256 | test("^[0-9a-f]{64}$")) | not then error("no checksum") end
    | { version: $v, url, hash: "sha256:\(.package_sha256)" }')
[[ $new != "$(jq . "$json" 2> /dev/null)" ]] || { echo "Discord Phoenix is up to date"; exit 0; }
printf '%s\n' "$new" > "$json"
echo "Discord Phoenix $(jq -r .version "$json")"
