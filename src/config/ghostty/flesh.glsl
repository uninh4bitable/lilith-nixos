// The flesh around the text, printed: the second of two passes, after guts.glsl.
//
// Characters and nothing else: the 6x9 letters of Birthday's own font, picked by how many dots they have, in its
// inks, each on the dark of the same tissue. The text lies in the opening, and is never covered.

const vec2 CELL = vec2(6, 9);
const vec2 PAD = vec2(54, 54);   // window-padding of config.ghostty, in pixels
const int OPEN = 0, WALL = 1, DRIP = 1, FLESH = 8, BARE = 56;  // what a cell can be
// The inks of the theme, as grid.rs numbers them. This is rofacale: the theme export writes the next line anew into
// worn.glsl, a copy of this file, and Ghostty then wears that one.
const uint INK[112] = uint[112](0x0u, 0x0u, 0xefd6dau, 0xed93a0u, 0xea4f66u, 0xe80c2cu, 0x610512u, 0xff1a38u, 0x91313fu, 0x0u, 0x0u, 0x0u, 0x0u, 0x0u, 0x0u, 0x0u, 0x1f0504u, 0x340907u, 0x490b0au, 0x5f0c0fu, 0x750c13u, 0x8b0c19u, 0xa00d1du, 0xb60f21u, 0xca1528u, 0xd74654u, 0xe47880u, 0xf0a9acu, 0x1f0504u, 0x340907u, 0x4b0f0du, 0x651716u, 0x802222u, 0x9d2e30u, 0xb53638u, 0xce3d40u, 0xe4464au, 0xe96b6du, 0xef8f91u, 0xf4b4b4u, 0x1f0504u, 0x340907u, 0x470f0bu, 0x591910u, 0x692416u, 0x78331du, 0x8a3b22u, 0x9c4326u, 0xae4d2du, 0xc16f52u, 0xd49177u, 0xe7b39bu, 0x1f0504u, 0x340907u, 0x440d0du, 0x4f1218u, 0x561827u, 0x591e38u, 0x662241u, 0x74274au, 0x832e54u, 0xa55472u, 0xc87a90u, 0xeaa0aeu, 0x120302u, 0x170403u, 0x1f0504u, 0x290506u, 0x330509u, 0x3f050bu, 0x4b060du, 0x570710u, 0x650812u, 0x720a15u, 0x800b17u, 0x8f0c1au, 0x120302u, 0x170403u, 0x200605u, 0x2b0a09u, 0x380f0fu, 0x471516u, 0x55191au, 0x631d1fu, 0x722223u, 0x812628u, 0x912b2du, 0xa23032u, 0x120302u, 0x170403u, 0x1e0605u, 0x260a07u, 0x2e100au, 0x36170du, 0x401b10u, 0x4b2012u, 0x562515u, 0x622a18u, 0x6e2f1bu, 0x7b341eu, 0x120302u, 0x170403u, 0x1d0506u, 0x22080au, 0x260a11u, 0x280d19u, 0x30101eu, 0x381324u, 0x401629u, 0x49192eu, 0x521c34u, 0x5b1f3au);
const bool PAPER = (INK[1] >> 8 & 255u) > 127u;
// letters.rs: nine rows of six dots, in two halves. Then the characters by shade, darkest first, and what drips.
const uvec2 DOTS[72] = uvec2[72](uvec2(0u, 0u), uvec2(17043521u, 32768u), uvec2(42608640u, 0u), uvec2(42630311u, 105988096u), uvec2(102303810u, 9986048u), uvec2(25563264u, 0u), uvec2(8659074u, 2113536u), uvec2(33818656u, 69271552u), uvec2(266737u, 2097152u), uvec2(1u, 70288384u), uvec2(496u, 0u), uvec2(0u, 3194880u), uvec2(59854166u, 42582016u), uvec2(17567809u, 2211840u), uvec2(59835620u, 8642560u), uvec2(130091104u, 42582016u), uvec2(131102736u, 42582016u), uvec2(29901284u, 42582016u), uvec2(59852004u, 42582016u), uvec2(59852016u, 34832384u), uvec2(4097u, 0u), uvec2(4329601u, 1056768u), uvec2(31751u, 100663296u), uvec2(33818640u, 69271552u), uvec2(59835489u, 32768u), uvec2(59856245u, 75620352u), uvec2(17450263u, 109715456u), uvec2(126961124u, 42713088u), uvec2(59851012u, 9027584u), uvec2(126960916u, 42713088u), uvec2(64045316u, 109699072u), uvec2(72435188u, 42606592u), uvec2(29493280u, 76644352u), uvec2(68174084u, 8642560u), uvec2(73094485u, 42606592u), uvec2(72443220u, 109715456u), uvec2(126961124u, 8519680u), uvec2(59852053u, 43098112u), uvec2(126961125u, 9576448u), uvec2(59850976u, 42582016u), uvec2(131403841u, 2129920u), uvec2(72434964u, 42582016u), uvec2(72434964u, 38830080u), uvec2(72435029u, 44646400u), uvec2(72427586u, 76161024u), uvec2(72427585u, 2129920u), uvec2(130091234u, 8642560u), uvec2(17449984u, 0u), uvec2(12323u, 76668928u), uvec2(68180372u, 46841856u), uvec2(14612u, 9027584u), uvec2(8720609u, 2129920u), uvec2(68180372u, 42606592u), uvec2(16789569u, 2211840u), uvec2(68176198u, 10633216u), uvec2(22932u, 42606592u), uvec2(14612u, 42582016u), uvec2(22934u, 45221888u), uvec2(13620u, 107487360u), uvec2(22932u, 8519680u), uvec2(15619u, 67878912u), uvec2(17071169u, 2637824u), uvec2(17684u, 43622400u), uvec2(17684u, 38830080u), uvec2(17685u, 44646400u), uvec2(17569u, 5382144u), uvec2(17683u, 101328640u), uvec2(31777u, 4448256u), uvec2(8654977u, 2113536u), uvec2(17043457u, 2129920u), uvec2(33820705u, 2162688u), uvec2(34932736u, 0u));
const int SIGNS[74] = int[74](0, 11, 20, 10, 71, 47, 1, 2, 5, 9, 6, 7, 21, 23, 68, 70, 8, 53, 59, 63, 65, 22, 24, 45, 51, 32, 33, 50, 13, 48, 54, 55, 56, 61, 62, 64, 60, 67, 28, 40, 42, 4, 44, 52, 57, 58, 66, 15, 36, 39, 41, 14, 17, 19, 26, 49, 16, 18, 30, 31, 35, 37, 43, 46, 3, 25, 27, 12, 34, 29, 38, 69, 5, 56);
const int WET = 71;
const ivec2 SETS[12] = ivec2[12](ivec2(0, 1), ivec2(1, 2), ivec2(3, 3), ivec2(6, 4), ivec2(10, 6), ivec2(16, 5), ivec2(21, 8), ivec2(29, 9), ivec2(38, 9), ivec2(47, 9), ivec2(56, 8), ivec2(64, 7));
vec3 lin(uint c) {
    vec3 s = vec3(c >> 16 & 255u, c >> 8 & 255u, c & 255u) / 255.0;
    return mix(s / 12.92, pow((s + 0.055) / 1.055, vec3(2.4)), step(0.04045, s));
}

// The dots of a character, one bit a pixel: nine rows of six.
bool dot_(int glyph, ivec2 q) {
    int at = q.y * 6 + q.x;
    return (DOTS[glyph][at / 27] >> (26 - at % 27) & 1u) == 1u;
}

// Whether the terminal says nothing in the character around here.
bool empty(vec2 at, vec2 size) {
    vec3 ground = lin(INK[1]);
    for (int i = 0; i < 9; i++) {
        vec2 p = at + vec2(i % 3 - 1, i / 3 - 1) * vec2(3, 4);
        vec3 d = abs(texture(iChannel0, vec2(p.x, size.y - p.y) / size).rgb - ground);
        if (d.r + d.g + d.b > 0.02) return false;
    }
    return true;
}

void mainImage(out vec4 O, in vec2 F) {
    O = vec4(texelFetch(iChannel0, ivec2(F), 0).rgb, 1);
    vec2 size = iResolution.xy, from = mod(PAD, CELL) - CELL;
    int cols = int((size.x - from.x) / CELL.x) + 1;
    F.y = size.y - F.y;  // down, as one reads
    vec2 id = floor((F - from) / CELL), at = from + (id + 0.5) * CELL;
    ivec2 q = ivec2(F - from - id * CELL), here = ivec2(id);
    int is = int(texelFetch(iChannel0, here, 0).a * 255.0 + 0.5);
    if (is == OPEN) return;
    if (is == WALL) { if (empty(at, size)) O = vec4(0); return; }
    vec2 edge = min(at, size - at);
    bool said = !empty(at, size);  // also in the margin: a window from before a change of it has words there
    if (is < FLESH) {
        // Never beside a word: there it would be read as a part of it.
        vec2 by = vec2(9, 0), over = vec2(0, 9);
        bool alone = empty(at, size) && empty(at + by, size) && empty(at - by, size) && empty(at + over, size)
                     && empty(at - over, size);
        if (alone && dot_(SIGNS[WET + is - DRIP - 1], q)) O = vec4(lin(INK[PAPER ? (is == DRIP + 3 ? 20 : 18) : is == DRIP + 3 ? 37 : 33]), 1);  // by day the darker muscle
        return;
    }
    bool bare = is >= BARE;
    int ink = is - (bare ? BARE : FLESH), shade = ink % 12;
    if (said) {
        // By day the words are dark, and are read on the paper alone.
        if (PAPER) return;
        vec3 d = abs(O.rgb - lin(INK[1]));
        O.rgb = mix(lin(INK[64 + ink - shade + 2]), O.rgb, smoothstep(0.0, 0.05, d.r + d.g + d.b));
        return;
    }
    int place = int(texelFetch(iChannel0, here + ivec2(cols, 0), 0).a * 255.0 + 0.5);
    if (dot_(SIGNS[SETS[shade].x + place % SETS[shade].y], q)) O.rgb = lin(INK[16 + ink]);
    else if (!bare) O.rgb = lin(INK[64 + ink]);
    // By day a rim of letters alone is a dotted line: there it is its own dark.
    else if (PAPER) O.rgb = lin(INK[64 + ink - shade + min(shade, 3)]);
    else if (at.x < PAD.x - 30.0 || at.y < PAD.y - 30.0 || edge.x < PAD.x - 30.0 || edge.y < PAD.y - 30.0) O = vec4(0);
}
