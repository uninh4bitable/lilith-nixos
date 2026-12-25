#!/usr/bin/env python3
"""The theme export's raster set (native/birthday-shell/src/desk.rs) for a theme id, without the shell.

For previews and tests of the login theme (greeter/birthday, docs/GREETER.md). It mirrors
native/birthday-shell/src/theme.rs: the hue ramp (rasterTone) for Crimson Red and the
fixed hue themes, and the fixed sets of Rofacale and Paper. Keep the two in step. Automatic follows
the wallpaper's palette and is not covered here: the live export (app-theme.json) has it.

Usage: palettes.py <theme-id> [--payload] [--wallpaper PATH]
  prints the raster set as JSON; --payload wraps it as the shell's payload ({raster, greeter}).
"""

import json
import math
import sys

# theme.rs: hue, chroma, neutral. Crimson Red is the ramp at 0.994, full chroma.
HUES = {
    "crimson": (0.994, 1, 0),
    "orange": (0.075, 1, 0),
    "yellow": (0.14, 1, 0),
    "lime": (0.24, 0.9, 0),
    "green": (0.36, 0.85, 0),
    "teal": (0.46, 0.85, 0),
    "cyan": (0.52, 1, 0),
    "blue": (0.6, 1, 0.15),
    "purple": (0.75, 0.85, 0.3),
    "magenta": (0.83, 0.85, 0.1),
    "pink": (0.93, 0.9, 0.12),
    "gray": (0, 0, 0.45),
    "white": (0, 0, 1),
}

# theme.rs, Rofacale and the papers (roles as there).
FIXED = {
    "rofacale": {
        "ground": "#060001", "face": "#120102", "raised": "#1a0104", "deep": "#58000f",
        "text": "#e80c2c", "secondary": "#c40c2a", "muted": "#b00a25",
        "accent": "#8c001a", "highlight": "#c80025", "border": "#a8001f", "inactive": "#120102",
        "onAccent": "#060001", "urgent": "#ff1a38", "light": False,
    },
    "paper-coffee": {
        "ground": "#f6efe6", "face": "#f6efe6", "raised": "#ede3d6", "deep": "#d6cabc",
        "text": "#5b4b3c", "secondary": "#6e5d4c", "muted": "#8a7967",
        "accent": "#5b4b3c", "highlight": "#7a6552", "border": "#5b4b3c", "inactive": "#8a7967",
        "onAccent": "#f6efe6", "urgent": "#a33a2a", "light": True, "ink": "#5b4b3c",
    },
    "paper-royal": {
        "ground": "#ffffff", "face": "#ffffff", "raised": "#f7eceb", "deep": "#ead4d2",
        "text": "#772a29", "secondary": "#8e4442", "muted": "#a66a67",
        "accent": "#772a29", "highlight": "#963a38", "border": "#772a29", "inactive": "#a66a67",
        "onAccent": "#ffffff", "urgent": "#c8102e", "light": True, "ink": "#772a29",
    },
    "paper-soft-earth": {
        "ground": "#fdf4f3", "face": "#fdf4f3", "raised": "#eef0ea", "deep": "#d8e5dd",
        "text": "#3f6355", "secondary": "#557a6a", "muted": "#6f8f81",
        "accent": "#6f9183", "highlight": "#5a7c6e", "border": "#8caa9d", "inactive": "#a3bcb1",
        "onAccent": "#fdf4f3", "urgent": "#b5473a", "light": True, "ink": "#3f6355",
    },
    "paper-dark-royalty": {
        "ground": "#772a29", "face": "#772a29", "raised": "#642322", "deep": "#501b1b",
        "text": "#ead4d2", "secondary": "#d4afab", "muted": "#bb8985",
        "accent": "#000000", "highlight": "#2a0e0e", "border": "#000000", "inactive": "#2a0e0e",
        "onAccent": "#ead4d2", "urgent": "#f4c46a", "light": False, "ink": "#000000",
    },
}
THEMES = sorted([*HUES, *FIXED])


def q_round(x):
    """qRound and JavaScript's Math.round for the positive values here: halves go up."""
    return math.floor(x + 0.5)


def hsla(h, s, l):
    """Qt.hsla(h, s, l, 1) as the export writes it: QColor keeps the HSL in 1/100
    degree and 16 bits, turns it to 16-bit RGB, and hex() rounds that to 8 bits."""
    h = q_round(h * 36000) / 36000
    s = q_round(s * 65535) / 65535
    l = q_round(l * 65535) / 65535
    if s == 0:
        rgb = (l, l, l)
    else:
        t2 = l * (1 + s) if l < 0.5 else l + s - l * s
        t1 = 2 * l - t2
        rgb = []
        for t3 in (h + 1 / 3, h, h - 1 / 3):
            t3 = t3 + 1 if t3 < 0 else t3 - 1 if t3 > 1 else t3
            if t3 * 6 < 1:
                v = t1 + (t2 - t1) * t3 * 6
            elif t3 * 2 < 1:
                v = t2
            elif t3 * 3 < 2:
                v = t1 + (t2 - t1) * (2 / 3 - t3) * 6
            else:
                v = t1
            rgb.append(v)
    return "#" + "".join("%02x" % q_round(q_round(v * 65535) / 65535 * 255) for v in rgb) + "ff"


def ramp_set(hue, chroma, neutral):
    def tone(s, l):
        return hsla(hue, min(1, s * chroma), l)
    face, accent = tone(0.55, 0.075), tone(0.96, 0.60 + 0.32 * neutral)
    return {
        "background": tone(0.57, 0.027), "surface": face, "raised": tone(0.60, 0.12),
        "deep": tone(0.66, 0.21), "muted": tone(0.60, 0.38 + 0.10 * neutral),
        "secondary": tone(0.66, 0.47 + 0.16 * neutral),
        "foreground": tone(0.73, 0.555 + 0.22 * neutral), "accent": accent, "highlight": accent,
        "urgent": hsla(0.012, 1.0, 0.68), "border": face, "border_focus": accent,
    }


def fixed_set(theme_id):
    f = FIXED[theme_id]
    out = {
        "background": f["ground"] + "ff", "surface": f["face"] + "ff", "raised": f["raised"] + "ff",
        "deep": f["deep"] + "ff", "muted": f["muted"] + "ff", "secondary": f["secondary"] + "ff",
        "foreground": f["text"] + "ff", "accent": f["accent"] + "ff",
        "highlight": f["highlight"] + "ff", "urgent": f["urgent"] + "ff",
        "border": f["inactive"] + "ff", "border_focus": f["border"] + "ff",
    }
    if f["light"]:
        out["light"] = True
    if theme_id.startswith("paper-"):
        out["ink"] = f["ink"]
        out["onAccent"] = f["onAccent"] + "ff"
    return out


def raster_set(theme_id):
    if theme_id in FIXED:
        return fixed_set(theme_id)
    if theme_id in HUES:
        return ramp_set(*HUES[theme_id])
    raise KeyError("unknown theme %r (Automatic needs the live export); known: %s"
                   % (theme_id, " ".join(THEMES)))


def main(argv):
    args = argv[1:]
    if not args or args[0] not in THEMES:
        print(__doc__.strip(), file=sys.stderr)
        print("themes: " + " ".join(THEMES), file=sys.stderr)
        return 2
    theme_id = args.pop(0)
    payload, wallpaper = False, None
    while args:
        a = args.pop(0)
        if a == "--payload":
            payload = True
        elif a == "--wallpaper" and args:
            wallpaper = args.pop(0)
        else:
            print("unknown argument %r" % a, file=sys.stderr)
            return 2
    r = raster_set(theme_id)
    if wallpaper:
        r["wallpaper"] = wallpaper
    print(json.dumps({"raster": r, "greeter": {"theme": theme_id}} if payload else r, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
