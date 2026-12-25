// mpv/libplacebo user shader: a video wallpaper in the theme's colours, at full resolution. The
// same recolouring as the stills (picture_wallpaper in apply-app-theme.py): brightness picks a
// colour on a ramp of nine even stops, computed there and sent as glsl-shader-opts.

//!PARAM s0_r
//!TYPE float
0.000
//!PARAM s0_g
//!TYPE float
0.000
//!PARAM s0_b
//!TYPE float
0.000
//!PARAM s1_r
//!TYPE float
0.125
//!PARAM s1_g
//!TYPE float
0.125
//!PARAM s1_b
//!TYPE float
0.125
//!PARAM s2_r
//!TYPE float
0.250
//!PARAM s2_g
//!TYPE float
0.250
//!PARAM s2_b
//!TYPE float
0.250
//!PARAM s3_r
//!TYPE float
0.375
//!PARAM s3_g
//!TYPE float
0.375
//!PARAM s3_b
//!TYPE float
0.375
//!PARAM s4_r
//!TYPE float
0.500
//!PARAM s4_g
//!TYPE float
0.500
//!PARAM s4_b
//!TYPE float
0.500
//!PARAM s5_r
//!TYPE float
0.625
//!PARAM s5_g
//!TYPE float
0.625
//!PARAM s5_b
//!TYPE float
0.625
//!PARAM s6_r
//!TYPE float
0.750
//!PARAM s6_g
//!TYPE float
0.750
//!PARAM s6_b
//!TYPE float
0.750
//!PARAM s7_r
//!TYPE float
0.875
//!PARAM s7_g
//!TYPE float
0.875
//!PARAM s7_b
//!TYPE float
0.875
//!PARAM s8_r
//!TYPE float
1.000
//!PARAM s8_g
//!TYPE float
1.000
//!PARAM s8_b
//!TYPE float
1.000

//!HOOK OUTPUT
//!BIND HOOKED
//!DESC birthday theme tint wallpaper

vec4 hook() {
    // The same range and curve as tint_level() there.
    float y = dot(HOOKED_tex(HOOKED_pos).rgb, vec3(0.2126, 0.7152, 0.0722));
    float x = smoothstep(0.03, 0.97, y) * 8.0;
    vec3 o = vec3(s0_r, s0_g, s0_b);
    o = mix(o, vec3(s1_r, s1_g, s1_b), clamp(x - 0.0, 0.0, 1.0));
    o = mix(o, vec3(s2_r, s2_g, s2_b), clamp(x - 1.0, 0.0, 1.0));
    o = mix(o, vec3(s3_r, s3_g, s3_b), clamp(x - 2.0, 0.0, 1.0));
    o = mix(o, vec3(s4_r, s4_g, s4_b), clamp(x - 3.0, 0.0, 1.0));
    o = mix(o, vec3(s5_r, s5_g, s5_b), clamp(x - 4.0, 0.0, 1.0));
    o = mix(o, vec3(s6_r, s6_g, s6_b), clamp(x - 5.0, 0.0, 1.0));
    o = mix(o, vec3(s7_r, s7_g, s7_b), clamp(x - 6.0, 0.0, 1.0));
    o = mix(o, vec3(s8_r, s8_g, s8_b), clamp(x - 7.0, 0.0, 1.0));
    return vec4(o, 1.0);
}
