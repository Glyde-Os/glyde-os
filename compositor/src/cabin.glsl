// The car around the driver: a dark dashboard with one wide glass display across it, all of it
// live. From the left: a clock with hands, the CPU's ring, the readings (CPU, memory, network,
// volume), the CPU's graph over the last half minute with what came in and the memory under it,
// the time with the music's bars, the battery's ring (or the network's), and an orb that breathes
// with the bass. Lines of light run along the dash under it, to the console in the middle.
// The numbers and words are drawn over it by cockpit.rs, at the places named here (keep in step).
precision highp float;

varying vec2 v_coords;
uniform vec2 size;
uniform float alpha;

uniform float u_h;      // the whole picture's height, the unit of length
uniform vec3 u_g;       // CPU, memory, battery or network: 0..1, as the needles stand
uniform float u_lit;    // the display's light 0..1
uniform float u_lights; // the car is awake 0..1
uniform float u_night;
uniform float u_pass;
uniform float u_time;
uniform float u_dist;
uniform float u_curve;
uniform vec3 u_low;
uniform vec3 u_accent;
uniform vec2 u_warn;    // CPU in the red above x; the right ring in the red below y
uniform float u_level;  // the music
uniform float u_bass;
uniform float u_flow;   // what comes in from the network, felt 0..1
uniform float u_vol;    // the volume, 0 muted
uniform float u_clock;  // the time of day, 0..24
uniform float u_shift;  // 0..1 on the way to the next reading
uniform vec4 u_cpu0; uniform vec4 u_cpu1; uniform vec4 u_cpu2; uniform vec4 u_cpu3;
uniform vec4 u_net0; uniform vec4 u_net1; uniform vec4 u_net2; uniform vec4 u_net3;
uniform vec4 u_mem0; uniform vec4 u_mem1; uniform vec4 u_mem2; uniform vec4 u_mem3;

const float TAU = 6.2831853;
const vec3 CYAN = vec3(0.20, 0.80, 1.0);
const vec3 RED = vec3(1.0, 0.16, 0.10);
// the display: middle and half size
const vec2 SC = vec2(0.0, 0.140);
const vec2 SH = vec2(0.80, 0.070);
// what's on it: middles (and radii); cockpit.rs puts the numbers by these
const vec3 CLOCK = vec3(-0.715, 0.140, 0.050);
const vec3 LEFT = vec3(-0.555, 0.140, 0.062);
const vec3 RIGHT = vec3(0.555, 0.140, 0.062);
const vec3 ORB = vec3(0.715, 0.140, 0.046);
const vec4 PANEL_A = vec4(-0.355, 0.140, 0.112, 0.060);
const vec4 PANEL_M = vec4(0.0, 0.140, 0.222, 0.060);
const vec4 PANEL_B = vec4(0.355, 0.140, 0.112, 0.060);

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 345.45));
    p += dot(p, p + 34.345);
    return fract(p.x * p.y);
}
float box(vec2 q, vec2 hs, float r) {
    vec2 e = abs(q) - hs + r;
    return length(max(e, 0.0)) + min(max(e.x, e.y), 0.0) - r;
}
float seg(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a, ba = b - a;
    return length(pa - ba * clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0));
}
float pick4(vec4 v, int k) {
    return k == 0 ? v.x : (k == 1 ? v.y : (k == 2 ? v.z : v.w));
}
// reading i (0 oldest .. 15 now) of a series: 0 CPU, 1 network, 2 memory
float reading(int s, int i) {
    int q = i / 4;
    int k = i - q * 4;
    vec4 v;
    if (s == 0) v = q == 0 ? u_cpu0 : (q == 1 ? u_cpu1 : (q == 2 ? u_cpu2 : u_cpu3));
    else if (s == 1) v = q == 0 ? u_net0 : (q == 1 ? u_net1 : (q == 2 ? u_net2 : u_net3));
    else v = q == 0 ? u_mem0 : (q == 1 ? u_mem1 : (q == 2 ? u_mem2 : u_mem3));
    return pick4(v, k);
}
// a series at x 0..1 of its graph, gliding as readings come
float series(int s, float x) {
    float f = clamp(u_shift + clamp(x, 0.0, 1.0) * 14.0, 0.0, 15.0);
    int i = int(min(floor(f), 14.0));
    float t = f - float(i);
    t = t * t * (3.0 - 2.0 * t);
    return mix(reading(s, i), reading(s, i + 1), t);
}
// where t (0..1) of a gauge's sweep stands, from the bottom left round over the top
float sweep(vec2 q) {
    float k = fract(-atan(q.x, -q.y) / TAU);
    return (k - 0.125) / 0.75;
}

// a panel: a thin frame, a short bright line at its top left
vec3 panel(vec2 p, vec4 pn, float px) {
    vec2 q = p - pn.xy;
    float d = box(q, pn.zw, 0.008);
    vec3 c = vec3(0.09, 0.10, 0.13) * smoothstep(1.2 * px, 0.0, abs(d));
    float head = smoothstep(1.6 * px, 0.0, abs(q.y - pn.w)) * step(-pn.z + 0.01, q.x) * step(q.x, -pn.z + 0.05);
    c += u_accent * head * 0.9;
    c += vec3(0.012, 0.014, 0.022) * step(d, 0.0);
    return c;
}

// a line graph in a box (x0, y0, x1, y1): its line, a soft fill, a grid
vec3 linegraph(vec2 p, vec4 b, int s, vec3 tone, float px, float grid) {
    vec2 g = (p - b.xy) / (b.zw - b.xy);
    vec3 c = vec3(0.0);
    float hgt = b.w - b.y;
    float wid = b.z - b.x;
    float gl = max(smoothstep(px, 0.0, abs(fract(g.x * 8.0 + 0.5) - 0.5) * wid / 8.0),
                   smoothstep(px, 0.0, abs(fract(g.y * 4.0 + 0.5) - 0.5) * hgt / 4.0));
    c += vec3(0.05, 0.06, 0.08) * gl * grid * step(0.0, g.y) * step(g.y, 1.0);
    float v = series(s, g.x) * 0.92;
    float e = 0.01;
    float slope = (series(s, g.x + e) - series(s, g.x - e)) / (2.0 * e) * 0.92 * hgt / wid;
    float dl = abs(p.y - (b.y + v * hgt)) / sqrt(1.0 + slope * slope);
    c += tone * (smoothstep(1.6 * px, 0.3 * px, dl) * 1.3 + exp(-dl / (3.5 * px)) * 0.30);
    c += tone * 0.22 * step(0.0, g.y) * step(g.y, v) * (0.25 + 0.75 * g.y / max(v, 0.01));
    return c;
}

// the CPU's ring: a thick lit arc over a fine inner circle and marks, a dashed arc around
vec3 ring_left(vec2 q, float v, float soft) {
    float r = length(q);
    if (r > 1.12) return vec3(0.0);
    float t = sweep(q);
    float inside = step(0.0, t) * step(t, 1.0);
    v = clamp(v, 0.0, 1.0);
    vec3 tone = mix(u_accent, RED, step(u_warn.x, v));
    vec3 c = vec3(0.0);
    // the dashed arc outside
    float dash = step(0.5, fract(t * 36.0));
    c += tone * 0.45 * smoothstep(0.018 + soft, 0.018 - soft, abs(r - 1.03)) * inside * dash;
    // the track and the lit arc
    float band = abs(r - 0.83);
    float track = smoothstep(0.085 + soft, 0.085 - soft, band) * inside;
    float on = step(t, v);
    float grad = 0.30 + 0.70 * smoothstep(v - 0.6, v, t);
    c += vec3(0.05, 0.055, 0.07) * track * (1.0 - on);
    c += tone * (0.45 + 1.0 * grad) * track * on;
    c += tone * exp(-band * 12.0) * on * inside * grad * 0.30;
    // the fine circle and the marks
    c += vec3(0.14, 0.15, 0.18) * smoothstep(0.012 + soft, 0.012 - soft, abs(r - 0.62)) * 0.8;
    float n = t * 20.0;
    float dm = abs(fract(n + 0.5) - 0.5) / 20.0 * 0.75 * TAU * r;
    float mark = smoothstep(0.012 + soft, 0.012 - soft, dm) * step(0.64, r) * step(r, 0.70) * step(-0.01, t) * step(t, 1.01);
    c += mix(vec3(0.28, 0.29, 0.33), tone, step(t, v)) * mark;
    c += tone * 0.07 * smoothstep(0.62, 0.0, r);
    return c;
}

// the battery's ring: an arc over the top shading from cyan to the accent, a field of dots lit
// as far as the value, a fine circle inside
vec3 ring_right(vec2 q, float v, float soft) {
    float r = length(q);
    if (r > 1.12) return vec3(0.0);
    float t = sweep(q);
    float inside = step(0.0, t) * step(t, 1.0);
    v = clamp(v, 0.0, 1.0);
    float low = step(v, u_warn.y);
    vec3 c = vec3(0.0);
    vec3 tone = mix(mix(CYAN, u_accent, smoothstep(0.35, 0.9, t)), RED, low);
    float band = abs(r - 0.96);
    float arc = smoothstep(0.045 + soft, 0.045 - soft, band) * inside;
    float on = step(t, v);
    c += mix(vec3(0.05, 0.055, 0.07), tone * 1.3, on) * arc;
    c += tone * exp(-band * 16.0) * on * inside * 0.25;
    // the dots: two rows, every 1/48 of the way round
    float cell = floor(t * 48.0 + 0.5) / 48.0;
    float ka = (cell * 0.75 + 0.125) * TAU;
    vec2 dir = vec2(-sin(ka), -cos(ka));
    float dd = min(length(q - dir * 0.72), length(q - dir * 0.82));
    float dt = smoothstep(0.030 + soft, 0.030 - soft, dd) * step(-0.01, cell) * step(cell, 1.01);
    vec3 dc = mix(u_accent, RED, low);
    c += mix(vec3(0.10, 0.10, 0.12), dc * 1.1, step(cell, v)) * dt;
    // the fine circle and the light inside it
    c += CYAN * 0.8 * smoothstep(0.014 + soft, 0.014 - soft, abs(r - 0.56));
    c += CYAN * 0.06 * smoothstep(0.56, 0.0, r);
    return c;
}

// the clock: the hours and minutes marked round, three hands
vec3 clockface(vec2 q, float soft) {
    float r = length(q);
    if (r > 1.08) return vec3(0.0);
    vec3 c = CYAN * 0.35 * smoothstep(0.014 + soft, 0.014 - soft, abs(r - 1.0));
    float a = atan(q.x, q.y);                 // from twelve, clockwise
    float m = abs(fract(a / TAU * 60.0 + 0.5) - 0.5) / 60.0 * TAU * r;
    float h = abs(fract(a / TAU * 12.0 + 0.5) - 0.5) / 12.0 * TAU * r;
    c += vec3(0.25, 0.26, 0.30) * smoothstep(0.012 + soft, 0.012 - soft, m) * step(0.86, r) * step(r, 0.94);
    c += u_accent * smoothstep(0.022 + soft, 0.022 - soft, h) * step(0.76, r) * step(r, 0.94);
    float ah = u_clock / 12.0 * TAU;
    float am = fract(u_clock) * TAU;
    float as_ = fract(u_clock * 60.0) * TAU;
    c = mix(c, CYAN, smoothstep(0.045 + soft, 0.045 - soft, seg(q, vec2(0.0), 0.50 * vec2(sin(ah), cos(ah)))));
    c = mix(c, CYAN * 1.1, smoothstep(0.030 + soft, 0.030 - soft, seg(q, vec2(0.0), 0.78 * vec2(sin(am), cos(am)))));
    c = mix(c, u_accent * 1.2, smoothstep(0.014 + soft, 0.014 - soft, seg(q, -0.15 * vec2(sin(as_), cos(as_)), 0.86 * vec2(sin(as_), cos(as_)))));
    c = mix(c, vec3(1.0, 0.95, 0.9), smoothstep(0.07 + soft, 0.07 - soft, r));
    c += CYAN * 0.05 * smoothstep(1.0, 0.0, r);
    return c;
}

// the orb: rings of dots round a bright core, a wave running out with the bass
vec3 orb(vec2 q, float soft) {
    float r = length(q);
    if (r > 1.25) return vec3(0.0);
    float pulse = 0.55 + 0.45 * u_bass + 0.08 * sin(u_time * 2.0);
    float n = floor(r * 8.0 + 0.5);
    vec3 c = vec3(0.0);
    if (n >= 2.0 && n <= 8.0) {
        float rr = n / 8.0;
        float count = n * 6.0;
        float a = atan(q.y, q.x) + n * 0.37 + u_time * 0.12 * (mod(n, 2.0) * 2.0 - 1.0);
        float f = a / TAU * count;
        float d = length(vec2(r - rr, (f - floor(f + 0.5)) / count * TAU * r));
        float wave = 0.5 + 0.5 * sin(r * 14.0 - u_time * 4.0);
        float b = (0.25 + 0.75 * wave * pulse) * (1.2 - r);
        c += u_accent * smoothstep(0.040 + soft, 0.040 - soft, d) * b * 2.4;
    }
    c += u_accent * exp(-r * 2.8) * 0.75 * pulse;
    c += mix(u_accent, vec3(1.0, 0.9, 0.75), 0.5) * smoothstep(0.035 + soft, 0.0, abs(r - 0.18)) * 1.2 * pulse;
    c += vec3(1.0, 0.9, 0.8) * smoothstep(0.07, 0.0, r) * pulse;
    return c;
}

void main() {
    // x from the middle, y up from the bottom, in picture heights
    vec2 p = vec2((v_coords.x - 0.5) * size.x, (1.0 - v_coords.y) * size.y) / u_h;
    float px = 1.0 / u_h;
    float ax = abs(p.x);
    float g = 0.240 - 0.030 * p.x * p.x;              // where the dash meets the windshield
    float dashed = smoothstep(g + px, g - px, p.y);
    float above = p.y - g;
    float mirror = (1.0 - dashed) * exp(-max(above, 0.0) * 22.0);
    if (dashed < 0.004 && mirror < 0.01) {
        gl_FragColor = vec4(0.0);
        return;
    }
    float day = 1.0 - u_night;
    vec3 sky = u_low * 0.9 + vec3(0.030, 0.033, 0.046) + day * vec3(0.16, 0.17, 0.18);
    vec3 col = vec3(0.0);
    float lit = u_lit;

    if (dashed > 0.0) {
        float below = g - p.y;
        // the dash: a dark brow over the display lit along its top by the sky, darker lower down
        vec3 board = vec3(0.013, 0.014, 0.018) * (1.0 - 0.45 * smoothstep(0.0, 0.22, below));
        board += sky * (0.32 * exp(-below * 120.0) + 0.05 * exp(-below * 16.0));
        board += sky * 0.16 * exp(-abs(below - 0.016) * 500.0);
        board += vec3(0.002) * (hash(floor(p * 1100.0)) - 0.5);

        // lines of light: from the console out along the dash, bending down at the far ends
        float yl = 0.050 - 0.048 * pow(smoothstep(0.55, 0.88, ax), 1.6) - 0.02 * smoothstep(0.24, 0.17, ax);
        float strip = smoothstep(0.155, 0.19, ax);
        float dl = abs(p.y - yl);
        board += u_accent * strip * (exp(-dl * 1400.0) * (0.25 + 1.2 * lit) + exp(-dl * 120.0) * 0.07 * lit);
        // the vents under them: dark slats
        float vent = step(0.22, ax) * step(ax, 0.62) * step(0.010, p.y) * step(p.y, yl - 0.010);
        board *= 1.0 - 0.6 * vent * step(0.5, fract(p.y * 160.0));
        board += sky * 0.04 * vent * smoothstep(0.3, 0.0, abs(fract(p.y * 160.0) - 0.25));

        // the console in the middle: dark, its keys lit
        float cd = box(p - vec2(0.0, 0.022), vec2(0.14, 0.050), 0.014);
        float cons = smoothstep(px, -px, cd);
        if (cons > 0.0) {
            vec2 kq = (p - vec2(0.0, 0.034)) / vec2(0.036, 0.022);
            vec2 kc = floor(kq);
            vec2 kf = kq - kc - 0.5;
            float inrow = step(-3.0, kc.x) * step(kc.x, 2.0) * step(-1.0, kc.y) * step(kc.y, 0.0);
            float key = smoothstep(0.03, -0.03, box(kf, vec2(0.38, 0.28), 0.14)) * inrow;
            vec3 consc = vec3(0.008, 0.008, 0.010) + sky * 0.05;
            float on = step(0.45, hash(kc + 7.0));
            consc += mix(vec3(0.05, 0.05, 0.06), u_accent * 0.9, on) * key * (0.25 + 0.75 * lit);
            consc += u_accent * on * 0.25 * exp(-length(kf) * 5.0) * inrow * lit;
            board = mix(board, consc, cons);
        }
        board += sky * 0.12 * smoothstep(1.5 * px, 0.0, abs(cd));

        // ---- the display
        vec2 sq = p - SC;
        float sd = box(sq, SH, 0.020);
        float scr = smoothstep(px, -px, sd);
        board *= 1.0 - 0.5 * smoothstep(0.03, -0.01, box(sq + vec2(0.0, 0.012), SH, 0.03)) * (1.0 - scr);
        if (scr > 0.0) {
            vec3 glass = vec3(0.004, 0.005, 0.009) + vec3(0.008, 0.010, 0.018) * smoothstep(-SH.y, SH.y, sq.y);
            glass += (vec3(0.08) + u_low * 0.35) * smoothstep(1.5 * px, 0.0, abs(sd + 0.8 * px));
            glass += (u_low * 0.25 + vec3(0.010)) * smoothstep(0.03, 0.0, abs(sq.x * 0.12 + sq.y - 0.03)) * 0.35;
            vec3 light = vec3(0.0);
            if (p.x < -0.640) {
                light += clockface((p - CLOCK.xy) / CLOCK.z, px / CLOCK.z);
            } else if (p.x < -0.470) {
                light += ring_left((p - LEFT.xy) / LEFT.z, u_g.x, px / LEFT.z);
            } else if (p.x < -0.240) {
                light += panel(p, PANEL_A, px);
                // the readings: a small mark, a bar under each row
                for (int k = 0; k < 4; k++) {
                    float y = 0.183 - 0.028 * float(k);
                    float v = k == 0 ? u_g.x : (k == 1 ? u_g.y : (k == 2 ? u_flow : u_vol));
                    vec3 tone = k == 2 ? CYAN : u_accent;
                    float mk = smoothstep(px, -px, box(p - vec2(-0.452, y), vec2(0.0045), 0.001));
                    light += tone * mk * 0.9;
                    vec2 bq = p - vec2(-0.440, y - 0.013);
                    float on = step(0.0, bq.x) * step(bq.x, 0.170) * step(abs(bq.y), 0.0018);
                    float fill = step(bq.x, 0.170 * clamp(v, 0.0, 1.0));
                    light += mix(vec3(0.07, 0.075, 0.09), tone * 1.1, fill) * on * (1.0 - 0.7 * step(0.8, fract(bq.x * 180.0)));
                }
            } else if (ax < 0.232) {
                light += panel(p, PANEL_M, px);
                // the CPU over the last half minute, a scan running over it
                vec4 mb = vec4(-0.205, 0.128, 0.205, 0.180);
                if (p.y > mb.y - 0.004 && p.y < mb.w + 0.004 && ax < 0.207) {
                    light += linegraph(p, mb, 0, u_accent, px, 1.0);
                    float sx = mix(mb.x, mb.z, fract(u_time * 0.12));
                    light += u_accent * 0.20 * exp(-max(sx - p.x, 0.0) * 60.0) * step(p.x, sx) * step(mb.y, p.y) * step(p.y, mb.w);
                    // now: a bright point at the end of the line
                    vec2 now = vec2(mb.z, mb.y + series(0, 1.0) * 0.92 * (mb.w - mb.y));
                    light += vec3(1.0, 0.95, 0.9) * exp(-length(p - now) / (2.5 * px));
                }
                // what comes in from the network
                vec4 nb = vec4(-0.205, 0.080, -0.010, 0.112);
                if (p.x > nb.x - 0.003 && p.x < nb.z && p.y < nb.w + 0.003 && p.y > nb.y - 0.003) {
                    light += linegraph(p, nb, 1, CYAN, px, 0.6);
                }
                // the memory, one bar a reading
                vec4 rb = vec4(0.010, 0.080, 0.205, 0.112);
                if (p.x > rb.x && p.x < rb.z && p.y > rb.y && p.y < rb.w) {
                    vec2 g2 = (p - rb.xy) / (rb.zw - rb.xy);
                    float i = floor(g2.x * 16.0);
                    float v = reading(2, int(i));
                    float bx = fract(g2.x * 16.0);
                    float col_ = step(0.18, bx) * step(bx, 0.82);
                    light += mix(u_accent * 0.55, RED, step(0.85, v)) * col_ * step(g2.y, v) * (0.55 + 0.45 * g2.y / max(v, 0.01));
                    light += vec3(0.06, 0.065, 0.08) * col_ * step(v, g2.y) * 0.4;
                }
            } else if (p.x < 0.470) {
                light += panel(p, PANEL_B, px);
                // the music: bars that move with what plays
                vec2 mq = p - vec2(0.355, 0.080);
                if (abs(mq.x) < 0.093 && mq.y > 0.0 && mq.y < 0.044) {
                    float bi = floor((mq.x + 0.093) / 0.0093);
                    float bx = fract((mq.x + 0.093) / 0.0093);
                    float roll = hash(vec2(bi, floor(u_time * 10.0)));
                    float hgt = (0.06 + 0.94 * u_level) * (0.35 + 0.65 * roll) * (0.65 + 0.35 * u_bass * step(bi, 6.0));
                    float lvl = mq.y / 0.044;
                    float bar = step(0.2, bx) * step(bx, 0.8) * step(lvl, max(hgt, 0.05));
                    float cellv = step(0.3, fract(lvl * 14.0));
                    light += mix(CYAN, u_accent, lvl) * bar * cellv * (0.3 + 0.7 * smoothstep(0.0, 0.05, u_level));
                }
            } else if (p.x < 0.640) {
                light += ring_right((p - RIGHT.xy) / RIGHT.z, u_g.z, px / RIGHT.z);
            } else {
                light += orb((p - ORB.xy) / ORB.z, px / ORB.z);
            }
            board = mix(board, glass + light * lit, scr);
        }
        col = board;
    }
    col += (hash(gl_FragCoord.xy * 0.37 + fract(u_time)) - 0.5) / 220.0 * dashed;
    vec4 o = vec4(clamp(col, 0.0, 1.0) * dashed, dashed);
    if (mirror > 0.01) {
        o.rgb += (sky * 0.05 + u_accent * 0.02 * lit * smoothstep(0.8, 0.5, ax)) * mirror;
    }
    gl_FragColor = o * alpha;
}
