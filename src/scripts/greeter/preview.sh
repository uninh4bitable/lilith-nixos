#!/usr/bin/env bash
# Frames of the login theme (greeter/birthday) in one colour theme, drawn in the headless
# Lilith sandbox (scripts/lilith/sandbox.sh) with stand-ins for SDDM (tests/greeter/harness).
#   scripts/greeter/preview.sh <theme-id> <out-dir> [--wallpaper PATH]
# <theme-id> as scripts/greeter/palettes.py lists them; the wallpaper defaults to the one of the
# shell's last export. <out-dir> gets intro-0200.png intro-0600.png intro-1000.png rest.png
# typing.png error-0100.png granted.png, frames.txt (frames drawn in 3 s at rest), match.txt (the
# share of pixels of rest.png within 1% of raster.png outside the boxes and the strip), theme/ (the
# theme as greeter.sh installs it, with Gallant), data/ (the login's data for that theme) and the
# logs. A sandbox this script starts is stopped at the end.
set -euo pipefail

SRC=$(cd -- "$(dirname -- "$(realpath -- "${BASH_SOURCE[0]}")")/../.." && pwd -P)
SANDBOX_SH=$SRC/scripts/lilith/sandbox.sh
QML=/usr/lib/qt6/bin/qml
FRAMES=(intro-0200 intro-0600 intro-1000 rest typing error-0100 granted)
started=0

die() { printf 'preview: %s\n' "$*" >&2; exit 1; }
stop_sandbox() { if ((started)); then "$SANDBOX_SH" stop; fi; }

[[ $# -ge 2 ]] || { sed -n '2,8p' "$0" >&2; exit 2; }
theme=$1 out=$2
shift 2
wallpaper=''
while (($#)); do
  case $1 in
    --wallpaper) [[ $# -ge 2 ]] || die "--wallpaper PATH"; wallpaper=$2; shift 2 ;;
    *) die "unknown argument: $1" ;;
  esac
done
if [[ -z "$wallpaper" ]]; then
  wallpaper=$(jq -r '.raster.wallpaper // empty' "${XDG_CACHE_HOME:-$HOME/.cache}/birthday/app-theme.json" 2> /dev/null) || wallpaper=''
fi
[[ -n "$wallpaper" && -f "$wallpaper" ]] || die "no wallpaper: give --wallpaper PATH"
[[ -x "$QML" ]] || die "no qml runtime (qt6-declarative)"

mkdir -p -- "$out/data"
out=$(realpath -- "$out")
rm -rf -- "$out/theme"
mkdir -p -- "$out/theme/fonts"
tar -C "$SRC/greeter/birthday" --exclude=./fonts -cf - . | tar -C "$out/theme" -xf -
fonts="${XDG_DATA_HOME:-$HOME/.local/share}/fonts/gallant"
if [[ -f "$fonts/GallantRasterTerm.ttf" ]]; then
  cp -L -- "$fonts/GallantRasterTerm.ttf" "$out/theme/fonts/"
else
  printf 'preview: no Gallant in %s: the frames use the system monospace\n' "$fonts" >&2
fi
rm -f -- "$out/frames.txt" "$out/match.txt"
for f in "${FRAMES[@]}"; do rm -f -- "$out/$f.png"; done
python3 "$SRC/scripts/greeter/palettes.py" "$theme" --payload --wallpaper "$wallpaper" > "$out/payload.json"
BIRTHDAY_GREETER_DIR="$out/data" python3 "$SRC/config/birthday/shell/scripts/apply-app-theme.py" \
  --greeter-from "$out/payload.json" > "$out/export.log" 2>&1 || die "the export failed (see $out/export.log)"

if ! "$SANDBOX_SH" env > /dev/null 2>&1; then
  "$SANDBOX_SH" start > "$out/sandbox.log" 2>&1 || die "the sandbox did not start (see $out/sandbox.log)"
  started=1
fi
trap stop_sandbox EXIT
"$SANDBOX_SH" run env QML_XHR_ALLOW_FILE_READ=1 QML_XHR_ALLOW_FILE_WRITE=1 QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=wayland \
  "$QML" "$SRC/tests/greeter/harness/Preview.qml" -- "$out/theme" "$out/data" "$out" > "$out/preview.log" 2>&1 \
  || die "the preview failed (see $out/preview.log)"

for f in "${FRAMES[@]}"; do
  [[ -s "$out/$f.png" ]] || die "no $f.png (see $out/preview.log)"
done
[[ -s "$out/frames.txt" ]] || die "no frames.txt (see $out/preview.log)"

# rest.png against raster.png with the boxes and the strip blacked out in both.
draw=()
while read -r x y w h; do
  draw+=(-draw "rectangle $x,$y $((x + w - 1)),$((y + h - 1))")
done < <(sed -n 's/^.*preview: mask \([0-9-]* [0-9-]* [0-9]* [0-9]*\)$/\1/p' "$out/preview.log")
((${#draw[@]})) || die "no mask in $out/preview.log"
magick "$out/rest.png" -alpha off -fill black "${draw[@]}" "$out/rest-masked.png"
magick "$out/data/raster.png" -alpha off -fill black "${draw[@]}" "$out/raster-masked.png"
masked=$(magick "$out/rest.png" -alpha off -fill black -colorize 100 -fill white "${draw[@]}" -format '%[fx:mean*w*h]' info:)
ae=$(magick compare -metric AE -fuzz 1% "$out/rest-masked.png" "$out/raster-masked.png" null: 2>&1 || true)
total=$(magick identify -format '%[fx:w*h]' "$out/rest.png")
awk -v ae="${ae%% *}" -v total="$total" -v masked="$masked" \
  'BEGIN { printf "%.3f\n", 100 * (1 - ae / (total - masked)) }' > "$out/match.txt"
printf 'preview: %s in %s: %s frames in 3 s at rest, %s%% of the field matches raster.png\n' \
  "$theme" "$out" "$(< "$out/frames.txt")" "$(< "$out/match.txt")"
