#version 440
// The login's ASCII wallpaper, live (components/AsciiField.qml). At rest it is apply-app-theme.py's
// raster_wallpaper pixel for pixel: each cell's level (levels.png) picks a Gallant glyph
// (glyphs.png); its ink, lifted by the level's brightness over a faint cell ground, runs through
// the theme's ramp (dark: ground -> deep -> accent, Paper: ground -> ink). On top, while they run:
// the print sweep (a block head, then random glyphs that settle), typing ripples, the tear of a
// failed login and the erase sweep of the exit. Everything moves by whole cells and glyphs.

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 viewSize;      // the item, px
    vec2 grid;          // columns, rows
    vec2 cellPx;        // a cell on screen, px
    vec2 origin;        // the grid's top-left on screen, px
    vec2 glyphCell;     // a glyph in glyphs.png, texels
    float rampCount;
    float gamma;
    float cellGround;
    float paper;
    vec4 ground;
    vec4 deep;
    vec4 accent;
    vec4 inkColor;
    float printT;       // s since the print began; negative before it, large once printed
    float printDur;     // s until the last cell is printed
    float time;         // s; advances only while something moves
    vec4 ripple0;       // x, y (px), birth (s), strength
    vec4 ripple1;
    vec4 ripple2;
    vec4 ripple3;
    float tearAmt;      // 1 -> 0 over a failed login's glitch
    vec4 tearBand;      // x, y, w, h (px)
    float unprintT;     // 0 -> past 1: share of the sweep erased
};

layout(binding = 1) uniform sampler2D levels;
layout(binding = 2) uniform sampler2D glyphs;

const float HEAD = 0.04;            // s of solid block on a newly printed cell
const float DECODE = 0.12;          // s of random glyphs before it settles
const float RIPPLE_SPEED = 1800.0;  // px/s
const float RIPPLE_LIFE = 0.6;      // s

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float levelAt(vec2 c) {
    float lum = floor(texture(levels, (c + 0.5) / grid).r * 255.0 + 0.5);
    return min(rampCount - 1.0, floor(lum * rampCount / 256.0));
}

// The 8-bit value the export gives a cell of `level` at the cell fraction f.
float shade(float level, vec2 f) {
    vec2 t = min(floor(f * glyphCell), glyphCell - 1.0);
    vec2 uv = (vec2(level * glyphCell.x, 0.0) + t + 0.5) / vec2(rampCount * glyphCell.x, glyphCell.y);
    float ink = floor(texture(glyphs, uv).r * 255.0 + 0.5);
    float v = pow((level + 1.0) / rampCount, gamma);
    return min(255.0, floor(v * (cellGround * 255.0 + (1.0 - cellGround) * ink)));
}

vec3 ramp(float g) {
    if (paper > 0.5)
        return mix(ground.rgb, inkColor.rgb, g / 255.0);
    return g < 128.0 ? mix(ground.rgb, deep.rgb, g / 127.0)
                     : mix(deep.rgb, accent.rgb, (g - 128.0) / 127.0);
}

// What a ripple does to the cell centred at p: levels lifted (0..3), and 1 if it scrambles it.
vec2 ripple(vec4 r, vec2 p) {
    float age = time - r.z;
    if (r.w <= 0.0 || age < 0.0 || age >= RIPPLE_LIFE)
        return vec2(0.0);
    float ring = abs(length(p - r.xy) - RIPPLE_SPEED * age) / (3.0 * cellPx.y);
    float k = max(0.0, 1.0 - ring) * (1.0 - age / RIPPLE_LIFE) * r.w;
    return vec2(floor(3.0 * k + 0.5), step(0.5, k));
}

void main() {
    vec2 px = qt_TexCoord0 * viewSize;
    vec2 q = (px - origin) / cellPx;
    vec2 c = floor(q);
    vec3 col = ground.rgb;
    if (all(greaterThanEqual(c, vec2(0.0))) && all(lessThan(c, grid))) {
        // The print sweep: each row left to right, each row a little after the one above.
        float rowSweep = 0.4 * printDur;
        float reveal = c.y * (printDur - rowSweep) / max(1.0, grid.y - 1.0)
                     + c.x * rowSweep / max(1.0, grid.x - 1.0);
        float at = reveal / max(printDur, 0.0001);
        float age = printT - reveal;
        if (age >= 0.0 && at >= unprintT) {
            if (age < HEAD || (unprintT > 0.0 && at < unprintT + 0.015)) {
                col = accent.rgb;
            } else {
                vec2 src = c;
                float scramble = age < HEAD + DECODE ? 1.0 : 0.0;
                if (tearAmt > 0.0 && px.x >= tearBand.x && px.x < tearBand.x + tearBand.z
                        && px.y >= tearBand.y && px.y < tearBand.y + tearBand.w) {
                    float h = hash12(vec2(c.y, floor(time * 24.0)));
                    src.x = clamp(c.x + floor((h - 0.5) * 12.0 * tearAmt + 0.5), 0.0, grid.x - 1.0);
                    scramble = max(scramble, step(1.0 - 0.6 * tearAmt, hash12(c + floor(time * 30.0))));
                }
                float level = levelAt(src);
                vec2 p = origin + (c + 0.5) * cellPx;
                vec2 r = max(max(ripple(ripple0, p), ripple(ripple1, p)),
                             max(ripple(ripple2, p), ripple(ripple3, p)));
                level = min(rampCount - 1.0, level + r.x);
                if (max(scramble, r.y) > 0.5)
                    level = floor(hash12(c * 1.37 + floor(time * 30.0)) * rampCount);
                col = ramp(shade(level, q - c));
            }
        }
    }
    fragColor = vec4(col, 1.0) * qt_Opacity;
}
