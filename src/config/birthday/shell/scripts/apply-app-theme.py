#!/usr/bin/env python3
"""Carry the shell's resolved theme into apps outside it.

The shell (native/birthday-shell/src/desk.rs) passes the colours it actually paints with, as
one JSON argument: the bar face with its glass alpha, text, accent, chips and popup face. This
writes the following resources:

  * a GTK 3 theme, BirthdayShell, that is Adwaita plus overrides scoped to Thunar's window (`.thunar`)
    and the shell's popup look for menus and tooltips;
  * an icon theme, BirthdayShell, that inherits Adwaita and only recolours the folder icons to the
    accent hue;

In the raster style (the Lilith session, docs/LILITH.md) the payload also carries a `raster` set,
and the same tones go to Ghostty (~/.config/ghostty/colors.ghostty, SIGUSR2 for open ones) and to a
raster rendering of a still wallpaper (duotone in the palette plus scanlines), shown by Lilith's
own canvas wallpaper so it keeps following zoom and pan. The login theme gets the same palette and
ASCII field in a shared directory (write_greeter, docs/GREETER.md).

GTK 3 never rereads a theme's files, but it reloads when the theme *name* changes, so every
update flips between BirthdayShell and BirthdayShell-Refresh, a link to the same files. The GTK and
icon theme settings are only taken over while they hold Adwaita or one of these names, so a
theme the user picked themselves is left alone.
"""

import colorsys
import glob
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import zlib

HOME = os.path.expanduser("~")
DATA = os.environ.get("XDG_DATA_HOME") or os.path.join(HOME, ".local", "share")
CONFIG = os.environ.get("XDG_CONFIG_HOME") or os.path.join(HOME, ".config")
CACHE = os.environ.get("XDG_CACHE_HOME") or os.path.join(HOME, ".cache")
VIDEO_SUFFIXES = (".mp4", ".webm", ".mkv", ".gif")

THEME = "BirthdayShell"
THEME_ALT = "BirthdayShell-Refresh"
OURS = {THEME, THEME_ALT}
ADWAITA_GTK = {"", "Adwaita", "Adwaita-dark"}
ADWAITA_ICONS = {"", "Adwaita"}
ADWAITA_ICONS_ROOT = "/usr/share/icons/Adwaita/scalable"
# Folder and home-style icons: the ones that carry Adwaita's blue in Thunar's views and sidebar.
# Per Adwaita context: the icons that carry its blue in Thunar's views and sidebar.
RECOLOUR = {
    "places": re.compile(r"^(folder.*|user-(home|desktop|bookmarks)|network-workgroup)\.svg$"),
    "devices": re.compile(r"^computer\.svg$"),
}


def rgba(c):
    """'#RRGGBBAA' -> (r, g, b, a) in 0..1."""
    c = c.lstrip("#")
    if len(c) == 6:
        c += "ff"
    return tuple(int(c[i:i + 2], 16) / 255 for i in (0, 2, 4, 6))


def css(c, alpha=None):
    r, g, b, a = rgba(c)
    if alpha is not None:
        a = alpha
    return "rgba(%d, %d, %d, %.3f)" % (round(r * 255), round(g * 255), round(b * 255), a)


def luma(c):
    r, g, b, _ = rgba(c)
    return 0.299 * r + 0.587 * g + 0.114 * b


def atomic_write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    kind = "b" if isinstance(text, bytes) else ""
    try:
        with open(path, "r" + kind) as f:
            if f.read() == text:
                return False
    except OSError:
        pass
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(path), prefix=".tmp-")
    with os.fdopen(fd, "w" + kind) as f:
        f.write(text)
    os.chmod(tmp, 0o644)
    os.replace(tmp, path)
    return True


def gsettings(op, key, value=None):
    args = ["gsettings", op, "org.gnome.desktop.interface", key] + ([value] if value is not None else [])
    try:
        out = subprocess.run(args, capture_output=True, text=True, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        return None
    return out.stdout.strip().strip("'") if out.returncode == 0 else None


def ensure_alias(root, name, alias):
    """alias -> name, so flipping the setting reloads the same files."""
    link = os.path.join(root, alias)
    if os.path.islink(link) and os.readlink(link) == name:
        return
    if os.path.lexists(link):
        if os.path.isdir(link) and not os.path.islink(link):
            shutil.rmtree(link)
        else:
            os.remove(link)
    os.symlink(name, link)


def flip(key, own_dir_root, defaults):
    current = gsettings("get", key)
    if current is None:
        return "gsettings unavailable"
    if current not in defaults and current not in OURS:
        return "kept the user's %s %r" % (key, current)
    nxt = THEME_ALT if current == THEME else THEME
    gsettings("set", key, nxt)
    return "%s -> %s" % (key, nxt)


# ---------------------------------------------------------------- GTK 3

def deep(c, lightness=0.27):
    """The accent's own dark tone: crimson #dc143c gives a #80-ish blood red."""
    r, g, b, _ = rgba(c)
    h, _, s = colorsys.rgb_to_hls(r, g, b)
    r2, g2, b2 = colorsys.hls_to_rgb(h, lightness, max(0.55, min(1.0, s)))
    return "#%02x%02x%02xff" % (round(r2 * 255), round(g2 * 255), round(b2 * 255))


def selection(t):
    """Selected rows: the accent's dark tone under light text on a dark theme; on a light one the
    set's pale rule tone (chipBorder) under its dark text."""
    return t["chipBorder"] if t["mode"] == "light" else deep(t["accent"])


def gtk_css(t):
    dark = t["mode"] != "light"
    base = "gtk-contained-dark.css" if dark else "gtk-contained.css"
    face, text, text2, faint = t["face"], t["text"], t["textSecondary"], t["textFaint"]
    accent, chip, chipB = t["accent"], t["chipBg"], t["chipBorder"]
    act, actB = t["chipActiveBg"], t["chipActiveBorder"]
    popup, ptext = t["popupFace"], t["popupText"]
    font = t.get("font") or "M PLUS 2"
    sel = selection(t)
    return f"""/* Generated by birthday (scripts/apply-app-theme.py) from the shell's live palette.
   Rewritten on every theme change: edit the generator, not this file. */
@import url("resource:///org/gtk/libgtk/theme/Adwaita/{base}");

/* Selection colours that widgets read straight from the theme (Thunar's icon view paints its
   selection with these, not with :selected rules): the accent's deep tone instead of blue. */
@define-color theme_selected_bg_color {css(sel)};
@define-color theme_selected_fg_color {css(t["popupText"])};
@define-color selected_bg_color {css(sel)};
@define-color selected_fg_color {css(t["popupText"])};
@define-color theme_unfocused_selected_bg_color {css(sel, 0.75)};
@define-color theme_unfocused_selected_fg_color {css(t["popupText"])};

/* ---- Thunar: the bar's glass face, the shell's chips and accent ---- */

window.thunar,
window.thunar.background {{
  background-color: {css(face)};
  color: {css(text)};
  font-family: "{font}";
}}

window.thunar decoration {{
  box-shadow: none;
  border-radius: 0;
}}

window.thunar menubar,
window.thunar toolbar,
window.thunar .toolbar,
window.thunar .inline-toolbar,
window.thunar statusbar,
window.thunar notebook,
window.thunar notebook > header,
window.thunar notebook > stack,
window.thunar scrolledwindow,
window.thunar viewport,
window.thunar iconview,
window.thunar .view,
window.thunar treeview,
window.thunar paned,
window.thunar .sidebar,
window.thunar .shortcuts-pane,
window.thunar .standard-view,
window.thunar frame > border,
window.thunar .frame {{
  background-color: transparent;
  background-image: none;
  border-color: {css(chipB)};
  box-shadow: none;
  color: {css(text)};
}}

window.thunar label,
window.thunar image {{
  color: inherit;
}}

window.thunar menubar {{
  padding: 2px 6px;
  border: none;
}}

window.thunar menubar > menuitem {{
  border-radius: 10px;
  padding: 4px 10px;
  color: {css(text2)};
}}

window.thunar menubar > menuitem:hover {{
  background-color: {css(chip)};
  box-shadow: none;
  color: {css(text)};
}}

window.thunar paned > separator {{
  background-color: {css(chipB)};
  background-image: none;
  min-width: 1px;
  min-height: 1px;
}}

window.thunar statusbar {{
  border-top: 1px solid {css(chipB)};
  color: {css(text2)};
}}

window.thunar button {{
  background-color: transparent;
  background-image: none;
  border: 1px solid transparent;
  border-radius: 12px;
  box-shadow: none;
  text-shadow: none;
  -gtk-icon-shadow: none;
  color: {css(text)};
}}

window.thunar button:hover {{
  background-color: {css(chip)};
  border-color: {css(chipB)};
}}

window.thunar button:active,
window.thunar button:checked {{
  background-color: {css(act)};
  border-color: {css(actB)};
  color: {css(text)};
}}

window.thunar button:disabled,
window.thunar button:disabled label,
window.thunar button:disabled image {{
  color: {css(faint)};
  background-color: transparent;
  border-color: transparent;
}}

window.thunar entry {{
  background-color: {css(chip)};
  background-image: none;
  border: 1px solid {css(chipB)};
  border-radius: 14px;
  box-shadow: none;
  color: {css(text)};
  caret-color: {css(accent)};
}}

window.thunar entry:focus {{
  border-color: {css(actB)};
  box-shadow: inset 0 0 0 1px {css(actB)};
}}

window.thunar entry image {{
  color: {css(text2)};
}}

window.thunar selection,
window.thunar entry selection {{
  background-color: {css(accent, 0.35)};
  color: {css(text)};
}}

window.thunar .view:selected,
window.thunar .view:selected:focus,
window.thunar iconview:selected,
window.thunar iconview:selected:focus,
window.thunar treeview.view:selected,
window.thunar treeview.view:selected:focus {{
  background-color: {css(sel, 0.82)};
  border-radius: 10px;
  color: {css(text)};
}}

window.thunar treeview.view:hover {{
  background-color: {css(chip)};
}}

window.thunar treeview.view header button {{
  background-color: transparent;
  border: none;
  border-bottom: 1px solid {css(chipB)};
  border-radius: 0;
  color: {css(text2)};
}}

window.thunar .rubberband,
window.thunar rubberband {{
  background-color: {css(accent, 0.16)};
  border: 1px solid {css(accent, 0.55)};
  border-radius: 6px;
}}

window.thunar notebook > header tab {{
  border-radius: 10px;
  color: {css(text2)};
}}

window.thunar notebook > header tab:checked {{
  background-color: {css(act)};
  color: {css(text)};
}}

window.thunar scrollbar,
window.thunar scrollbar trough {{
  background-color: transparent;
  border: none;
}}

window.thunar scrollbar slider {{
  background-color: {css(text, 0.22)};
  border: none;
  border-radius: 999px;
  min-width: 6px;
  min-height: 6px;
}}

window.thunar scrollbar slider:hover {{
  background-color: {css(text, 0.38)};
}}

window.thunar scrollbar slider:active {{
  background-color: {css(accent, 0.7)};
}}

window.thunar *:link {{
  color: {css(accent)};
}}

window.thunar spinner {{
  color: {css(accent)};
}}

window.thunar dialog,
dialog.thunar {{
  background-color: {css(face)};
}}

/* ---- Menus and tooltips: the shell's popup face, in every GTK 3 app ---- */

.csd.popup decoration {{
  border-radius: 14px;
  box-shadow: 0 8px 22px rgba(0, 0, 0, 0.35);
}}

menu,
.menu,
.context-menu {{
  background-color: {css(popup)};
  color: {css(ptext)};
  border: 1px solid {css(chipB)};
  border-radius: 14px;
  padding: 6px;
  font-family: "{font}";
}}

menu menuitem {{
  border-radius: 8px;
  padding: 5px 10px;
  color: {css(ptext)};
  text-shadow: none;
}}

menu menuitem:hover {{
  background-color: {css(act)};
  color: {css(ptext)};
}}

menu menuitem:disabled,
menu menuitem:disabled label {{
  color: {css(ptext, 0.42)};
}}

menu menuitem accelerator {{
  color: {css(ptext, 0.55)};
}}

menu menuitem arrow,
menu menuitem check,
menu menuitem radio {{
  color: {css(ptext)};
}}

menu menuitem check:checked,
menu menuitem radio:checked {{
  color: {css(accent)};
}}

menu separator {{
  background-color: {css(chipB)};
  margin: 4px 6px;
}}

tooltip,
tooltip.background {{
  background-color: {css(popup)};
  color: {css(ptext)};
  border: 1px solid {css(chipB)};
  border-radius: 10px;
}}

tooltip * {{
  color: {css(ptext)};
}}
"""


THUNAR_START = "/* ---- Thunar: the bar's glass face, the shell's chips and accent ---- */"
POPUP_START = "/* ---- Menus and tooltips: the shell's popup face, in every GTK 3 app ---- */"


def also_dialogs(text):
    """Every Thunar rule applies to GTK dialogs too (the file chooser that browsers and
    the portal open), so a dialog reads as the same glass window. GTK 3 names their node `dialog`."""
    head, rest = text.split(THUNAR_START, 1)
    block, tail = rest.split(POPUP_START, 1)
    out = []
    for chunk in re.split(r"(\{[^{}]*\})", block):
        if chunk.startswith("{"):
            out.append(chunk)
            continue
        sels = [x.strip() for x in chunk.split(",") if x.strip()]
        lead = chunk[:len(chunk) - len(chunk.lstrip())]
        extra = [x.replace("window.thunar", "dialog", 1) for x in sels
                 if x.startswith("window.thunar") and not x.startswith("window.thunar dialog")]
        out.append(lead + ",\n".join(sels + extra) + " " if sels else chunk)
    return head + THUNAR_START + "".join(out) + POPUP_START + tail


def dialog_extras(t):
    sel = selection(t)
    return f"""
/* ---- File chooser and other dialogs: header, places and the default button ---- */

dialog headerbar,
dialog .titlebar {{
  background-color: transparent;
  background-image: none;
  border: none;
  box-shadow: none;
  color: {css(t["text"])};
}}

dialog placessidebar,
dialog placessidebar list,
dialog placessidebar row {{
  background-color: transparent;
  color: {css(t["text"])};
}}

dialog placessidebar row:hover,
dialog filechooser row:hover {{
  background-color: {css(t["chipBg"])};
}}

dialog placessidebar row:selected,
dialog filechooser row:selected {{
  background-color: {css(sel, 0.82)};
  color: {css(t["text"])};
  border-radius: 10px;
}}

dialog filechooser,
dialog filechooser stack,
dialog filechooser paned,
dialog filechooser .view,
dialog filechooser treeview,
dialog filechooser actionbar,
dialog filechooser placesview,
dialog filechooser placesview list {{
  background-color: transparent;
  border-color: {css(t["chipBorder"])};
}}

/* A list row is drawn cell by cell; rounding each cell would break the row into pills. */
dialog treeview.view:selected,
dialog treeview.view:selected:focus,
window.thunar treeview.view:selected,
window.thunar treeview.view:selected:focus {{
  border-radius: 0;
}}

dialog button.suggested-action,
dialog headerbar button.suggested-action {{
  background-color: {css(t["accent"])};
  border-color: {css(t["accent"])};
  color: {"#1a0004" if luma(t["accent"]) > 0.55 else "#fff5f5"};
}}

dialog button.suggested-action:hover {{
  background-color: {css(deep(t["accent"]))};
  border-color: {css(deep(t["accent"]))};
}}
"""


def write_gtk(t):
    root = os.path.join(DATA, "themes")
    d = os.path.join(root, THEME)
    text = also_dialogs(gtk_css(t)) + dialog_extras(t)
    changed = atomic_write(os.path.join(d, "gtk-3.0", "gtk.css"), text)
    changed |= atomic_write(os.path.join(d, "index.theme"),
                            "[Desktop Entry]\nType=X-GNOME-Metatheme\nName=%s\n"
                            "Comment=Generated by birthday from the live palette\n\n"
                            "[X-GNOME-Metatheme]\nGtkTheme=%s\nIconTheme=%s\n" % (THEME, THEME, THEME))
    ensure_alias(root, THEME, THEME_ALT)
    return changed


# ---------------------------------------------------------------- icons

def recolour_hex(match, hue, sat):
    h = match.group(1)
    if len(h) == 3:
        h = "".join(ch * 2 for ch in h)
    r, g, b = (int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
    hh, ll, ss = colorsys.rgb_to_hls(r, g, b)
    # Only Adwaita's blues move; greys, whites and outlines keep their value.
    if ss < 0.2 or not (0.50 <= hh <= 0.70):
        return match.group(0)
    s2 = max(0.0, min(1.0, ss * sat))
    # Adwaita's pale blues would turn pink; pull them down so the folder stays the accent's own depth.
    l2 = 0.2 + (ll - 0.2) * 0.6 if ll > 0.2 else ll
    r2, g2, b2 = colorsys.hls_to_rgb(hue, l2, s2)
    return "#%02x%02x%02x" % (round(r2 * 255), round(g2 * 255), round(b2 * 255))


def write_icons(t):
    root = os.path.join(DATA, "icons")
    d = os.path.join(root, THEME)
    r, g, b, _ = rgba(t["accent"])
    hue, _, asat = colorsys.rgb_to_hls(r, g, b)
    # A pastel accent still has a clear hue; keep folders saturated enough to read as that hue.
    sat = max(0.55, min(1.1, asat))
    changed = atomic_write(os.path.join(d, "index.theme"),
                           "[Icon Theme]\nName=%s\nComment=Adwaita with folders in the birthday accent\n"
                           "Inherits=Adwaita,hicolor\nDirectories=scalable/places,scalable/devices\n\n"
                           "[scalable/places]\nContext=Places\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\n\n"
                           "[scalable/devices]\nContext=Devices\nSize=64\nMinSize=8\nMaxSize=512\nType=Scalable\n"
                           % THEME)
    for context, pattern in RECOLOUR.items():
        src = os.path.join(ADWAITA_ICONS_ROOT, context)
        if not os.path.isdir(src):
            continue
        for name in sorted(os.listdir(src)):
            if not pattern.match(name):
                continue
            with open(os.path.join(src, name)) as f:
                svg = f.read()
            svg = re.sub(r"#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})\b", lambda m: recolour_hex(m, hue, sat), svg)
            changed |= atomic_write(os.path.join(d, "scalable", context, name), svg)
    ensure_alias(root, THEME, THEME_ALT)
    return changed


def in_lilith():
    return ("Lilith" in os.environ.get("XDG_CURRENT_DESKTOP", "")
            and bool(os.environ.get("LILITH_SOCKET")))


def lilithctl(*args):
    try:
        return subprocess.run(["lilithctl", *args], capture_output=True, text=True, timeout=5,
                              check=False).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def ghostty_colors(inks):
    """The words of the terminal in the inks of the flesh (grid.rs), as in the panels of the shell."""
    ground, pale, pink, rose, blood, dusk, strong = inks[1:8]

    def light(c):
        r, g, b = ((v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4)
                   for v in ((c >> k & 255) / 255 for k in (16, 8, 0)))
        return 0.2126 * r + 0.7152 * g + 0.0722 * b

    def contrast(c):
        a, b = sorted((light(c), light(ground)))
        return (b + 0.05) / (a + 0.05)

    def tissue(kind, least):
        """The shade of muscle, gut, rot or vein that can just be read."""
        shades = sorted(inks[16 + kind * 12:28 + kind * 12], key=contrast)
        return next((c for c in shades if contrast(c) >= least), shades[-1])

    muscle, gut, rot, vein = range(4)
    black = pale if light(ground) > 0.3 else inks[64 + 3]  # on paper it is the ink, or it vanishes
    palette = [black, blood, tissue(rot, 5.5), tissue(gut, 6.5), tissue(vein, 6), rose, tissue(muscle, 7), pink,
               tissue(vein, 4), strong, tissue(rot, 8), tissue(gut, 9), tissue(vein, 9), tissue(gut, 11),
               tissue(muscle, 10), pale]
    keys = [("background", ground), ("foreground", pink), ("cursor-color", pale), ("cursor-text", ground),
            ("selection-background", dusk), ("selection-foreground", pale)]
    return (["%s = %06x" % (k, c) for k, c in keys]
            + ["palette = %d=#%06x" % (i, c) for i, c in enumerate(palette)])


def write_ghostty(inks):
    """Ghostty's colours, and its flesh (flesh.glsl) in the inks of the theme as worn.glsl.
    Ghostty rereads both on SIGUSR2, so open windows follow at once."""
    base = os.path.join(CONFIG, "ghostty")
    try:
        with open(os.path.join(base, "flesh.glsl")) as f:
            flesh = f.read()
    except OSError:
        return False
    line = "const uint INK[%d] = uint[%d](%s);" % (len(inks), len(inks), ", ".join("0x%06xu" % c for c in inks))
    worn, found = re.subn(r"^const uint INK\[%d\] = .*$" % len(inks), line, flesh, flags=re.M)
    if not found:
        return False
    lines = ["# Written by Birthday (apply-app-theme.py); included by config.ghostty."] + ghostty_colors(inks)
    changed = atomic_write(os.path.join(base, "worn.glsl"), worn)
    changed |= atomic_write(os.path.join(base, "colors.ghostty"), "\n".join(lines + ["custom-shader = worn.glsl"]) + "\n")
    if not changed:
        return False
    for pid in session_pids("ghostty"):
        try:
            with open("/proc/%s/status" % pid) as fh:
                caught = int(re.search(r"^SigCgt:\s*(\w+)", fh.read(), re.M)[1], 16)
            # One that is still starting has no handler yet, and the signal would end it.
            if caught >> (signal.SIGUSR2 - 1) & 1:
                os.kill(int(pid), signal.SIGUSR2)
        except OSError:
            pass
    return True


def discord_inks(inks):
    """The inks of the flesh (grid.rs) by the names that birthday.theme.css.in has for them."""
    ground, pale, rose, pink, blood, dusk, urgent = inks[1:8]

    def light(c):
        r, g, b = ((v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4)
                   for v in ((c >> k & 255) / 255 for k in (16, 8, 0)))
        return 0.2126 * r + 0.7152 * g + 0.0722 * b

    def contrast(c):
        a, b = sorted((light(c), light(ground)))
        return (b + 0.05) / (a + 0.05)

    def blend(a, b, t):
        return sum(round((a >> k & 255) + ((b >> k & 255) - (a >> k & 255)) * t) << k for k in (16, 8, 0))

    def read(shades, least):
        return next((c for c in shades if contrast(c) >= least), shades[-1])

    # From what hardly shows to what shines; on paper it is ink, and the dark shades are the ones that show.
    muscle, rot, vein = (sorted(inks[at:at + 12], key=contrast) for at in (16, 40, 52))
    names = dict(ground=ground, pale=pale, rose=rose, pink=pink, blood=blood, dusk=dusk, urgent=urgent,
                 meat=muscle[8], rot=rot[8], vein=vein[8], wet=muscle[10], fat=rot[9],
                 faint=read(vein, 4),                                                      # what is dim in the terminal
                 hush=read([blend(ground, pink, t / 20) for t in range(12, 21)], 4.8),     # what only informs
                 raised=blend(ground, blood, 0.07), deep=blend(ground, blood, 0.38), deeper=blend(ground, blood, 0.52))
    names = {k: "#%06x" % c for k, c in names.items()}
    return dict(names, none="#00000000", scrim=names["ground"] + "cc", hover=names["blood"] + "1c",
                chosen=names["blood"] + "30")


def write_discord(inks):
    """The theme of Discord (Sunbird, config/discord): its rules never change, only the inks in them.
    A running Discord sees the new file by itself."""
    base = os.path.join(DATA, "discord-phoenix", "sunbird", "themes", "birthday.theme.css")
    try:
        with open(base + ".in") as f:
            rules = f.read()
    except OSError:
        return False
    if len(inks) < 64:
        return False
    names = discord_inks(inks)
    return atomic_write(base, re.sub(r"\$(\w+)", lambda m: names.get(m[1], m[0]), rules))


def zen_tint(blood):
    """A filter that puts a picture into the hue of the theme. Sepia is a hue of 39 degrees, more or less."""
    hue, light, much = colorsys.rgb_to_hls(*((blood >> k & 255) / 255 for k in (16, 8, 0)))
    return "grayscale(1) sepia(1) hue-rotate(%ddeg) saturate(%.2g) brightness(.85)" % (round(hue * 360) - 39, 0.2 + 3.4 * much)


def zen_css(inks):
    names = dict(discord_inks(inks), tint=zen_tint(inks[5]))
    return ":root {\n%s}\n" % "".join("  --b-%s: %s;\n" % kv for kv in names.items())


def write_zen(inks):
    """The theme of Zen (config/zen): its rules never change. The flesh is pictures whose palette is the inks by their
    numbers (scripts/zen/flesh.py), so a theme writes those few bytes anew. Zen reads all of it when it starts."""
    if len(inks) < 112:
        return False
    css = zen_css(inks)
    palette = b"".join(c.to_bytes(3, "big") for c in inks[:112])
    changed = False
    for home in (os.path.join(CONFIG, "zen"), os.path.join(HOME, ".zen")):
        for base in glob.glob(os.path.join(glob.escape(home), "*", "chrome", "birthday")):
            for path in glob.glob(os.path.join(glob.escape(base), "*.png")):
                with open(path, "rb") as f:
                    old = f.read()
                at = old.find(b"PLTE")
                if at < 0 or old[at - 4:at] != len(palette).to_bytes(4, "big"):
                    continue
                part = b"PLTE" + palette
                new = old[:at] + part + zlib.crc32(part).to_bytes(4, "big") + old[at + len(part) + 4:]
                if new != old:
                    changed |= atomic_write(path, new)
            changed |= atomic_write(os.path.join(base, "inks.css"), css)
    return changed


def session_pids(name):
    """The processes of that name in this Wayland session (same runtime dir and display)."""
    want = {k: os.environ.get(k, "") for k in ("XDG_RUNTIME_DIR", "WAYLAND_DISPLAY")}
    # Nix starts a wrapped program as .NAME-wrapped, and the kernel keeps 15 characters of it.
    names = {name[:15], (".%s-wrapped" % name)[:15]}
    pids = set()
    for pid in filter(str.isdigit, os.listdir("/proc")):
        try:
            with open("/proc/%s/comm" % pid) as fh:
                if fh.read().strip() not in names:
                    continue
            with open("/proc/%s/environ" % pid, "rb") as fh:
                env = dict(kv.split(b"=", 1) for kv in fh.read().split(b"\0") if b"=" in kv)
            if all(env.get(k.encode(), b"").decode(errors="replace") == v for k, v in want.items()):
                pids.add(pid)
        except OSError:
            pass
    return pids


def write_cava(r):
    """The visualizer window (Super+Shift+V on Lilith): solid accent bars on the terminal's own
    ground, like the reference. A separate file: the terminal's own cava config stays as it is."""
    accent = r["accent"].lstrip("#")[:6]
    text = "\n".join([
        "# Written by Birthday (apply-app-theme.py) from the raster palette.",
        "[general]", "framerate = 60", "bar_width = 2", "bar_spacing = 1",
        "sensitivity = 75", "autosens = 1", "",
        "[output]", "method = noncurses", "",
        "[color]", "background = default", "foreground = '#%s'" % accent, "",
        "[smoothing]", "monstercat = 1", "noise_reduction = 77", ""])
    if atomic_write(os.path.join(CONFIG, "cava", "raster.conf"), text):
        # SIGUSR1 makes a running cava reread its config; none running is fine.
        subprocess.run(["pkill", "-USR1", "-x", "cava"], stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)


def output_size():
    """Largest output of the running Lilith, so the rendering is made once at native size."""
    try:
        outs = json.loads(lilithctl("state") or "{}").get("outputs") or []
        w, h = max(((o["width"], o["height"]) for o in outs), key=lambda wh: wh[0] * wh[1])
        if w > 0 and h > 0:
            return w, h
    except (ValueError, KeyError, TypeError):
        pass
    return 1920, 1080


# Characters from empty to full, as the reference wallpaper draws its picture: each cell shows
# the glyph whose ink matches the cell's brightness, in a colour that rises with it.
ASCII_RAMP = " .,:;!ilI$#@"
# Gallant's one-pixel strokes put little ink in a cell, so the levels rise steeply (gamma) and
# the ground under the glyphs carries part of the brightness, as on the reference.
ASCII_GAMMA = 0.35
ASCII_GROUND = 0.2
# A thin outline thickens the strokes to the weight of the reference's characters, and an
# S-curve on the picture keeps its blacks black and its highlights at the accent.
ASCII_BOLD = 0.3
# Text rows on the screen: the reference packs about a hundred, 10 px each on 1080p.
ASCII_ROWS = 104
ASCII_CONTRAST = "5x50%"


def magick_gray(args, expect):
    """Run ImageMagick and return its 8-bit grey raster (`gray:-`), or None."""
    try:
        out = subprocess.run(["magick", *args, "-depth", "8", "gray:-"], check=True, timeout=60,
                             capture_output=True).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    return out if len(out) == expect else None


def ascii_geometry(size):
    """(cell width, cell height, columns, rows) of the ASCII rendering for an output of `size`:
    about ASCII_ROWS text rows in Gallant's 12:22 cell."""
    w, h = size
    ch = max(8, round(h / ASCII_ROWS))
    cw = max(4, round(ch * 12 / 22))      # Gallant's cell is 12 x 22
    return cw, ch, w // cw, h // ch


def glyph_strip(cw, ch):
    """The ramp's glyphs in Gallant, one cw x ch cell each, side by side: raw ink, 8-bit."""
    font = subprocess.run(["fc-match", "-f", "%{file}", "Gallant Raster Term"],
                          capture_output=True, text=True, check=False).stdout.strip()
    n = len(ASCII_RAMP)
    args = ["-size", "%dx%d" % (n * cw, ch), "xc:black", "-fill", "white", "-gravity", "NorthWest"]
    if font:
        args += ["-font", font]
    args += ["-pointsize", str(ch), "-stroke", "white", "-strokewidth", str(ASCII_BOLD)]
    for i, c in enumerate(ASCII_RAMP):
        if c != " ":
            args += ["-annotate", "+%d+0" % (i * cw), c]
    return magick_gray(args, n * cw * ch)


def ascii_tiles(cw, ch, ground=ASCII_GROUND):
    """One cw x ch tile per ramp level: the glyph's ink at the level's brightness on a faint
    ground of the same level, so the picture still reads between the characters. Paper passes
    ground 0: on paper that faint ground is a tinted block per cell, so only the glyphs print."""
    strip = glyph_strip(cw, ch)
    if strip is None:
        return None
    n = len(ASCII_RAMP)
    tiles = []
    for i in range(n):
        v = ((i + 1) / n) ** ASCII_GAMMA
        rows = []
        for y in range(ch):
            row = strip[y * n * cw + i * cw:y * n * cw + (i + 1) * cw]
            rows.append(bytes(min(255, int(v * (ground * 255 + (1 - ground) * ink)))
                              for ink in row))
        tiles.append(rows)
    return tiles


def big_jpeg(src, w, h):
    """True for a JPEG larger than w x h on both sides (header only, no pixel decode)."""
    try:
        out = subprocess.run(["magick", "identify", "-ping", "-format", "%m %w %h", src + "[0]"],
                             check=True, timeout=10, capture_output=True, text=True).stdout.split()
        return out[0] == "JPEG" and int(out[1]) > w and int(out[2]) > h
    except (OSError, subprocess.SubprocessError, IndexError, ValueError):
        return False


def cell_levels(src, size):
    """Brightness per cell of the ASCII grid for an output of `size`, 8-bit, row-major."""
    w, h = size
    _, _, cols, rows = ascii_geometry(size)
    # Cover the output, then average each cell's area. A JPEG well over the
    # output is decoded by libjpeg at twice the output size: an 8K still peaked at 526 MiB in
    # ImageMagick's float pixels, 241 with it, cells within 1/255. Only then: with a smaller
    # image ImageMagick enlarges it to the hint (1080p: 63 -> 183 MiB).
    hint = []
    if big_jpeg(src, 2 * w, 2 * h):
        hint = ["-define", "jpeg:size=%dx%d" % (2 * w, 2 * h)]
    return magick_gray([*hint, src + "[0]", "-resize", "%dx%d^" % (w, h), "-gravity", "center",
                        "-extent", "%dx%d" % (w, h), "-colorspace", "Gray", "-auto-level",
                        "-sigmoidal-contrast", ASCII_CONTRAST, "-filter", "Box", "-resize", "%dx%d!" % (cols, rows)], cols * rows)


def raster_key(src, r, size):
    """What a raster rendering depends on: the picture, the palette tones it uses and the grid."""
    ink = r.get("ink")
    cw, ch, _, _ = ascii_geometry(size)
    return json.dumps([src, os.path.getmtime(src), r["background"], r["deep"], r["accent"], size,
                       ASCII_RAMP, ASCII_GAMMA, ASCII_GROUND, ASCII_BOLD, ASCII_CONTRAST, cw, ch,
                       *([ink] if ink else [])])


def read_text(path):
    try:
        with open(path) as f:
            return f.read()
    except OSError:
        return None


def raster_wallpaper(src, r, size, out=None):
    """`src` as ASCII art in the raster palette, as on the reference: Gallant glyphs on a cell
    grid, ground to accent through the deep tone. Made once per wallpaper, palette and output
    size, so showing it costs the compositor nothing beyond any still. Paper sends `ink`: the
    same glyphs, levels and picture, printed in that ink on the bare paper (no cell ground).
    `out` puts it elsewhere than the desktop's copy (the login's fallback picture)."""
    ink = r.get("ink")
    out = out or os.path.join(CACHE, "birthday", "wallp", "raster.png")
    w, h = size
    cw, ch, cols, rows = ascii_geometry(size)
    key = raster_key(src, r, size)
    if read_text(out + ".key") == key and os.path.exists(out):
        return out
    lum = cell_levels(src, size)
    tiles = ascii_tiles(cw, ch, 0 if ink else ASCII_GROUND)
    if lum is None or tiles is None:
        return None
    n = len(ASCII_RAMP)
    pic = bytearray()
    for cy in range(rows):
        levels = [tiles[min(n - 1, v * n // 256)] for v in lum[cy * cols:(cy + 1) * cols]]
        for y in range(ch):
            pic += b"".join(t[y] for t in levels)
    g, d, a = (r[k][:7] for k in ("background", "deep", "accent"))
    # The dark themes glow from the ground through the deep tone to the accent; Paper inks
    # straight from the paper to its ink, so a faint glyph is a light stroke, never a tint block.
    ramp = (["-size", "1x256", "gradient:%s-%s" % (g, ink[:7])] if ink else
            ["-size", "1x128", "gradient:%s-%s" % (g, d), "-size", "1x128",
             "gradient:%s-%s" % (d, a), "-append"])
    tmp = out + ".tmp.png"
    cmd = ["magick", "-size", "%dx%d" % (cols * cw, rows * ch), "-depth", "8", "gray:-",
           "-background", "black", "-gravity", "center", "-extent", "%dx%d" % (w, h),
           "(", *ramp, ")", "-clut", "-depth", "8", tmp]
    try:
        subprocess.run(cmd, input=bytes(pic), check=True, timeout=60, capture_output=True)
    except (OSError, subprocess.SubprocessError):
        return None
    os.replace(tmp, out)
    atomic_write(out + ".key", key)
    return out


# How the wallpaper is shown (Settings > Wallpaper, sent as `look`): "ascii" is the raster rendering
# (absent means it too), "tint" the picture itself in the theme's colours, "original" untouched.
def wallpaper_look(r):
    look = r.get("look")
    return look if look in ("tint", "original") else "ascii"


# Tint: grey levels the colour ramp is computed at, linear in between, here and in the shader.
TINT_STOPS = 9
# Grey range stretched to the whole ramp: near-black noise would show as stains on a paper ground.
TINT_RANGE = (0.03, 0.97)


def to_oklab(rgb):
    r, g, b = (c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in rgb)
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    return (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s)


def from_oklab(lab):
    lum, a, b = lab
    l = (lum + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (lum - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (lum - 0.0894841775 * a - 1.2914855480 * b) ** 3
    linear = (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
              -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
              -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)
    return tuple(min(1.0, max(0.0, 12.92 * c if c <= 0.0031308
                              else 1.055 * max(c, 0) ** (1 / 2.4) - 0.055)) for c in linear)


def between(tones, x):
    """The colour at `x` on a ramp of (position, colour) tones, linear between them."""
    for (x0, c0), (x1, c1) in zip(tones, tones[1:]):
        if x <= x1:
            break
    f = min(1.0, max(0.0, (x - x0) / ((x1 - x0) or 1)))
    return tuple(a + (b - a) * f for a, b in zip(c0, c1))


def paper_tones(r):
    """A Paper set prints the picture as the ASCII rendering does: black is the bare paper, white
    its ink. The lightness changes evenly, the hue passes through the set's own tones."""
    g, end = (to_oklab(rgba(c)[:3]) for c in (r["background"], r["ink"]))
    lo, hi = sorted((g[0], end[0]))
    mids = [to_oklab(rgba(r[k])[:3]) for k in ("deep", "accent")]
    tones = [g, *sorted((t for t in mids if lo < t[0] < hi), reverse=end[0] < g[0]), end]
    span = (end[0] - g[0]) or 1
    tones = [((t[0] - g[0]) / span, t) for t in tones]
    return [(i / 4, from_oklab(between(tones, i / 4))) for i in range(5)]


def dark_tones(r):
    """The other themes use the tones of their own swatches, darkest to brightest: ground, deep, a
    middle tone and the brightest of accent and text. The shadows stay on the black
    ground and only the highlights reach the brightest tone, so it does not read as one colour laid
    over the picture; nothing goes paler than the theme does."""
    g, deep, accent, muted, text = (to_oklab(rgba(r[k])[:3]) for k in
                                    ("background", "deep", "accent", "muted", "foreground"))
    return [(0.0, g), (0.33, deep), (0.62, min(accent, muted)), (1.0, max(accent, text))]


def tint_stops(r):
    """The theme's colour for TINT_STOPS even grey levels. Only theme tones: nothing of the
    picture's own colours is left."""
    levels = [i / (TINT_STOPS - 1) for i in range(TINT_STOPS)]
    if r.get("ink"):
        tones = paper_tones(r)
        return [between(tones, x) for x in levels]
    tones = dark_tones(r)
    return [from_oklab(between(tones, x)) for x in levels]


def tint_level(y):
    """Where grey `y` falls on the ramp, 0..1: smoothstep over TINT_RANGE, as in the shader."""
    lo, hi = TINT_RANGE
    y = min(1.0, max(0.0, (y - lo) / (hi - lo)))
    return y * y * (3 - 2 * y)


def picture_wallpaper(src, r, size):
    """`src` as a smooth picture covering an output of `size`, in the theme's colours when the look
    is "tint". 16 bits per channel until the final write, so the recolouring adds no banding."""
    out = os.path.join(CACHE, "birthday", "wallp", "picture.png")
    w, h = size
    stops = tint_stops(r) if wallpaper_look(r) == "tint" else None
    key = json.dumps([src, os.path.getmtime(src), size, stops, TINT_RANGE])
    if read_text(out + ".key") == key and os.path.exists(out):
        return out
    hint = ["-define", "jpeg:size=%dx%d" % (2 * w, 2 * h)] if big_jpeg(src, 2 * w, 2 * h) else []
    tmp = out + ".tmp.png"
    cmd = ["magick", *hint, src + "[0]", "-auto-orient", "-background", "black", "-alpha", "remove",
           "-alpha", "off", "-colorspace", "sRGB", "-resize", "%dx%d^" % (w, h), "-gravity", "center",
           "-extent", "%dx%d" % (w, h)]
    ramp = b""
    if stops:
        n = 1024
        for i in range(n):
            x = tint_level(i / (n - 1)) * (TINT_STOPS - 1)
            k = min(TINT_STOPS - 2, int(x))
            for c0, c1 in zip(stops[k], stops[k + 1]):
                ramp += round((c0 + (c1 - c0) * (x - k)) * 65535).to_bytes(2, "big")
        cmd += ["-colorspace", "Gray", "-auto-level", "(", "-size", "1x%d" % n, "-depth", "16",
                "-endian", "MSB", "rgb:-", ")", "-interpolate", "Bilinear", "-clut"]
    cmd += ["-strip", "-depth", "8", "-define", "png:color-type=2",
            "-define", "png:compression-level=1", tmp]
    try:
        subprocess.run(cmd, input=ramp, check=True, timeout=60, capture_output=True)
    except (OSError, subprocess.SubprocessError):
        return None
    os.replace(tmp, out)
    atomic_write(out + ".key", key)
    return out


def still_wallpaper(src, r, size):
    """The picture to show for `src` in the chosen look."""
    return (raster_wallpaper if wallpaper_look(r) == "ascii" else picture_wallpaper)(src, r, size)


def video_shaders(r):
    """(shader files, glsl-shader-opts) a video wallpaper plays through in the chosen look."""
    look = wallpaper_look(r)
    if look == "original":
        return [], ""
    name = "tint-wallpaper.glsl" if look == "tint" else "raster-wallpaper.glsl"
    shell = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    return ([os.path.join(shell, "assets", "shaders", name)],
            tint_shader_opts(r) if look == "tint" else shader_opts(r))


def tint_shader_opts(r):
    """glsl-shader-opts for assets/shaders/tint-wallpaper.glsl."""
    out = ["s%d_%s=%.4f" % (i, ch, v) for i, stop in enumerate(tint_stops(r))
           for ch, v in zip("rgb", stop)]
    return ",".join(out)


def shader_opts(r):
    """glsl-shader-opts for assets/shaders/raster-wallpaper.glsl."""
    out = []
    for name in ("background", "deep", "accent"):
        red, green, blue, _ = rgba(r[name])
        key = "ground" if name == "background" else name
        out += ["%s_r=%.4f" % (key, red), "%s_g=%.4f" % (key, green), "%s_b=%.4f" % (key, blue)]
    # Paper: the accent slot carries the ink, and `paper` drops the cell ground (see raster_wallpaper).
    if r.get("ink"):
        out = [o for o in out if not o.startswith("accent_")]
        red, green, blue, _ = rgba(r["ink"])
        out += ["accent_r=%.4f" % red, "accent_g=%.4f" % green, "accent_b=%.4f" % blue]
    out.append("paper=%.1f" % (1.0 if r.get("ink") else 0.0))
    return ",".join(out)


def retint_video(r):
    """A running video wallpaper takes the new palette and look through mpv's IPC, without a
    restart."""
    sock = os.path.join(CACHE, "birthday", "wallp", "mpvpaper.sock")
    if not os.path.exists(sock):
        return
    import socket
    shaders, opts = video_shaders(r)
    # The colours first, so a shader never shows a frame in its built-in ones.
    msg = "".join(json.dumps({"command": ["set_property", name, value]}) + "\n"
                  for name, value in (("glsl-shader-opts", opts), ("glsl-shaders", shaders)))
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as c:
            c.settimeout(1)
            c.connect(sock)
            c.sendall(msg.encode())
            # mpv drops the commands still queued when the client hangs up: wait for each reply
            # (events, which carry no "error", may come between them).
            left = msg.count("\n")
            for line in c.makefile():
                left -= '"error"' in line
                if left <= 0:
                    break
    except OSError:
        pass


def write_wallpaper(r):
    """Shows a still, in the chosen look, on Lilith's canvas. A video plays in mpvpaper over
    the canvas, so the canvas wallpaper is dropped to save the compositor its texture."""
    if r.get("realWall"):
        return "wallpaper: Real Wall is on"
    src = r.get("wallpaper") or ""
    if not in_lilith() or not src or not os.path.isfile(src):
        return None
    if src.lower().endswith(VIDEO_SUFFIXES):
        retint_video(r)
        lilithctl("wallpaper", "none")
        return "wallpaper: video, canvas wallpaper off"
    out = still_wallpaper(src, r, output_size())
    if out:
        lilithctl("wallpaper", out)
    return "wallpaper: %s" % (out or "rendering failed")


# The login screen (greeter/birthday in the dotfiles, docs/GREETER.md) runs as the `sddm`
# user, who cannot read this home: its installer makes this directory, owned by the user, and every
# export leaves the palette, the settings and the ASCII field there. No directory, no login theme.
GREETER_DIR = os.environ.get("BIRTHDAY_GREETER_DIR") or "/var/lib/birthday-greeter"
GREETER_PREFS = {"clock24": True, "clockSeconds": False, "reduceMotion": False, "motionScale": 1.0}
# theme.conf.user key <- raster set key, in the order written.
GREETER_ROLES = (("ground", "background"), ("face", "surface"), ("raised", "raised"),
                 ("deep", "deep"), ("muted", "muted"), ("secondary", "secondary"),
                 ("text", "foreground"), ("accent", "accent"), ("highlight", "highlight"),
                 ("urgent", "urgent"), ("border", "border"), ("borderFocus", "border_focus"),
                 ("onAccent", "onAccent"), ("ink", "ink"))


def greeter_prefs(prefs):
    """The login's clock and motion settings: the shell's payload, else settings.json (an older
    shell, or the command line), else the shell's defaults; each value checked."""
    try:
        with open(os.path.join(CONFIG, "birthday", "settings.json")) as f:
            s = json.load(f)
        clock, anim = s.get("clock") or {}, s.get("animations") or {}
        saved = {"clock24": clock.get("show24Hour"), "clockSeconds": clock.get("showSeconds"),
                 "reduceMotion": anim.get("reduceMotion"),
                 "motionScale": {"slow": 1.8, "fast": 0.5, "instant": 0.0}.get(anim.get("speed"), 1.0)}
    except (OSError, ValueError, AttributeError):
        saved = {}
    prefs = prefs if isinstance(prefs, dict) else {}
    out = {}
    for key, default in GREETER_PREFS.items():
        out[key] = default
        for v in (prefs.get(key), saved.get(key)):
            if isinstance(default, bool) and isinstance(v, bool):
                out[key] = v
                break
            if (isinstance(default, float) and isinstance(v, (int, float))
                    and not isinstance(v, bool) and 0 <= v <= 10):
                out[key] = float(v)
                break
    theme = prefs.get("theme")
    out["theme"] = theme if isinstance(theme, str) and re.fullmatch(r"[a-z0-9-]{1,32}", theme) else ""
    return out


def greeter_conf(r, prefs, size):
    """theme.conf.user for the login theme: SDDM merges it over the theme's own theme.conf.
    Plain values only (no paths, no commas: QSettings would read a list)."""
    p = greeter_prefs(prefs)
    cw, ch, cols, rows = ascii_geometry(size)
    ink = r.get("ink")
    colours = {}
    for key, src in GREETER_ROLES:
        c = r.get(src)
        if isinstance(c, str) and re.fullmatch(r"#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?", c):
            colours[key] = c[:7].lower()
    if "ground" in colours:
        colours.setdefault("onAccent", colours["ground"])
    if "accent" in colours:
        colours.setdefault("ink", colours["accent"])

    def flag(b):
        return "true" if b else "false"
    lines = ["; Written by apply-app-theme.py (birthday) on every theme export.",
             "[General]", "version=1", "theme=%s" % p["theme"]]
    lines += ["%s=%s" % (key, colours[key]) for key, _ in GREETER_ROLES if key in colours]
    lines += ["paper=%s" % flag(ink), "light=%s" % flag(r.get("light") is True),
              "cols=%d" % cols, "rows=%d" % rows, "cellWidth=%d" % cw, "cellHeight=%d" % ch,
              "outputWidth=%d" % size[0], "outputHeight=%d" % size[1],
              "ramp=%d" % len(ASCII_RAMP), "gamma=%s" % ASCII_GAMMA,
              "cellGround=%s" % (0.0 if ink else ASCII_GROUND), "bold=%s" % ASCII_BOLD,
              "clock24=%s" % flag(p["clock24"]), "clockSeconds=%s" % flag(p["clockSeconds"]),
              "reduceMotion=%s" % flag(p["reduceMotion"]), "motionScale=%s" % p["motionScale"]]
    return "\n".join(lines) + "\n"


def greeter_source(r):
    """The picture the login's ASCII field is made from: the still, or a video's first frame."""
    src = r.get("wallpaper") or ""
    if r.get("realWall"):
        # The shell has no wallpaper service then; the login keeps the last picture chosen.
        src = read_text(os.path.join(CACHE, "birthday", "wallp",
                                     "current_wallpaper_path.txt")) or ""
        src = src.strip()
    if src.lower().endswith(VIDEO_SUFFIXES):
        src = os.path.join(CACHE, "birthday", "wallp", "video-first.png")
    return src if src and os.path.isfile(src) else None


def gray_png(path, data, w, h):
    """Writes 8-bit grey `data` (w x h) as a PNG, atomically; False on failure."""
    tmp = path + ".tmp.png"
    try:
        subprocess.run(["magick", "-size", "%dx%d" % (w, h), "-depth", "8", "gray:-", "-strip",
                        "-define", "png:color-type=0", "-define", "png:bit-depth=8", tmp],
                       input=data, check=True, timeout=60, capture_output=True)
    except (OSError, subprocess.SubprocessError):
        return False
    os.chmod(tmp, 0o644)
    os.replace(tmp, path)
    return True


def write_greeter(r, prefs=None):
    """Leaves the login theme's data in GREETER_DIR: theme.conf.user (palette, settings, grid),
    levels.png (brightness per cell), glyphs.png (the ramp's glyphs) and raster.png (the same
    field as a picture, its fallback). Each file is only rewritten when what it depends on
    changed: the rendering is the desktop's own when that one is current. None: no greeter."""
    d = GREETER_DIR
    if not os.path.isdir(d) or not os.access(d, os.W_OK):
        return None
    size = output_size()
    cw, ch, cols, rows = ascii_geometry(size)
    notes = []
    src = greeter_source(r)
    if src:
        levels, glyphs = os.path.join(d, "levels.png"), os.path.join(d, "glyphs.png")
        key = json.dumps([src, os.path.getmtime(src), size, ASCII_RAMP, ASCII_GAMMA, ASCII_BOLD,
                          ASCII_CONTRAST, ASCII_ROWS, cw, ch])
        if (read_text(os.path.join(d, "levels.key")) != key or not os.path.exists(levels)
                or not os.path.exists(glyphs)):
            lum, strip = cell_levels(src, size), glyph_strip(cw, ch)
            if (lum is not None and strip is not None and gray_png(levels, lum, cols, rows)
                    and gray_png(glyphs, strip, len(ASCII_RAMP) * cw, ch)):
                atomic_write(os.path.join(d, "levels.key"), key)
            else:
                notes.append("ASCII field failed")
        out = os.path.join(d, "raster.png")
        key = raster_key(src, r, size)
        desk = os.path.join(CACHE, "birthday", "wallp", "raster.png")
        if read_text(out + ".key") != key or not os.path.exists(out):
            if read_text(desk + ".key") == key and os.path.exists(desk):
                shutil.copyfile(desk, out + ".tmp.png")
                os.replace(out + ".tmp.png", out)
                atomic_write(out + ".key", key)
            elif not raster_wallpaper(src, r, size, out):
                notes.append("fallback picture failed")
            if os.path.exists(out):
                os.chmod(out, 0o644)
    else:
        notes.append("no wallpaper picture")
    # Last, so the grid it describes is already on disk.
    atomic_write(os.path.join(d, "theme.conf.user"), greeter_conf(r, prefs, size))
    return "greeter: %s%s" % (d, "".join(" (%s)" % n for n in notes))


def main():
    cache = os.path.join(os.environ.get("XDG_CACHE_HOME") or os.path.join(HOME, ".cache"),
                         "birthday", "app-theme.json")
    # Asked by `birthday-shell wall` (wall.rs): show a still (or a video's bridge frame) at once, rendered
    # with the palette last exported; the export re-renders it if the new wallpaper moves the hue.
    if len(sys.argv) == 3 and sys.argv[1] in ("--raster-wallpaper", "--mpv-shader-opts"):
        try:
            with open(cache) as f:
                r = json.load(f).get("raster")
        except (OSError, ValueError):
            r = None
        if not isinstance(r, dict):
            return 1
        if sys.argv[1] == "--mpv-shader-opts":
            shaders, opts = video_shaders(r)
            if shaders:
                print("glsl-shaders=%s glsl-shader-opts=%s" % (":".join(shaders), opts))
            return 0
        out = still_wallpaper(sys.argv[2], r, output_size())
        if not out:
            return 1
        lilithctl("wallpaper", out)
        return 0
    # The login theme's data alone: from the last export (greeter.sh install), or from a
    # payload file (scripts/greeter/preview.sh).
    if (len(sys.argv) == 2 and sys.argv[1] == "--greeter"
            or len(sys.argv) == 3 and sys.argv[1] == "--greeter-from"):
        path = cache if len(sys.argv) == 2 else sys.argv[2]
        try:
            with open(path) as f:
                t = json.load(f)
        except (OSError, ValueError):
            t = None
        r = t.get("raster") if isinstance(t, dict) else None
        if not isinstance(r, dict):
            print("greeter: no raster set in %s" % path, file=sys.stderr)
            return 1
        msg = write_greeter(r, t.get("greeter"))
        print(msg or "greeter: %s is missing or not writable" % GREETER_DIR)
        return 0 if msg else 1
    if len(sys.argv) == 2 and sys.argv[1] == "--reapply":
        with open(cache) as f:
            raw = f.read()
    elif len(sys.argv) == 2:
        raw = sys.argv[1]
    else:
        print("usage: apply-app-theme.py '<json>' | --reapply | --greeter | --greeter-from FILE",
              file=sys.stderr)
        return 2
    t = json.loads(raw)
    for key in ("face", "text", "textSecondary", "textFaint", "accent", "chipBg", "chipBorder",
                "chipActiveBg", "chipActiveBorder", "popupFace", "popupText", "mode"):
        if key not in t:
            print("missing %s" % key, file=sys.stderr)
            return 2

    atomic_write(cache, json.dumps(t, indent=2) + "\n")
    gtk_changed = write_gtk(t)
    icons_changed = write_icons(t)
    if isinstance(t.get("inks"), list):
        write_ghostty(t["inks"])
        write_discord(t["inks"])
        write_zen(t["inks"])
    if isinstance(t.get("raster"), dict):
        write_cava(t["raster"])
        msg = write_wallpaper(t["raster"])
        if msg:
            print(msg)
        msg = write_greeter(t["raster"], t.get("greeter"))
        if msg:
            print(msg)

    current_gtk = gsettings("get", "gtk-theme")
    current_icons = gsettings("get", "icon-theme")
    # Flip only on a real change, or to adopt the theme the first time.
    if gtk_changed or current_gtk not in OURS:
        print(flip("gtk-theme", "themes", ADWAITA_GTK))
    if icons_changed or current_icons not in OURS:
        print(flip("icon-theme", "icons", ADWAITA_ICONS))
    return 0


if __name__ == "__main__":
    sys.exit(main())
