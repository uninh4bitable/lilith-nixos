#version 440

// Lilith's Cyberpsychosis window glitch (compositor patches 0038-0041) over one item. 21
// irregular bands shift sideways: for an error, a tear and two corrections (the phase steps at
// t = 0, 0.38 and 0.7; amplitude (1 - t)^1.5); for a close, the bands lean apart (counter-shear)
// and are cut away from alternating edges. Hashed cell rows slip by 1-3 cells and 1 px accent
// echoes mark the shifted edges. The overlay is wider than its target by pad on each side, so a
// shifted band is not clipped. Output is premultiplied.

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 size;          // target size, px
    vec2 pad;           // overlay margin on each side, in target sizes
    float cell;         // slip unit, px
    vec4 accent;
    float t;            // 0 -> 1
    float kind;         // 0 error, 1 close
    float seed;
    float intensity;
};

layout(binding = 1) uniform sampler2D source;

const float BANDS = 21.0;

float hash11(float p) {
    p = fract(p * 0.1031);
    p *= p + 33.33;
    p *= p + p;
    return fract(p);
}

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// Edge k sits at (k + 0.4 * (hash(k) - 0.5)) / 21.
float edge(float k) {
    return (k + 0.4 * (hash11(k + seed * 13.0) - 0.5)) / BANDS;
}

float bandOf(float y) {
    float k = floor(y * BANDS);
    if (y < edge(k))
        k -= 1.0;
    else if (y >= edge(k + 1.0))
        k += 1.0;
    return k;
}

void main() {
    vec2 p = qt_TexCoord0 * (1.0 + 2.0 * pad) - pad;
    bool closing = kind > 0.5;
    float k = bandOf(p.y);
    float phase = closing ? floor(t * 4.0) : (t < 0.38 ? 0.0 : (t < 0.7 ? 1.0 : 2.0));
    float amp = (closing ? 1.0 - t : pow(max(0.0, 1.0 - t), 1.5)) * intensity;

    float dx = amp * (hash12(vec2(k, phase + seed)) - 0.5) * 0.16;
    float cut = 0.0;
    bool fromLeft = mod(k, 2.0) < 1.0;
    if (closing) {
        dx += (fromLeft ? -1.0 : 1.0) * smoothstep(0.0, 1.0, t)
            * (0.03 + 0.06 * hash11(k * 3.1 + seed)) * intensity;
        cut = smoothstep(0.2, 1.0, t + 0.2 * hash11(k * 1.7 + seed));
    }

    // A few cell rows sample 1-3 cells off.
    float row = floor(p.y * size.y / max(cell, 1.0));
    float h = hash12(vec2(row, phase * 7.0 + seed));
    float slip = 0.0;
    if (h > 0.84 && amp > 0.15)
        slip = (h > 0.92 ? 1.0 : -1.0) * (1.0 + floor(hash11(row + phase + seed) * 3.0)) * cell / size.x;

    vec2 s = vec2(p.x - dx - slip, p.y);
    vec4 c = vec4(0.0);
    if (s.x >= 0.0 && s.x <= 1.0 && s.y >= 0.0 && s.y <= 1.0)
        c = texture(source, s);
    if (closing && (fromLeft ? s.x : 1.0 - s.x) < cut)
        c = vec4(0.0);

    float px = 1.0 / size.x;
    if (abs(dx) > 2.0 * px && p.y >= 0.0 && p.y <= 1.0
            && (abs(p.x - dx) < 0.5 * px || abs(p.x - 1.0 - dx) < 0.5 * px))
        c = mix(c, vec4(accent.rgb, 1.0), 0.85 * amp);
    fragColor = c * qt_Opacity;
}
