// Where the flesh is. The first of two passes: flesh.glsl prints what this one finds.
//
// A cell of flesh is 6x9 pixels, and what is in it costs a lot to know. So it is worked out once a cell and not once
// a pixel: a small corner of the picture has a pixel for every cell, and carries the answer in its alpha, which the
// terminal does not use. Left block: what it is made of and how light. Right block: which character.
//
// This is the body of Birthday (native/birthday-shell/src/body.rs) laid around a window: guts that lie over each
// other, fold back on themselves, swell where something passes through, and throw shadows.

const vec2 CELL = vec2(6, 9);
const vec2 PAD = vec2(54, 54);   // window-padding of config.ghostty, in pixels
const float STEP = 0.033;        // seconds of its life in a frame
const float G = 17.0;            // girth, as in body.rs
const float INSET = 29.0;        // from the edge of the window to the middle of the guts
const float TURN = 44.0;         // how round its corners are
const float TAU = 6.2831853;

const int OPEN = 0, WALL = 1, DRIP = 1, FLESH = 8, BARE = 56;  // what a cell can be

struct Hit {
    float high;  // 0 where there is nothing
    vec2 face;   // which way it faces, in lengths of its radius: along the outline, and outwards
    vec2 way;    // which way it runs, the same way
    float along, r;
    int kind, id;
};

float bump(float x) { return exp(-x * x); }
uint hash(uint a, uint b) {
    uint h = a * 0x9E3779B1u ^ b * 0x85EBCA77u;
    h ^= h >> 15; h *= 0x2C1B3C6Du;
    return h ^ h >> 13;
}
float roll(int a, int b) { return float(hash(uint(a + 7), uint(b + 3)) >> 8) / 16777216.0; }
// A stretch of a tube from a to b: along, outwards, height, radius.
void piece(inout Hit h, vec2 p, vec4 a, vec4 b, float ta, float tb, int kind, int id) {
    vec2 d = b.xy - a.xy;
    float len = max(length(d), 0.01);
    vec2 way = d / len;
    float t = clamp(dot(p - a.xy, way), 0.0, len), k = t / len;
    float r = max(mix(a.w, b.w, k), 3.2);
    vec2 off = p - a.xy - way * t;
    float z = r * r - dot(off, off);
    if (z <= 0.0) return;
    float high = mix(a.z, b.z, k) + sqrt(z);
    if (high <= h.high) return;
    h = Hit(high, off / r, way, mix(ta, tb, k) * 1.3, r, kind, id);
}

// One layer of guts, end to end around the outline.
//   n: how many, fold: length of a fold, look: sway, radius, depth; cover: how much of its room each takes
void layer(inout Hit h, vec2 p, float round_, float T, int which, float room, float fold, vec3 look,
           float cover, float crawl, ivec4 kinds) {
    float n = max(3.0, floor(round_ / room + 0.5));
    room = round_ / n;
    float s = p.x - crawl * T;
    float i = floor(s / room);
    int own = int(mod(i, n));
    int id = which * 32 + own % 32;
    float a0 = roll(id, 1), a1 = roll(id, 2), a2 = roll(id, 3), a3 = roll(id, 4);
    int kind = kinds[(own + int(a3 * 1.99)) % 4];
    float H = room * cover * 0.5 * mix(0.9, 1.1, a1);
    float sway = look.x * mix(0.75, 1.25, a0), r = look.y * mix(0.85, 1.15, a2) * G;
    float dir = crawl > 0.0 ? 1.0 : -1.0;
    fold *= mix(0.82, 1.2, a1);
    float mid = (i + 0.5) * room;
    float at = s - mid;                       // where p is on it
    float back = min(fold * 0.16, G);
    float dt = 11.0;
    float first = floor((at - back - r) / dt);
    float bolus = (fract(T * 0.13 + a0) * 1.5 - 0.75) * 2.0 * H;
    vec4 last = vec4(0); float tl = 0.0; bool have = false;
    vec2 q = vec2(at, p.y);
    int steps = int(ceil(2.0 * (back + r) / dt)) + 1;
    for (int k = 0; k <= steps; k++) {
        float t = clamp((first + float(k)) * dt, -H, H);
        float a = t / fold * TAU + a2 * TAU + T * 1.5 * dir;
        float end = sqrt(clamp((H - abs(t)) / r, 0.0, 1.0));
        float full = 1.0 + 0.45 * bump((t - bolus) / (r * 1.7));
        vec4 now = vec4(t - sin(2.0 * a) * back,
                        G * (sway * sin(a) + 0.16 * sin(a * 0.37 - T * 0.9)),
                        G * (look.z + 0.55 * sin(a * 0.5 + a0 * 19.0)) + 1.0,
                        r * (0.25 + 0.75 * end) * full);
        if (have && t > tl) piece(h, q, last, now, tl, t, kind, id);
        last = now; tl = t; have = true;
    }
}

// Where p lies along the outline of the opening, and how far out; n: which way out is.
vec2 outline(vec2 at, vec2 size, out vec2 n, out float round_) {
    vec2 q = at - size * 0.5, b = size * 0.5 - INSET, f = max(b - TURN, 1.0), a = abs(q);
    vec2 sg = vec2(q.x < 0.0 ? -1.0 : 1.0, q.y < 0.0 ? -1.0 : 1.0);
    float turn = TURN * TAU / 4.0, quarter = f.x + turn + f.y, u, v;
    if (a.x > f.x && a.y > f.y) {
        vec2 d = a - f;
        v = length(d) - TURN;
        u = f.x + (TAU / 4.0 - atan(d.y, d.x)) * TURN;
        n = d / max(length(d), 0.01) * sg;
    } else if (a.y - b.y > a.x - b.x) {
        v = a.y - b.y; u = a.x; n = vec2(0, sg.y);
    } else {
        v = a.x - b.x; u = f.x + turn + f.y - a.y; n = vec2(sg.x, 0);
    }
    round_ = 4.0 * quarter;
    float s = sg.x > 0.0 ? (sg.y < 0.0 ? u : 2.0 * quarter - u) : (sg.y > 0.0 ? 2.0 * quarter + u : round_ - u);
    return vec2(s, v);
}

Hit heap(vec2 p, float round_, float T) {
    Hit h = Hit(0.0, vec2(0), vec2(1, 0), 0.0, 1.0, 0, 0);
    // It is lumpy: the outline itself wanders.
    float w = TAU / round_;
    p.y -= 4.0 * sin(p.x * w * 9.0 + T * 0.35) + 3.0 * sin(p.x * w * 17.0 - T * 0.5);
    if (abs(p.y) > 3.2 * G) return h;
    // What everything lies on.
    float bed = 0.16 * sin(p.x * w * 8.0 + T * 0.2) * G, z = G * G * 1.04 - (p.y - bed) * (p.y - bed);
    if (z > 0.0) {
        float room = round_ / max(3.0, floor(round_ / 420.0));
        int own = int(floor(mod(p.x - T * 7.0, round_) / room));
        h = Hit(1.0 + sqrt(z), vec2(0, (p.y - bed) / (G * 1.02)), vec2(1, 0), p.x - T * 7.0, G * 1.02,
                own % 2 == 0 ? 3 : 0, 1 + own);
    }
    layer(h, p, round_, T, 1, 330.0, 132.0, vec3(0.66, 0.88, 1.0), 1.04, 19.0, ivec4(0, 1, 0, 0));
    layer(h, p, round_, T, 2, 390.0, 146.0, vec3(0.76, 0.80, 1.6), 0.88, -23.0, ivec4(0, 1, 0, 2));
    layer(h, p, round_, T, 3, 280.0, 100.0, vec3(0.98, 0.36, 2.4), 0.62, 31.0, ivec4(1, 3, 1, 2));
    // Cysts grow until they burst, and come again somewhere else.
    float room = round_ / floor(round_ / 95.0), i = floor(p.x / room);
    for (int k = -1; k <= 1; k++) {
        float c = mod(i + float(k), floor(round_ / room + 0.5));
        float life = mix(4.0, 11.0, roll(int(c), 21)), age = T / life + roll(int(c), 22);
        int turn = int(floor(age)) % 512; age = fract(age) * life;
        float grown = smoothstep(0.0, 0.75 * life, age), pop = smoothstep(life - 0.12, life, age);
        float r = mix(0.35, 0.85, roll(int(c), turn + 40)) * G * grown * (1.0 + 0.5 * pop) * (1.0 - pop);
        if (r < 2.5) continue;
        vec4 at = vec4((i + float(k) + roll(int(c), turn + 90)) * room, mix(-0.9, 0.6, roll(int(c), turn + 140)) * G, G * 2.0, r);
        piece(h, p, at, at + vec4(0.01, 0, 0, 0), 0.0, 0.0, roll(int(c), turn) < 0.45 ? 2 : 1, 160 + int(c) % 64);
    }
    return h;
}

float shine(vec3 n, float coarse) {
    float lit = max(dot(n, vec3(-0.38, -0.70, 0.60)), 0.0), wet = max(dot(n, vec3(-0.22, -0.44, 0.87)), 0.0);
    return mix(0.13, 0.10, coarse) + 0.62 * lit + mix(0.26 * pow(wet, 8.0), 0.50 * pow(wet, 30.0), coarse);
}

// What hangs from the upper lip, until it is too heavy: ' | o. Returns the character, or 0.
int drip(vec2 id, vec2 at, vec2 size, float T) {
    float room = 23.0, i = floor(id.x / room);
    float life = mix(3.0, 8.0, roll(int(i), 301)), age = T / life + roll(int(i), 302);
    int turn = int(floor(age)) % 512;
    if (id.x != i * room + floor(roll(int(i), 310 + turn) * (room - 2.0)) + 1.0) return 0;
    age = fract(age);
    float lip = INSET + 1.2 * G, most = mix(20.0, 95.0, roll(int(i), 900 + turn));
    float hang = most * smoothstep(0.0, 0.62, age), fall = max(age - 0.62, 0.0) * life;
    float low = lip + hang + 260.0 * fall * fall, top = lip + (fall > 0.0 ? 330.0 * fall * fall : 0.0) - G;
    float row = floor((at.y - low) / CELL.y);
    if (at.y < top || row > 0.0 || low > lip + 190.0) return 0;
    return row == 0.0 ? 3 : at.y < top + CELL.y && fall > 0.0 ? 2 : 1;
}


// What it is made of, 0..3, and how light, 0..11; as one number. And from 48 on the same with nothing under it.
int lit(int kind, float light, uint place) {
    float grain = (float(place >> 16 & 255u) / 255.0 - 0.5) * 0.05;
    return kind * 12 + int(clamp((light + grain) * 12.0, 0.0, 11.0));
}

ivec2 cell(vec2 id, vec2 at, vec2 size) {
    vec2 edge = min(at, size - at), n, n2;
    float T = 40.0 + float(iFrame) * STEP, round_, r2, awake = iFocus == 0 ? 0.72 : 1.0;
    int wet = at.y < INSET + 1.2 * G + 190.0 && edge.x > INSET + 2.0 * G ? drip(id, at, size, T) : 0;
    ivec2 none = wet > 0 ? ivec2(DRIP + wet, 0) : ivec2(OPEN, 0);
    if (min(edge.x, edge.y) > INSET + 3.0 * G) return none;
    vec2 p = outline(at, size, n, round_);
    vec2 along = vec2(-n.y, n.x);
    Hit h = heap(p, round_, T);
    if (h.high <= 0.0) {
        if (p.y > 0.0) return ivec2(WALL, 0);
        // The skin they were torn out of: it still hangs in the opening, and thins out.
        float s = p.x / round_ * TAU;
        float torn = G * (1.75 + 0.35 * sin(s * 11.0 + T * 0.2) + 0.25 * sin(s * 29.0 - T * 0.3)
                          + 0.35 * roll(int(id.x) * 3, int(id.y)));
        float thin = 1.0 + p.y / torn;
        if (thin <= 0.0) return none;
        uint place = hash(uint(int(id.x) + 512), uint(int(id.y) + 512));
        return ivec2(FLESH + lit(0, 0.05 + 0.26 * thin * awake, place), place & 255u);
    }
    // What is nearer to the light throws a shadow on it.

    float up = heap(outline(at - CELL, size, n2, r2), round_, T).high;
    float dim = (0.50 + 0.50 * smoothstep(0.0, G * 3.0, h.high)) * (up > h.high + G * 0.7 ? 0.55 : 1.0) * awake;

    vec2 face = along * h.face.x + n * h.face.y, way = along * h.way.x + n * h.way.y;
    // Every bulge is round, and a crease parts it from the next.
    float flow = T * (9.0 + 3.0 * float(h.id % 4)) * (h.id % 2 == 0 ? 1.0 : -1.0), run = h.along - flow;
    float coarse = smoothstep(6.0, 26.0, h.r), bulge = fract(run / (h.r * 1.5 + 10.0)) * 2.0 - 1.0;
    float lean = bulge * bulge * bulge * mix(0.55, 0.95, coarse), flat_ = sqrt(max(1.0 - dot(face, face), 0.0));
    float light = shine(normalize(vec3(face + way * lean, flat_ + 0.001)), coarse) * dim;
    // Veins wind along it and fork, and here and there it is fat, or has gone off.
    float side = dot(face, vec2(-way.y, way.x)), own = float(h.id) * 1.7;
    float vein = 0.55 * sin(run * 0.043 + own), slow = sin(run * 0.019 + own * 2.3);
    float near = min(abs(side - vein), abs(side - vein - 0.8 * max(slow, 0.0)));
    int kind = h.kind;
    if (near < 0.16 * coarse) { kind = 3; light *= 0.92; }
    else if (slow + (vein + 0.4) * side > 1.02) { kind = ivec4(1, 0, 1, 2)[kind]; light *= 1.08; }
    uint place = hash(uint(h.id * 64 + (int(floor(run / 7.0)) & 63)), uint(max(side * 3.4 + 4.0, 0.0)));

    // Its edge is no wall: the last of it is letters with nothing under them.
    bool bare = dot(h.face, h.face) > 0.62 && heap(outline(at + n * CELL, size, n2, r2), round_, T).high <= 0.0;
    return ivec2((bare ? BARE : FLESH) + lit(kind, light, place), place & 255u);
}

void mainImage(out vec4 O, in vec2 F) {
    O = texelFetch(iChannel0, ivec2(F), 0);
    vec2 size = iResolution.xy, from = mod(PAD, CELL) - CELL;
    ivec2 all = ivec2((size - from) / CELL) + 1, id = ivec2(F);
    if (id.y >= all.y || id.x >= 2 * all.x) return;
    int block = id.x / all.x;
    id.x -= block * all.x;
    O.a = float(cell(vec2(id), from + (vec2(id) + 0.5) * CELL, size)[block]) / 255.0;
}
