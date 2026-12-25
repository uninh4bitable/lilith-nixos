/*
 * Lilith configuration for the Birthday session (docs/LILITH.md).
 * Based on the lilith-dotfiles rice by ceapeapea (lilith/config.h); changes:
 * colours come from a runtime palette (src/palette.h, patch 0002) instead of a
 * compiled pywal header, so a theme change recolours the compositor live.
 */

/* wlroots log verbosity: WLR_SILENT, WLR_ERROR, WLR_INFO or WLR_DEBUG. */
static int log_level = WLR_ERROR;

/* --- Runtime palette ---
 * Read at startup and on `lilithctl reload-colors` from $XDG_CONFIG_HOME/lilith/palette,
 * which Birthday writes with every theme. The defaults are the
 * crimson raster theme, so a missing file still gives the intended look. */
enum { PalBackground, PalSurface, PalForeground, PalMuted, PalAccent, PalUrgent,
       PalBorder, PalBorderFocus, PalWall, PalCount };
static const char *const palette_names[PalCount] = {
	"background", "surface", "foreground", "muted", "accent", "urgent",
	"border", "border_focus", "wall",
};
static const uint32_t palette_defaults[PalCount] = {
	0x0b0304ff,  /* background: canvas behind the wallpaper */
	0x1c0809ff,  /* surface: window backdrop, unfocused borders */
	0xe13a42ff,  /* foreground */
	0x8c2129ff,  /* muted */
	0xfb373bff,  /* accent */
	0xff6a5eff,  /* urgent */
	0x1c0809ff,  /* border: unfocused windows (blends into the surface) */
	0xfb373bff,  /* border_focus */
	0,           /* wall: Real Wall's inverted ground; none = the brightest role */
};

/* Split configuration files: */
#include "config/config_appearance.h"  /* borders, colors, wallpaper, spawn region */
#include "config/config_animation.h"  /* open/close/zoom/canvas animations, inertia */
#include "config/config_abyss.h"  /* how many windows the black hole keeps */
#include "config/config_input.h"  /* keyboard, touchpad, tablet settings */

/* Copies palette[] into every colour above; run at startup and on each reload. */
static void
palette_apply(void)
{
	palette_set(rootcolor, palette[PalBackground]);
	palette_set(wallpaper_bgcolor, palette[PalBackground]);
	palette_set(fullscreen_bg, palette[PalBackground]);

	palette_set(focused_inner_border_color, palette[PalSurface]);
	palette_set(urgent_inner_border_color, palette[PalSurface]);
	palette_set(unfocused_inner_border_color, palette[PalSurface]);
	palette_set(focused_outer_border_color, palette[PalBorderFocus]);
	palette_set(urgent_outer_border_color, palette[PalUrgent]);
	palette_set(unfocused_outer_border_color, palette[PalBorder]);

	palette_set(spawnregion_inner_border_color, palette[PalAccent]);
	palette_set(spawnregion_outer_border_color, palette_alpha(palette[PalSurface], 0xc0));
}

/* Per-output rules, matched by output-name substring (e.g. "eDP-1").
 * Fields: { name (NULL = any output), scale, transform, x, y (-1 = automatic),
 *           resx, resy, refresh (custom mode only), mode (index into the output's
 *           mode list; -1 = custom mode), adaptive sync }
 * Mode 0 is the output's preferred mode (1920x1080@144 on the laptop panel);
 * adaptive sync off, the Lilith default. */
static const MonitorRule monrules[] = {
	/* scripts/lilith/sandbox.sh: headless output at the panel's size, for screenshots. */
	{ "HEADLESS", 1, WL_OUTPUT_TRANSFORM_NORMAL, -1, -1, 1920, 1080, 60.0f, -1, 0 },
	{ NULL, 1, WL_OUTPUT_TRANSFORM_NORMAL, -1, -1, 0, 0, 0.0f, 0, 0 },
};

/* Key and mouse bindings. Included last because the tables refer to handler
 * functions declared in lilith.c. */
#include "config/config_keys.h"
