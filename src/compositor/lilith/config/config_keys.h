/*
 * Key and mouse bindings for the Birthday session on Lilith.
 * Binding format: { modifiers, key, function, argument }
 * The first matching entry in keys[] wins.
 *
 * Merge of the lilith-dotfiles rice (canvas: zoom, pan, focus by direction) and the
 * keymap the user already knows (panels, apps, media keys).
 * Where both claimed a key, the binding of the shell stays and the canvas action moves:
 *   focus by direction  Super+W/A/S/D  ->  Super+H/J/K/L (as in the Hyprland session)
 *   zoom to fit         Super+Z        ->  Super+Shift+Z (Super+Z is the music panel)
 *   close window        Super+C        ->  Super+Q (Super+C is the calendar)
 *   terminal            Super+Q        ->  Super+X (Super+Q closes the window)
 * The full table is in docs/LILITH.md.
 */

/* Main modifier: Super (Logo) key. */
#define MODKEY WLR_MODIFIER_LOGO

/* Helper: run a shell command string via /bin/sh -c, e.g. SHCMD("cmd | cmd"). */
#define SHCMD(cmd) { .v = (const char*[]){ "/bin/sh", "-c", cmd, NULL } }

/* Where the shell keeps its scripts (docs/DECISIONS.md D59). */
#define SHELLDIR "${XDG_CONFIG_HOME:-$HOME/.config}/birthday/shell"
#define PANEL(name) SHCMD(SHELLDIR "/scripts/birthday-ipc.sh " name)
#define SCRIPT(cmd) SHCMD(SHELLDIR "/scripts/" cmd)
/* Focus an app if it is open (panning it into view), else start it:
 * the canvas counterpart of the Hyprland special-workspace toggles. */
#define RAISE(appid, cmd) { .v = &(const RaiseCommand){ appid, \
	SHCMD("lilithctl focus " appid " >/dev/null 2>&1 || exec " cmd) } }

static const char *termcmd[] = { "ghostty", NULL };  /* terminal */

/* Keyboard bindings. */
static const Key keys[] = {
	/* --- Apps --- */
	{ MODKEY,                    XKB_KEY_x,           spawnapp,         {.v = termcmd} },  /* Super+X: terminal */
	{ MODKEY,                    XKB_KEY_b,           spawnapp,         SHCMD("exec zen-browser") },  /* Super+B: browser */
	{ MODKEY,                    XKB_KEY_n,           spawnapp,         SHCMD("exec thunar") },  /* Super+N: file manager */
	{ MODKEY,                    XKB_KEY_d,           special_toggle,   {0} },  /* Super+D: the program of LILITH_SPECIAL above the canvas */
	{ MODKEY|WLR_MODIFIER_CTRL,  XKB_KEY_d,           special_transfer, {0} },  /* Super+Ctrl+D: that program from there to the canvas */
	{ MODKEY,                    XKB_KEY_m,           raiseapp,         RAISE("dev.tidal.Player", "ghostty --class=dev.tidal.Player --title=TIDAL -e tidal-player") },  /* Super+M: TIDAL, in a terminal of its own */
	{ MODKEY,                    XKB_KEY_t,           raiseapp,         RAISE("dev.tgt.Telegram", "ghostty --class=dev.tgt.Telegram --title=Telegram -e tgt") },  /* Super+T: Telegram, in a terminal of its own */
	/* Desk windows of the reference session: they live on the canvas like any window. */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_D,           spawn,            SCRIPT("toggle-clock.sh") },  /* Super+Shift+D: block-digit clock */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_V,           spawn,            SHCMD("c=\"${XDG_CONFIG_HOME:-$HOME/.config}/cava/raster.conf\"; [ -f \"$c\" ] || c=; exec ghostty --title=visualizer -e cava ${c:+-p \"$c\"}") },  /* Super+Shift+V: audio visualizer, raster cava config when the shell wrote one */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_F,           spawn,            SHCMD("exec ghostty --title=fetch -e sh -c 'fastfetch; exec sleep infinity'") },  /* Super+Shift+F: system info */
	/* Super+Escape: save window internals, state and a screenshot to ~/.local/state/lilith for a
	 * bug report. Keys keep working when windows stop repainting, so this still runs then. */
	{ MODKEY,                    XKB_KEY_Escape,      spawn,            SHCMD("d=\"${XDG_STATE_HOME:-$HOME/.local/state}/lilith\"; f=\"$d/debug-$(date +%Y%m%dT%H%M%S)\"; mkdir -p \"$d\"; { lilithctl debug; lilithctl state; echo; systemctl --user show birthday.service -p MemoryCurrent -p MemoryPeak; grep -E '^(anon|file|shmem|kernel) ' /sys/fs/cgroup$(cut -d: -f3 /proc/$(systemctl --user show -p MainPID --value birthday.service)/cgroup)/memory.stat; ps -eo rss=,comm= --sort=-rss | head -12; } >\"$f.txt\" 2>&1; timeout 3 grim \"$f.png\"; notify-send -t 3000 Lilith \"debug saved: $f.txt\"") },

	/* --- Panels of Birthday --- */
	{ MODKEY,                    XKB_KEY_r,           spawn,            PANEL("launcher") },
	{ MODKEY,                    XKB_KEY_space,       spawn,            PANEL("launcher") },
	{ MODKEY,                    XKB_KEY_w,           spawnwallpaper,   PANEL("wallpaper") },
	{ MODKEY,                    XKB_KEY_z,           spawn,            PANEL("music") },
	{ MODKEY,                    XKB_KEY_u,           spawn,            PANEL("volume") },
	{ MODKEY,                    XKB_KEY_v,           spawn,            PANEL("clipboard") },
	{ MODKEY,                    XKB_KEY_s,           spawn,            PANEL("screenshot-gallery") },
	{ MODKEY,                    XKB_KEY_i,           spawn,            PANEL("wifi") },
	{ MODKEY,                    XKB_KEY_e,           spawn,            PANEL("bluetooth") },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_T,           spawn,            PANEL("timer") },
	{ MODKEY,                    XKB_KEY_c,           spawn,            SCRIPT("toggle-calendar.sh") },
	{ MODKEY,                    XKB_KEY_comma,       spawn,            SCRIPT("toggle-settings.sh") },
	{ MODKEY,                    XKB_KEY_slash,       spawn,            SCRIPT("toggle-settings.sh keybinds") },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_I,           spawn,            SCRIPT("idle_inhibitor.sh") },
	{ MODKEY,                    XKB_KEY_g,           spawn,            SCRIPT("game-mode.sh") },
	/* What the bar has no buttons for, on the number pad: / * - . (the main row keeps its own).
	 * With Num Lock off the last one is Delete. */
	{ MODKEY,                    XKB_KEY_KP_Divide,   spawn,            SCRIPT("shell.sh call night toggle") },
	{ MODKEY,                    XKB_KEY_KP_Multiply, spawn,            SCRIPT("shell.sh call power toggle") },
	{ MODKEY,                    XKB_KEY_KP_Subtract, spawn,            SCRIPT("shell.sh call panel toggle notification") },
	{ MODKEY,                    XKB_KEY_KP_Decimal,  spawn,            SCRIPT("shell.sh call recorder toggle") },
	{ MODKEY,                    XKB_KEY_KP_Separator, spawn,           SCRIPT("shell.sh call recorder toggle") },
	{ MODKEY,                    XKB_KEY_KP_Delete,   spawn,            SCRIPT("shell.sh call recorder toggle") },

	/* --- Windows --- */
	{ MODKEY,                    XKB_KEY_q,           killclient,       {0} },  /* Super+Q: close */
	{ MODKEY,                    XKB_KEY_f,           togglefullscreen, {0} },  /* Super+F: fullscreen */
	{ MODKEY,                    XKB_KEY_Tab,         focusstackcenter, {.i = +1} },  /* Super+Tab: next window, centred */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_ISO_Left_Tab, focusstackcenter, {.i = -1} },  /* Super+Shift+Tab: previous window */
	{ MODKEY,                    XKB_KEY_o,           centerwindow,     {0} },  /* Super+O: centre the view on the focused window */
	/* Focus by direction (0 = up, 1 = left, 2 = down, 3 = right): vim keys and arrows. */
	{ MODKEY,                    XKB_KEY_k,           focusdir,         {.ui = 0} },
	{ MODKEY,                    XKB_KEY_h,           focusdir,         {.ui = 1} },
	{ MODKEY,                    XKB_KEY_j,           focusdir,         {.ui = 2} },
	{ MODKEY,                    XKB_KEY_l,           focusdir,         {.ui = 3} },
	{ MODKEY,                    XKB_KEY_Up,          focusdir,         {.ui = 0} },
	{ MODKEY,                    XKB_KEY_Left,        focusdir,         {.ui = 1} },
	{ MODKEY,                    XKB_KEY_Down,        focusdir,         {.ui = 2} },
	{ MODKEY,                    XKB_KEY_Right,       focusdir,         {.ui = 3} },

	/* --- Canvas --- */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_Z,           zoomfit,          {0} },  /* Super+Shift+Z: zoom out until every window fits */
	{ MODKEY,                    XKB_KEY_equal,       zoom,             {.f = +0.25f} },  /* Super+=: zoom in */
	{ MODKEY,                    XKB_KEY_minus,       zoom,             {.f = -0.25f} },  /* Super+-: zoom out */
	{ MODKEY,                    XKB_KEY_Home,        homecanvas,       {0} },  /* Super+Home: canvas home */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_Left,        movecanvas,       {.i = 0} },  /* Super+Shift+arrows: pan the canvas */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_Right,       movecanvas,       {.i = 1} },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_Up,          movecanvas,       {.i = 2} },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_Down,        movecanvas,       {.i = 3} },
	{ MODKEY|WLR_MODIFIER_CTRL,  XKB_KEY_z,           chronos_key,      {.v = "undo"} },  /* Super+Ctrl+Z: put the windows back as before the last move */
	{ MODKEY|WLR_MODIFIER_CTRL|WLR_MODIFIER_SHIFT, XKB_KEY_Z, chronos_key, {.v = "redo"} },  /* Super+Ctrl+Shift+Z: undo that */
	{ MODKEY|WLR_MODIFIER_ALT,   XKB_KEY_g,           nexus_key,        {.v = "link"} },  /* Super+Alt+G: group the window with the one focused before it */
	{ MODKEY|WLR_MODIFIER_ALT,   XKB_KEY_u,           nexus_key,        {.v = "unlink"} },  /* Super+Alt+U: take the window out of its group */
	{ MODKEY|WLR_MODIFIER_ALT,   XKB_KEY_w,           wormhole_key,     {0} },  /* Super+Alt+W: one end of a wormhole at the pointer, then the other */
	{ MODKEY|WLR_MODIFIER_ALT,   XKB_KEY_f,           nexus_key,        {.v = "toggle"} },  /* Super+Alt+F: fold the group into a symbol, or unfold it */

	/* --- Tethers (docs/TETHERS.md) --- */
	{ MODKEY,                    XKB_KEY_a,           tether_key,       {.i = TetherReach} },  /* Super+A: flesh out of this window, and into the one that has the focus the second time */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_A,           tether_key,       {.i = TetherHaul} },  /* Super+Shift+A: it hauls the other window here, and back */
	{ MODKEY|WLR_MODIFIER_CTRL,  XKB_KEY_a,           tether_key,       {.i = TetherFollow} },  /* Super+Ctrl+A: the view follows it to the other window */

	/* --- The abyss (docs/ABYSS.md) --- */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_1,           abyss_send,       {.i = 1} },  /* Super+Shift+1..9: the black hole takes the window there */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_2,           abyss_send,       {.i = 2} },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_3,           abyss_send,       {.i = 3} },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_4,           abyss_send,       {.i = 4} },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_5,           abyss_send,       {.i = 5} },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_6,           abyss_send,       {.i = 6} },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_7,           abyss_send,       {.i = 7} },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_8,           abyss_send,       {.i = 8} },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_9,           abyss_send,       {.i = 9} },
	{ MODKEY,                    XKB_KEY_1,           abyss_call,       {.i = 1} },  /* Super+1..9: it gives back all that are there, or takes them again */
	{ MODKEY,                    XKB_KEY_2,           abyss_call,       {.i = 2} },
	{ MODKEY,                    XKB_KEY_3,           abyss_call,       {.i = 3} },
	{ MODKEY,                    XKB_KEY_4,           abyss_call,       {.i = 4} },
	{ MODKEY,                    XKB_KEY_5,           abyss_call,       {.i = 5} },
	{ MODKEY,                    XKB_KEY_6,           abyss_call,       {.i = 6} },
	{ MODKEY,                    XKB_KEY_7,           abyss_call,       {.i = 7} },
	{ MODKEY,                    XKB_KEY_8,           abyss_call,       {.i = 8} },
	{ MODKEY,                    XKB_KEY_9,           abyss_call,       {.i = 9} },
	{ MODKEY,                    XKB_KEY_0,           abyss_orbit,      {0} },  /* Super+0: the pupil is the hole, and all that is stored circles it, to choose one */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_0,           abyss_orbit,      {0} },

	/* --- Monitors --- */
	{ MODKEY,                    XKB_KEY_period,      focusmon,         {.i = WLR_DIRECTION_RIGHT} },  /* Super+.: next monitor */
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_greater,     tagmon,           {.i = WLR_DIRECTION_RIGHT} },  /* Super+Shift+.: window to next monitor */

	/* --- Screenshots (scripts of Birthday) --- */
	{ 0,                         XKB_KEY_Print,       spawn,            SCRIPT("take-screenshot.sh screen") },
	{ MODKEY,                    XKB_KEY_F12,         spawn,            SCRIPT("take-screenshot.sh screen") },
	{ WLR_MODIFIER_SHIFT,        XKB_KEY_Print,       spawn,            SCRIPT("take-screenshot.sh region") },
	{ MODKEY|WLR_MODIFIER_SHIFT, XKB_KEY_F12,         spawn,            SCRIPT("take-screenshot.sh region") },
	{ WLR_MODIFIER_CTRL,         XKB_KEY_Print,       spawn,            PANEL("screenshot-menu") },
	{ MODKEY|WLR_MODIFIER_CTRL,  XKB_KEY_F12,         spawn,            PANEL("screenshot-menu") },

	/* --- Media keys: same scripts and on-screen panels as the Hyprland session --- */
	{ 0, XKB_KEY_XF86AudioRaiseVolume,  spawn, SHCMD(SHELLDIR "/scripts/volume-key.sh up && " SHELLDIR "/scripts/birthday-ipc.sh open volume") },
	{ 0, XKB_KEY_XF86AudioLowerVolume,  spawn, SHCMD(SHELLDIR "/scripts/volume-key.sh down && " SHELLDIR "/scripts/birthday-ipc.sh open volume") },
	{ 0, XKB_KEY_XF86AudioMute,         spawn, SHCMD("pactl set-sink-mute @DEFAULT_SINK@ toggle && " SHELLDIR "/scripts/birthday-ipc.sh open volume") },
	{ 0, XKB_KEY_XF86AudioMicMute,      spawn, SHCMD("pactl set-source-mute @DEFAULT_SOURCE@ toggle && " SHELLDIR "/scripts/birthday-ipc.sh open volume") },
	{ 0, XKB_KEY_XF86MonBrightnessUp,   spawn, SHCMD("brightnessctl --class backlight set +5% && " SHELLDIR "/scripts/birthday-ipc.sh open brightness") },
	{ 0, XKB_KEY_XF86MonBrightnessDown, spawn, SHCMD("brightnessctl --class backlight -n set 5%- && " SHELLDIR "/scripts/birthday-ipc.sh open brightness") },
	{ 0, XKB_KEY_XF86AudioPlay,         spawn, SHCMD("exec playerctl play-pause") },
	{ 0, XKB_KEY_XF86AudioNext,         spawn, SHCMD("exec playerctl next") },
	{ 0, XKB_KEY_XF86AudioPrev,         spawn, SHCMD("exec playerctl previous") },

	/* Explicit session exit. */
	{ WLR_MODIFIER_CTRL|WLR_MODIFIER_ALT, XKB_KEY_Terminate_Server, quit, {0} },
/* Ctrl+Alt+F1..F12: switch to the virtual terminal n. */
#define CHVT(n) { WLR_MODIFIER_CTRL|WLR_MODIFIER_ALT,XKB_KEY_XF86Switch_VT_##n, chvt, {.ui = (n)} }
	CHVT(1), CHVT(2), CHVT(3), CHVT(4), CHVT(5), CHVT(6),
	CHVT(7), CHVT(8), CHVT(9), CHVT(10), CHVT(11), CHVT(12),
};

/* Mouse bindings. Format: { click target, modifiers, button, function, argument }
 * Targets: ClkClient = window, ClkRoot = empty canvas. SCROLL_UP/SCROLL_DOWN are the scroll wheel. */
static const Button buttons[] = {
	{ ClkClient, MODKEY, BTN_LEFT,   moveresize,     {.ui = CurMove} },  /* Super+left drag on a window: move it, pushing the windows in its way */
	{ ClkClient, MODKEY|WLR_MODIFIER_CTRL, BTN_LEFT, moveover, {.ui = CurMove} },  /* Super+Ctrl+left drag on a window: move it over the others */
	{ ClkClient, MODKEY, BTN_RIGHT,  moveresize,     {.ui = CurResize} },  /* Super+right drag on a window: resize it */
	{ ClkClient, MODKEY|WLR_MODIFIER_SHIFT, BTN_LEFT, movecanvasmouse, {.f = 1} },  /* Super+Shift+left drag on a window: pan the canvas */
	{ ClkRoot, MODKEY|WLR_MODIFIER_SHIFT, BTN_LEFT, movecanvasmouse, {.f = 1} },  /* Super+Shift+left drag on empty canvas: pan the canvas */
	{ ClkRoot, 0, BTN_LEFT, movecanvasmouse, {.f = 1} },  /* left drag on empty canvas: pan the canvas */
	{ ClkRoot, 0,      BTN_RIGHT, region_start, {0} },  /* draw, then launch */
	{ ClkRoot, MODKEY, BTN_RIGHT, region_start, {0} },  /* hold a launcher, then draw */
	{ ClkClient, MODKEY, SCROLL_UP,   zoom, {.f = +0.25f} },  /* Super+scroll up over a window: zoom in */
	{ ClkClient, MODKEY, SCROLL_DOWN, zoom, {.f = -0.25f} },  /* Super+scroll down over a window: zoom out */
	{ ClkRoot, MODKEY, SCROLL_UP,   zoom, {.f = +0.25f} },  /* Super+scroll up over empty canvas: zoom in */
	{ ClkRoot, MODKEY, SCROLL_DOWN, zoom, {.f = -0.25f} },  /* Super+scroll down over empty canvas: zoom out */
	{ ClkRoot, 0, SCROLL_UP,   zoom, {.f = +0.25f} },  /* scroll up over empty canvas: zoom in */
	{ ClkRoot, 0, SCROLL_DOWN, zoom, {.f = -0.25f} },  /* scroll down over empty canvas: zoom out */
};
