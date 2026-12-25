// mpv/libplacebo user shader: the raster look for video wallpapers in the Lilith session
// (docs/LILITH.md). The same ASCII rendering as the stills made by apply-app-theme.py: the
// picture becomes rows of characters whose ink follows each cell's brightness, coloured from
// the ground through the deep tone to the accent. The glyphs are small built-in bitmaps, so the
// whole effect is one pass over the output, with no texture to load. Colours arrive as
// parameters (glsl-shader-opts), so a palette change is a property update over mpv's IPC, not a
// restart. Paper themes set `paper` 1 and send their ink as the accent: the same glyphs are
// printed straight from the paper to the ink, with no faint cell ground (a tinted block on paper).

//!PARAM ground_r
//!TYPE float
0.043
//!PARAM ground_g
//!TYPE float
0.012
//!PARAM ground_b
//!TYPE float
0.016
//!PARAM deep_r
//!TYPE float
0.349
//!PARAM deep_g
//!TYPE float
0.071
//!PARAM deep_b
//!TYPE float
0.082
//!PARAM accent_r
//!TYPE float
0.984
//!PARAM accent_g
//!TYPE float
0.216
//!PARAM accent_b
//!TYPE float
0.231
//!PARAM rows
//!TYPE float
104.0
//!PARAM paper
//!TYPE float
0.0

//!HOOK OUTPUT
//!BIND HOOKED
//!DESC birthday raster ASCII wallpaper

// " .,:;!ilI$#@" as 4x6 bitmaps: six rows of four bits, top row in the high nibble.
const int GLYPHS[12] = int[12](0x000000, 0x000004, 0x000048, 0x040040, 0x040048, 0x444404,
                               0x40C44E, 0xC4444E, 0xE4444E, 0x47C63E, 0x5F5F50, 0x69BB87);

vec4 hook() {
    // A 6 x 10 cell holds a 4 x 6 glyph with a one-pixel margin and two blank rows of leading,
    // as many rows as the stills use (ASCII_ROWS).
    float unit = HOOKED_size.y / (rows * 10.0);
    vec2 cellPx = vec2(6.0, 10.0) * unit;
    vec2 px = HOOKED_pos * HOOKED_size;
    vec2 cell = floor(px / cellPx);
    vec4 c = HOOKED_tex((cell + 0.5) * cellPx / HOOKED_size);
    // Frames get no auto-level as the stills do: the mid tones are lifted, then an S-curve keeps
    // the blacks black and lets the highlights reach the accent.
    float y = smoothstep(0.1, 0.9, pow(clamp(dot(c.rgb, vec3(0.2126, 0.7152, 0.0722)), 0.0, 1.0), 0.7));
    int level = int(min(11.0, floor(y * 12.0)));

    ivec2 g = ivec2(floor((px - cell * cellPx) / unit)) - ivec2(1, 2);
    float ink = 0.0;
    if (g.x >= 0 && g.x < 4 && g.y >= 0 && g.y < 6)
        ink = float((GLYPHS[level] >> ((5 - g.y) * 4 + (3 - g.x))) & 1);

    // Same curve as the stills: steep levels, a fifth of the brightness under the glyphs.
    float v = pow((float(level) + 1.0) / 12.0, 0.35) * mix(0.2 + 0.8 * ink, ink, paper);
    vec3 ground = vec3(ground_r, ground_g, ground_b);
    vec3 deep = vec3(deep_r, deep_g, deep_b);
    vec3 accent = vec3(accent_r, accent_g, accent_b);
    if (paper > 0.5)
        return vec4(mix(ground, accent, v), 1.0);
    vec3 o = v < 0.5 ? mix(ground, deep, v * 2.0) : mix(deep, accent, v * 2.0 - 1.0);
    return vec4(o, 1.0);
}
