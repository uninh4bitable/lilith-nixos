/* --- Focus --- */
static const int sloppyfocus                       = 1;  /* 1 = focus follows the mouse pointer */

/* Colours below are filled from the runtime palette by palette_apply() (config.h). */

/* Background color of the empty canvas. */
static float rootcolor[4];

/* --- Wallpaper ---
 * Static wallpapers are drawn by the compositor so they follow the canvas (zoom and
 * parallax pan); Birthday sets the image at runtime with `lilithctl wallpaper PATH`.
 * Animated wallpapers are an mpvpaper layer above this one (docs/LILITH.md). */
static const char *wallpaper_path = "";  /* image at startup; "" = none until the shell sets one */
static float wallpaper_bgcolor[4];  /* fill color shown where the image does not cover the monitor */
static const double wallpaper_zoom_strength = 0.35;  /* exponent applied to the zoom factor; 1.0 = zooms with the windows, 0 = never zooms */
static const double wallpaper_pan_factor = 0.15;  /* share of the canvas pan applied to the wallpaper; 1.0 = moves with windows, 0 = fixed, in between = parallax */

/* --- Window borders: each window has an inner and an outer border ---
 * Raster look: a thin surface-coloured inner gap and a 2 px outer line that only lights
 * up (accent) on the focused window, like the reference terminals. */
static const unsigned int innerborderpx = 2;
static float focused_inner_border_color[4];
static float urgent_inner_border_color[4];
static float unfocused_inner_border_color[4];

static const unsigned int outerborderpx = 2;
static float focused_outer_border_color[4];
static float urgent_outer_border_color[4];
static float unfocused_outer_border_color[4];

/* App ids of windows that draw their own edge, and have no border: the flesh of the terminal
 * (config/ghostty) ends ragged, and it is the flesh that dims when the window is not focused. */
static const char *const borderless[] = { "com.mitchellh.ghostty", "dev.tgt.Telegram", "dev.tidal.Player", "zen-beta" };

/* What a folded group and a wormhole say, as fontconfig patterns: the first font, then where it has no glyph. */
static const char *symbolfonts[] = { "Gallant Raster Term:size=12", "Symbols Nerd Font:size=12" };

/* Gap in pixels between windows when they snap to each other while being
 * moved or resized; negative values make neighbouring borders overlap. */
#define WINDOW_GAP 6

/* --- Spawn region: the rectangle drawn while dragging out an area on the
 *     empty canvas to choose where a new window opens --- */

/* Where new windows open: 1 = around the pointer, all of them in view; 0 = in the middle of the view
 * (patch 0062). A dialog always opens in the middle. */
static const int spawnatcursor = 1;

static const unsigned int spawnregion_innerborderpx  = 1;
static const unsigned int spawnregion_outerborderpx  = 1;  /* outer border width in pixels */
static float spawnregion_inner_border_color[4];
static float spawnregion_outer_border_color[4];

/* Background color behind fullscreen windows. */
static float fullscreen_bg[4];
