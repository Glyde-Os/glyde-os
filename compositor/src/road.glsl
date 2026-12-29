// The Living Road, lit like a game: a night drive seen from the driver's seat.
// Same uniforms and geometry as road.glsl (the horizon, the road's middle and width), so the
// shapes drawn over it (lamps, posts, the words on signs) still stand in the right places.
precision highp float;

varying vec2 v_coords;
uniform vec2 size;
uniform float alpha;

uniform float u_time;
uniform float u_dist;
uniform float u_head;
uniform float u_curve;
uniform float u_speed;
uniform float u_lights;
uniform float u_bass;
uniform float u_level;
uniform float u_pass;
uniform float u_nocars;   // 1: no traffic and no car ahead (pictures for the website); the desktop leaves it 0
uniform float u_net;
uniform float u_rain;
uniform float u_snow;
uniform float u_fog;
uniform float u_night;
uniform vec2 u_sun;
uniform vec3 u_top;
uniform vec3 u_low;
uniform vec3 u_accent;
uniform vec3 u_signs;
uniform float u_mode;   // 0 the road, 1 the lake

const float H = 0.50;

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 345.45));
    p += dot(p, p + 34.345);
    return fract(p.x * p.y);
}
float noise(float x) {
    float i = floor(x), f = fract(x);
    f = f * f * (3.0 - 2.0 * f);
    return mix(hash(vec2(i, 7.0)), hash(vec2(i + 1.0, 7.0)), f);
}
float noise2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
float fbm3(vec2 p) {
    return noise2(p) * 0.57 + noise2(p * 2.03 + 17.1) * 0.29 + noise2(p * 4.1 + 9.2) * 0.14;
}
float fbm(vec2 p) {
    float v = 0.0, a = 0.5;
    for (int i = 0; i < 4; i++) {
        v += a * noise2(p);
        p = p * 2.03 + vec2(17.1, 9.2);
        a *= 0.5;
    }
    return v;
}
float ridge(float x) {
    return noise(x) * 0.54 + noise(x * 2.3 + 9.0) * 0.26 + noise(x * 5.1 + 3.0) * 0.13 + noise(x * 13.0) * 0.07;
}
float sbox(vec2 q, vec2 hs, float r) {
    vec2 e = abs(q) - hs + r;
    return length(max(e, 0.0)) + min(max(e.x, e.y), 0.0) - r;
}
float sseg(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a, ba = b - a;
    return length(pa - ba * clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0));
}
float middle(float s) {
    float f = 1.0 - s;
    return u_curve * 0.34 * f * f;
}
float halfwidth(float s) {
    return 0.004 + 0.60 * s;
}

// filmic colour (ACES, Narkowicz's fit)
vec3 aces(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

// the air near the horizon: what distant things fade into
vec3 airAt(float up, float day) {
    vec3 night = mix(vec3(0.020, 0.028, 0.050), vec3(0.006, 0.008, 0.016), smoothstep(0.0, 0.5, up));
    vec3 sky = mix(u_low, u_top, smoothstep(0.0, 0.45, up));
    return mix(night + u_low * 0.35, sky, day);
}

// lights over the horizon: the city's glow, the moon (reflected in a wet road too)
vec3 glowAt(vec2 p, float vpx, float up, vec2 moon, float spread) {
    float city = exp(-abs(p.x - vpx) * 2.6 / spread) * exp(-max(up, 0.0) * 9.0 / spread);
    vec3 warm = mix(vec3(1.0, 0.55, 0.22), u_accent, 0.35);
    vec3 c = warm * city * (0.10 + 0.30 * u_net) * (0.35 + 0.65 * u_night);
    float d = length((p - moon) * vec2(1.0, 1.0 / spread));
    c += vec3(0.55, 0.62, 0.80) * exp(-d * 5.0) * 0.20 * u_night * (1.0 - 0.85 * clamp(u_rain + u_fog, 0.0, 1.0));
    return c;
}

// The sky down to the horizon, with the hills and the town. full=0: the cheaper one a lake mirrors.
vec3 skyAt(vec2 p, float px, float vpx, float day, vec2 moon, float full) {
    vec3 col;
        // ---------------- the sky
    float up = H - p.y;
    vec3 zen = mix(vec3(0.004, 0.006, 0.016), u_top * 1.1, day);
    col = mix(airAt(0.0, day), zen, pow(smoothstep(0.0, 0.5, up), 0.7));
    // airglow: a faint green-blue band low in the night sky
    col += vec3(0.010, 0.022, 0.026) * exp(-up * 14.0) * u_night;
    // the milky way, a soft dusty band
    vec2 mw = vec2(p.x * 0.8 + p.y * 0.9 + u_head * 0.01, p.y - p.x * 0.35);
    float band = exp(-pow((mw.y - 0.14) * 5.0, 2.0));
    float dust = band > 0.05 && full > 0.5 ? noise2(mw * 7.0) * noise2(mw * 23.0 + 4.0) * 1.3 : 0.0;
    col += vec3(0.05, 0.055, 0.075) * band * dust * u_night * smoothstep(0.05, 0.3, up);
    // stars: many faint, few bright, softly blooming
    if (u_night > 0.01 && full > 0.5) {
        for (int k = 0; k < 2; k++) {
            float sc = k == 0 ? 160.0 : 60.0;
            vec2 g = vec2(p.x + u_head * 0.02, p.y) * sc;
            vec2 c = floor(g);
            float h = hash(c + float(k) * 13.0);
            if (h > (k == 0 ? 0.90 : 0.975)) {
                vec2 o = vec2(hash(c + 3.1), hash(c + 5.7)) * 0.6 + 0.2;
                float d = length(fract(g) - o) / sc * size.y;
                float tw = 0.7 + 0.3 * sin(u_time * (0.8 + h * 2.0) + h * 400.0);
                float b = (k == 0 ? 0.25 : 1.0) * fract(h * 97.0);
                vec3 sc3 = mix(vec3(1.0, 0.85, 0.7), vec3(0.75, 0.85, 1.0), fract(h * 31.0));
                col += smoothstep(0.2, 0.8, u_night) * (1.0 - 0.9 * clamp(u_rain + u_fog, 0.0, 1.0)) * sc3 * b * tw * (exp(-d * d * 0.9) * 1.2 + exp(-d * 0.9) * 0.06 * float(k));
            }
        }
        col *= 1.0;
    }
    // the moon (or the sun) with its halo in the air
    if (u_sun.y > -0.5) {
        float d = length(p - moon);
        float r = mix(0.034, 0.024, u_night);
        vec3 sc = mix(vec3(6.0, 4.6, 3.0), vec3(1.6, 1.65, 1.75), u_night);
        float disc = smoothstep(r + px, r - px, d);
        // by day the sun of the style: big, yellow above and hot pink below, its lower half cut in
        // stripes that thicken towards the horizon; by night the moon, with darker seas on its face
        float retro = smoothstep(0.55, 0.15, u_night);
        float rs = mix(r, 0.085, retro);
        float sdisc = smoothstep(rs + px, rs - px, d);
        float clear = 1.0 - 0.8 * clamp(u_rain + u_fog, 0.0, 1.0);
        if (retro > 0.0 && sdisc > 0.0) {
            vec2 f = (p - moon) / rs;                 // -1 at the top (p.y grows downwards), 1 at the bottom
            vec3 top = vec3(1.35, 1.05, 0.30), bottom = vec3(1.25, 0.18, 0.55);
            vec3 face = mix(top, bottom, smoothstep(-0.9, 0.9, f.y));
            // stripes: from the middle down, each gap a little wider than the one above
            float y = f.y;
            float band = fract(y * 6.0 + 0.1);
            float gap = mix(0.12, 0.62, smoothstep(0.0, 1.0, y));
            float cut = y > 0.0 ? smoothstep(gap - 0.04, gap, band) : 1.0;
            col = mix(col, face, sdisc * cut * retro);
        }
        if (disc > 0.0 && retro < 1.0) {
            vec2 f = (p - moon) / r;
            float seas = 1.0 - 0.22 * u_night * smoothstep(0.42, 0.7, fbm3(f * 2.2 + 5.0));
            float limb = 1.0 - 0.25 * dot(f, f);
            col = mix(col, sc * seas * limb, disc * (1.0 - retro));
        }
        col += sc * (exp(-d * 18.0) * 0.10 + exp(-d * 4.0) * 0.05) * (1.0 - disc) * (1.0 - retro);
        // its glow: warm and pink around the big sun, no white glare
        col += mix(vec3(1.0, 0.85, 0.6), vec3(1.0, 0.35, 0.55), retro) * (exp(-max(d - rs, 0.0) * 14.0) * 0.35 + exp(-d * 5.0) * 0.18) * (1.0 - sdisc * retro) * day * clear;
    }
    // clouds: lit from the moon's side, thicker towards the horizon
    vec2 cp = vec2((p.x + u_head * 0.03) / (up + 0.12), 1.0 / (up + 0.12));
    cp = cp * vec2(0.45, 0.35) + vec2(u_time * 0.004, 0.0);
    float cov = mix(0.50, 0.05, clamp(u_rain + u_fog * 0.5, 0.0, 1.0));
    float n0 = noise2(cp);
    float cf = n0 * 0.60 + noise2(cp * 2.03 + 17.1) * 0.30 + noise2(cp * 4.6 + 9.2) * 0.10;
    float dens = smoothstep(cov, cov + 0.35, cf);
    // lit on the moon's side: thinner there
    float lit = smoothstep(cov + 0.35, cov, cf + (noise2(cp + normalize(moon - p) * 0.12) - n0) * 0.6);
    float near = exp(-length(p - moon) * 2.5);
    vec3 cloudDark = mix(vec3(0.010, 0.012, 0.020), u_low * 0.8 + u_top * 0.3, day);
    vec3 cloudLit = mix(vec3(0.16, 0.17, 0.21) * (0.35 + 2.2 * near), vec3(1.0, 0.85, 0.7) * 0.9, day);
    vec3 gs = glowAt(p, vpx, up, moon, 1.0);
    vec3 cc = cloudDark + cloudLit * lit * 0.6 + gs * 0.6;
    col = mix(col, cc, dens * smoothstep(0.0, 0.12, up) * 0.92);

    // the city's glow under the clouds
    col += gs * 0.6;

    // ---------------- far hills: three rows, each further one lost in the air
    if (up < 0.20) {
        for (int i = 0; i < 3; i++) {
            float fi = float(i);
            float sc = 1.4 + fi * 1.2;
            float amp = 0.17 - fi * 0.055;
            if (up > amp + 0.006) continue;
            float m = 0.006 + amp * ridge(p.x * sc + u_head * (0.08 + fi * 0.07) + fi * 31.0);
            float inside = smoothstep(m + px, m - px, up);
            if (inside > 0.0) {
                float dist = 1.0 - fi / 3.0;         // 1 far .. near
                // trees on the slopes: fine texture, moonlight catching the ridge
                float tex = noise2(vec2(p.x * (40.0 + fi * 30.0), up * (90.0 + fi * 60.0)));
                vec3 hill = mix(vec3(0.004, 0.006, 0.009), vec3(0.05, 0.07, 0.05) * 0.8, day) * (0.6 + 0.8 * tex);
                float rim = exp(-(m - up) * (160.0 + fi * 100.0)) * u_night * 0.6;
                hill += vec3(0.10, 0.12, 0.17) * rim * (0.3 + 0.7 * near);
                hill = mix(hill, mix(airAt(up, day), vec3(dot(airAt(up, day), vec3(0.33))), 0.4) * 0.85, 0.80 * dist * dist + 0.05);
                col = mix(col, hill, inside);
            }
        }
    }
    // a forest along the fields, the treetops ragged
    if (up < 0.045) {
        float tx = p.x * 70.0 + u_head * 2.0;
        float top = 0.010 + 0.022 * noise(p.x * 6.0 + u_head * 0.3) + 0.006 * hash(vec2(floor(tx), 5.0)) * (1.0 - abs(fract(tx) - 0.5) * 2.0);
        top *= max(smoothstep(0.10, 0.6, abs(p.x - vpx)), u_mode);
        float f = smoothstep(top + px, top - px, up);
        vec3 tree = mix(vec3(0.003, 0.004, 0.006), vec3(0.02, 0.035, 0.02), day);
        col = mix(col, mix(tree, airAt(0.0, day), 0.35), f);
    }
    // wind turbines along the hills, turning; a red light on each at night
    if (full > 0.5 && up < 0.18) {
        for (int k = 0; k < 4; k++) {
            float fk = float(k);
            float tx = (k < 2 ? -1.05 + fk * 0.30 : 0.62 + (fk - 2.0) * 0.36) - u_head * 0.05;
            if (abs(p.x - tx) > 0.08) continue;
            float th = 0.085 + 0.018 * fk;
            vec2 hub = vec2(tx, H - th);
            vec3 tc = mix(vec3(0.012, 0.012, 0.018), vec3(0.78, 0.80, 0.84), day);
            tc = mix(tc, airAt(th, day), 0.45);
            float d = sseg(p, vec2(tx, H), hub) - 0.0016 * (1.0 + (p.y - hub.y) / th);
            float rot = u_time * (0.9 + 0.15 * fk) + fk * 2.1;
            for (int b = 0; b < 3; b++) {
                float a = rot + float(b) * 2.0944;
                d = min(d, sseg(p, hub, hub + vec2(sin(a), -cos(a)) * 0.068) - 0.0016 * (1.0 - 0.6 * length(p - hub) / 0.068));
            }
            col = mix(col, tc, smoothstep(px, -px, d));
            float blink = step(0.5, fract(u_time * 0.5 + fk * 0.3));
            col += vec3(1.0, 0.08, 0.04) * exp(-length(p - hub) / (1.6 * px)) * blink * u_night * 1.5;
        }
    }
    // the city ahead: towers in the haze, lit windows, neon along their tops, a glow over it all
    vec3 neonA = mix(u_accent, vec3(1.0, 0.25, 0.65), 0.45);
    vec3 neonB = vec3(0.25, 0.85, 1.0);
    col += mix(neonA, vec3(0.55, 0.20, 0.75), 0.5) * exp(-abs(p.x - vpx) * 1.6) * exp(-up * 7.0) * 0.20 * u_night * (0.8 + 0.4 * u_net);
    if (up < 0.075) {
        float cx = (p.x - vpx) * 75.0;
        float ci = floor(cx);
        float near2 = exp(-abs(ci) * 0.07);
        float hh = hash(vec2(ci, 2.0));
        float th = (0.006 + 0.062 * hh * hh * near2) * step(0.04, near2);
        if (up < th) {
            vec3 b = mix(vec3(0.010, 0.010, 0.016), airAt(up, day) * 0.8, 0.35) * (1.0 - 0.3 * u_night);
            float edge = step(fract(cx), 0.08) + step(0.92, fract(cx));
            b += (u_low * 0.3 + neonA * 0.05 * u_night) * edge * 0.3;
            if (full > 0.5) {
                vec2 g = vec2(fract(cx) * 6.0, up * 900.0);
                vec2 wc = vec2(ci * 6.0 + floor(g.x), floor(g.y));
                float lit = step(0.62 - 0.25 * u_net, hash(wc)) * step(0.25, fract(g.x)) * step(0.4, fract(g.y));
                vec3 wl = mix(vec3(1.0, 0.78, 0.50), vec3(0.75, 0.88, 1.0), step(0.6, hash(wc + 9.0)));
                b += wl * lit * mix(0.06, 0.55, u_night);
            }
            col = b;
            // neon crowning some of them
            float crown = exp(-(th - up) * 3000.0) * step(0.55, fract(hh * 7.3));
            col += mix(neonA, neonB, step(0.5, fract(hh * 3.1))) * crown * (0.4 + 1.8 * u_night);
        }
        // a red light blinking on the tallest
        float bl = step(0.85, hh) * step(0.5, fract(u_time * 0.5 + hh * 9.0));
        vec2 tip = vec2((ci + 0.5) / 75.0 + vpx, H - th - 0.002);
        col += vec3(1.0, 0.1, 0.05) * bl * exp(-length(p - tip) * size.y * 0.5) * u_night * 1.5;
    }
    // nearer towers either side of where the road goes in, some with neon boards
    if (up < 0.26) {
        float fx = (p.x - vpx) * 20.0;
        float fi = floor(fx);
        float side = abs(fi + 0.5);
        float fh = hash(vec2(fi, 5.0));
        float th = (0.03 + 0.21 * fh * fh * exp(-side * 0.16)) * step(1.6, side) * step(side, 10.0) * step(0.25, fh);
        if (up < th) {
            float fr = fract(fx);
            vec3 b = mix(vec3(0.006, 0.006, 0.011), airAt(up, day) * 0.55, 0.25 + 0.2 * day);
            // the side facing the road, lit by the city's glow
            float face = (fi + 0.5 > 0.0 ? 1.0 - fr : fr);
            b += neonA * 0.025 * u_night * smoothstep(0.7, 1.0, face);
            if (full > 0.5) {
                vec2 g = vec2(fr * 9.0, up * 420.0);
                vec2 wc = vec2(fi * 9.0 + floor(g.x), floor(g.y));
                float lit = step(0.58 - 0.2 * u_net, hash(wc + 2.0)) * step(0.22, fract(g.x)) * step(0.35, fract(g.y)) * step(0.08, fr) * step(fr, 0.92);
                vec3 wl = mix(vec3(1.0, 0.80, 0.55), vec3(0.70, 0.88, 1.0), step(0.55, hash(wc + 4.0)));
                b += wl * lit * mix(0.05, 0.50, u_night);
                // a neon board near the top, its light running
                float bt = th - 0.014;
                if (fract(fh * 13.0) > 0.45 && up < bt && up > bt - 0.034 && fr > 0.12 && fr < 0.88) {
                    vec3 n1 = mix(neonA, neonB, step(0.5, fract(fh * 5.0)));
                    vec3 n2 = mix(neonB, vec3(1.0, 0.85, 0.3), step(0.5, fract(fh * 9.0)));
                    float run = step(0.5, fract(fr * 3.0 - u_time * 0.4 + fh * 3.0));
                    float rows = step(0.3, fract((bt - up) / 0.034 * 3.0));
                    float edge = smoothstep(0.0, 0.004, min(min(up - (bt - 0.034), bt - up), min(fr - 0.12, 0.88 - fr) / 20.0));
                    b = mix(n1, n2, run) * (0.10 + 0.50 * u_night) * (0.55 + 0.45 * rows) * (0.5 + 0.5 * edge);
                }
            }
            col = b;
            col += mix(neonA, neonB, step(0.5, fract(fh * 3.1))) * exp(-(th - up) * 2500.0) * step(0.6, fract(fh * 4.7)) * (0.2 + 0.9 * u_night);
        }
        // their boards' light in the air around them
        col += mix(neonA, neonB, 0.4) * 0.02 * u_night * exp(-up * 18.0) * step(1.6, side) * exp(-side * 0.15) * full;
    }
    return col;
}

void main() {
    vec2 uv = v_coords;
    float asp = size.x / size.y;
    vec2 p = vec2((uv.x - 0.5) * asp, uv.y);
    float px = 1.0 / size.y;
    float vpx = middle(0.0);
    float day = 1.0 - u_night;
    vec2 moon = vec2(u_sun.x * asp * 0.42 - u_head * 0.02, H - u_sun.y * 0.42);
    vec3 col;

    if (p.y < H) {
        col = skyAt(p, px, vpx, day, moon, 1.0);
    } else if (u_mode > 0.5) {
        // ---------------- the lake: the sky mirrored, broken by slow waves, the moon's path glittering
        float s = (p.y - H) / (1.0 - H);
        float z = 1.0 / (s + 0.015);
        float X = (p.x - vpx) * z;
        float t = u_time;
        vec2 w = vec2(noise2(vec2(X * 0.9, z * 2.2 - t * 0.35)), noise2(vec2(X * 0.9 + 31.0, z * 2.2 - t * 0.35))) - 0.5;
        w += (vec2(noise2(vec2(X * 3.1, z * 7.0 + t * 0.6)), noise2(vec2(X * 3.1 + 7.0, z * 7.0 + t * 0.6))) - 0.5) * 0.45;
        vec2 rp = vec2(p.x + w.x * 0.06 * s, 2.0 * H - p.y + w.y * 0.05 * s);
        rp.y = min(rp.y, H - 0.0005);
        vec3 refl = skyAt(rp, px, vpx, day, moon, 0.0);
        float fres = 0.25 + 0.75 * pow(1.0 - s, 5.0);
        vec3 deep = mix(vec3(0.002, 0.003, 0.006), vec3(0.03, 0.06, 0.07), day);
        col = mix(deep, refl, fres);
        // the moon's path: sparks on the waves under it, wider nearer
        if (u_sun.y > -0.5) {
            float wd = 0.012 + 0.22 * s;
            float path = exp(-pow((p.x - moon.x) / wd, 2.0));
            if (path > 0.01) {
                float g = noise2(vec2(X * 14.0, z * 40.0 - t * 1.4)) * 0.6 + noise2(vec2(X * 33.0, z * 85.0 + t * 2.1)) * 0.4;
                float spark = smoothstep(0.62 - 0.15 * path, 0.82, g) * path;
                vec3 mc = mix(vec3(6.0, 4.6, 3.0), vec3(1.4, 1.45, 1.6), u_night);
                col += mc * spark * (0.08 + 0.92 * pow(1.0 - s, 1.5)) * (1.0 - 0.85 * clamp(u_rain + u_fog, 0.0, 1.0));
                col += mc * path * 0.02 * (1.0 - s);
            }
        }
        // rain rings the surface
        if (u_rain > 0.01) {
            vec2 g = vec2(X * 1.2, z * 3.0);
            vec2 c = floor(g);
            float ph = fract(t * 0.8 + hash(c));
            float d = length((fract(g) - 0.5) * vec2(1.0, 2.2));
            float ring = smoothstep(0.03, 0.0, abs(d - ph * 0.45)) * (1.0 - ph) * step(1.0 - 0.6 * u_rain, hash(c + 3.0));
            col += refl * ring * 1.5 * s;
        }
        col = mix(col, airAt(0.0, day) * 0.9, exp(-s * 30.0) * 0.6);
    } else {
        // ---------------- the ground
        float s = (p.y - H) / (1.0 - H);
        float z = 1.0 / (s + 0.015);
        float hw = halfwidth(s);
        float x = (p.x - middle(s)) / hw;
        float ax = abs(x);
        float along = z * 2.6 + u_dist;
        float soft = px / hw * 1.4;
        float lamp = u_lights * mix(0.15, 1.0, u_night);
        float fade = smoothstep(0.0, 0.06, s);         // detail fades out in the distance

        // headlights: low beams from the bumper, sharp cut-off ahead, the right reaching further
        float dm = z * 3.0;                              // metres ahead, roughly
        float lat = x * 3.5 / max(dm, 0.5);              // the angle to the side
        float beam = exp(-pow((lat - 0.02) / 0.42, 2.0)) * (1.0 + 0.35 * smoothstep(0.0, 0.25, lat));
        float reach = 1.0 / (1.0 + pow(dm / mix(28.0, 40.0, smoothstep(0.0, 0.3, lat)), 2.2));
        float light = beam * reach * smoothstep(0.03, 0.30, s) * 2.2 * lamp;
        float moonlight = 0.10 * u_night + day * 1.2;

        // the land: grass and soil, darker in the hollows
        vec3 land = vec3(0.0);
        if (ax > 1.0) {
            float g1 = noise2(vec2(x * 0.6, along * 0.05)) * 0.65 + noise2(vec2(x * 1.3, along * 0.11) + 17.0) * 0.35;
            float g2 = noise2(vec2(x * 8.0, along * 0.9));
            land = mix(vec3(0.035, 0.045, 0.030), vec3(0.11, 0.15, 0.07), day) * (0.5 + 0.8 * g1) * mix(1.0, 0.7 + 0.6 * g2, fade);
            // farms far off: a few warm lights in the dark
            if (s < 0.14 && u_night > 0.05) {
                vec2 fg = vec2(x * 0.12, along * 0.018);
                vec2 fc = floor(fg);
                if (hash(fc + 21.0) > 0.86) {
                    vec2 fo = vec2(hash(fc + 3.0), hash(fc + 8.0)) * 0.6 + 0.2;
                    float dd = length(vec2((fract(fg.x) - fo.x) * hw / 0.12, (p.y - (H + (2.6 / max((fc.y + fo.y) / 0.018 - u_dist, 1.0) - 0.015) * (1.0 - H)))));
                    land += vec3(1.0, 0.72, 0.40) * exp(-dd / (1.3 * px)) * 2.0 * u_night;
                }
            }
            // the shoulder: gravel just outside the edge line
            float shoulder = smoothstep(1.35, 1.12, ax);
            if (shoulder > 0.0) {
                vec3 gravel = vec3(0.06, 0.058, 0.055) * (0.6 + 0.8 * hash(floor(vec2(x * 90.0, along * 30.0))) * fade + 0.2);
                land = mix(land, gravel, shoulder);
            }
        }

        // asphalt: fine grain, a polished track where the tyres run, patches and cracks
        float grain = 0.5;
        float on = smoothstep(1.04 + soft, 1.04 - soft, ax);
        vec3 alb = land;
        if (on > 0.0) {
            grain = mix(0.5, hash(floor(vec2(x * 160.0, along * 40.0))), fade);
            float patchy = noise2(vec2(x * 1.2, along * 0.12)) * 0.7 + noise2(vec2(x * 5.0, along * 0.5)) * 0.3;
            float crack = smoothstep(0.012, 0.0, abs(noise2(vec2(x * 3.0, along * 0.6)) * 0.7 + noise2(vec2(x * 9.0, along * 1.7)) * 0.3 - 0.5)) * 0.25 * fade;
            float track = exp(-pow((ax - 0.48) * 5.5, 2.0));
            vec3 tar = vec3(0.045, 0.045, 0.050) * (0.75 + 0.5 * patchy) * (0.8 + 0.4 * grain) * (1.0 - 0.18 * track) * (1.0 - 0.5 * crack);
            alb = mix(land, tar, on);
        }

        // paint: dashed middle, solid edges, glass beads that shine back in the lights
        float mid = smoothstep(0.018 + soft, 0.018 - soft * 0.5, ax) * step(fract(along * 0.22), 0.45);
        float edge = smoothstep(0.022 + soft, 0.022 - soft * 0.5, abs(ax - 0.95));
        float paint = max(mid, edge) * smoothstep(0.003, 0.04, s);
        alb = mix(alb, vec3(0.75, 0.74, 0.70) * (0.85 + 0.3 * grain), paint * 0.9);

        // light falling on it
        vec3 headCol = vec3(1.0, 0.96, 0.88);
        col = alb * ((moonlight + (1.0 - on) * 0.12 * u_night) * mix(vec3(0.55, 0.65, 0.9), vec3(1.0), day) + headCol * light);
        col += vec3(0.9, 0.9, 0.85) * paint * light * 0.6;                // retroreflection
        vec3 g0 = glowAt(p, vpx, 0.0, moon, 1.0);
        col += g0 * alb * 2.0 * exp(-s * 6.0);  // the city's light on the land

        // cat's eyes in the middle line, glinting in the beams
        float ce = fract(along * 0.11 + 0.5);
        float cat = smoothstep(0.035, 0.0, ax) * smoothstep(0.03, 0.0, abs(ce - 0.5)) * smoothstep(0.03, 0.12, s) * (1.0 - smoothstep(0.5, 0.9, s));
        col += vec3(1.0, 0.85, 0.55) * cat * (0.05 + 0.8 * light) * lamp;

        // wet road: a mirror of the sky's lights, broken by the surface, and puddles
        float wet = clamp(u_rain + u_snow * 0.3, 0.0, 1.0);
        if (wet > 0.0) {
            float pud = smoothstep(0.55, 0.75, fbm3(vec2(x * 1.5, along * 0.25))) * on;
            float rough = mix(3.0, 1.2, pud);
            vec2 rp = vec2(p.x + (noise2(vec2(x * 30.0, along * 2.0)) - 0.5) * 0.01 * rough, 2.0 * H - p.y);
            vec3 refl = glowAt(rp, vpx, H - rp.y, moon, rough * 2.0) * 1.2;
            refl += airAt(0.0, day) * 0.12;
            float fres = 0.15 + 0.85 * pow(1.0 - s, 4.0);
            col = mix(col, col * 0.55, wet * on);                              // wet asphalt is darker
            col += refl * fres * wet * mix(0.5, 1.4, pud) * on;
            col += headCol * light * alb * wet * on * 1.5 * (0.3 + pud);    // the beams' sheen
        }
        // snow on the land
        if (u_snow > 0.01) {
            float cover = u_snow * smoothstep(0.2, 0.6, fbm3(vec2(x * 2.0, along * 0.2)) + (1.0 - on) * 0.4);
            col = mix(col, vec3(0.75, 0.8, 0.9) * (moonlight * 1.6 + light), cover * (1.0 - on * 0.6));
        }
        // a car behind throws its light ahead of us
        if (u_pass >= 0.0) {
            float wash = smoothstep(0.0, 0.16, u_pass) * (1.0 - smoothstep(0.16, 0.36, u_pass));
            col += alb * vec3(1.0, 0.97, 0.9) * wash * exp(-pow((x + 0.45) * 1.4, 2.0)) * smoothstep(0.0, 0.6, s) * 3.0;
        }
        // distance haze
        col = mix(col, airAt(0.0, day) * 0.9 + g0 * 0.5, exp(-s * 22.0) * 0.85);
    }

    // (palms beside the road are sprites, placed in road.rs)
    // (no traffic: the road is ours alone)

    // ---------------- signs beside the road (the words are drawn over, in cockpit.rs)
    for (int i = 0; i < 3; i++) {
        if (u_mode > 0.5) break;
        float ss = i == 0 ? u_signs.x : (i == 1 ? u_signs.y : u_signs.z);
        if (ss > 0.0005 && ss < 1.6) {
            float hs = halfwidth(ss);
            float yb = H + ss * (1.0 - H);
            float side = i == 1 ? -1.0 : 1.0;
            vec2 q = (p - vec2(middle(ss) + side * 1.75 * hs, yb - hs)) / hs;
            float sf = px / hs * 1.5;
            float post = smoothstep(sf, -sf, max(abs(q.x) - 0.022, abs(q.y - 0.61) - 0.39));
            float pan = smoothstep(sf, -sf, max(abs(q.x) - 0.50, abs(q.y) - 0.24));
            float inner = smoothstep(sf, -sf, max(abs(q.x) - 0.475, abs(q.y) - 0.215));
            float glow = exp(-max(max(abs(q.x) - 0.50, abs(q.y) - 0.24), 0.0) * 10.0) * (1.0 - pan);
            col = mix(col, vec3(0.05, 0.05, 0.055), post * (1.0 - pan));
            col += u_accent * glow * 0.25;
            col = mix(col, vec3(0.012, 0.013, 0.018), pan);
            col += u_accent * (pan - inner) * 1.6;
        }
    }

    // ---------------- a car overtakes: somebody sent a message
    if (u_pass >= 0.10 && u_mode < 0.5) {
        float k = (u_pass - 0.10) / 0.90;
        float s = 1.25 * pow(1.0 - k, 2.6) + 0.006;
        float y = H + s * (1.0 - H);
        float hw = halfwidth(s);
        vec2 c = vec2(middle(s) - 0.46 * hw, y - 0.16 * hw);
        float fade = 1.0 - smoothstep(0.86, 1.0, k);
        vec2 q = (p - c) / hw;
        float soft2 = px / hw * 1.5;
        float bw = 0.265 - 0.02 * smoothstep(0.02, -0.06, q.y);
        float body = smoothstep(soft2, -soft2, max(abs(q.x) - bw, abs(q.y - 0.012) - 0.085));
        float cw = 0.205 - 0.55 * max(-q.y - 0.07, 0.0);
        float cabin = smoothstep(soft2, -soft2, max(abs(q.x) - cw, abs(q.y + 0.125) - 0.065));
        float wheel = smoothstep(soft2, -soft2, max(abs(abs(q.x) - 0.215) - 0.04, abs(q.y - 0.115) - 0.035));
        float car = max(body, max(cabin, wheel));
        // our headlights on its paint, a sheen across the roof and the bumper
        float sheen = smoothstep(-0.07, 0.09, q.y) * (1.0 - smoothstep(0.09, 0.1, q.y));
        vec3 paintwork = vec3(0.020, 0.021, 0.026) + vec3(0.10) * sheen * u_lights * (1.0 - k * 0.5);
        vec3 glass = vec3(0.006, 0.007, 0.010) + glowAt(p, vpx, 0.05, moon, 1.0) * 0.4;
        paintwork = mix(paintwork, glass, smoothstep(soft2, -soft2, max(abs(q.x) - cw + 0.025, abs(q.y + 0.122) - 0.042)));
        col *= 1.0 - 0.8 * exp(-dot((q - vec2(0.0, 0.15)) * vec2(2.2, 9.0), (q - vec2(0.0, 0.15)) * vec2(2.2, 9.0))) * fade;
        col = mix(col, paintwork, car * fade);
        // a light bar across the back, blooming, and its glow on the road
        float barq = max(abs(q.x) - 0.24, abs(q.y + 0.005) - 0.008);
        col += vec3(1.0, 0.06, 0.03) * (smoothstep(soft2, -soft2, barq) * 2.5 + exp(-max(barq, 0.0) * 40.0) * 0.5) * fade;
        col += vec3(0.6, 0.02, 0.01) * exp(-dot((q - vec2(0.0, 0.2)) * vec2(1.5, 6.0), (q - vec2(0.0, 0.2)) * vec2(1.5, 6.0))) * fade * 0.3;
    }

    // ---------------- weather
    if (u_fog > 0.01) {
        float band = exp(-abs(p.y - H) * 3.0);
        vec3 fc = airAt(0.0, day) * 1.4 + glowAt(p, vpx, 0.0, moon, 2.0) * 0.8 + vec3(0.02, 0.022, 0.026);
        col = mix(col, fc, clamp(u_fog * (0.30 + 0.65 * band), 0.0, 0.95));
    }
    if (u_snow > 0.01) {
        for (int i = 0; i < 4; i++) {
            float n = float(i) + 1.0;
            float life = fract(n * 0.25 - u_time * (0.10 + 0.22 * u_speed));
            vec2 g = vec2(p.x - vpx * 0.3, p.y - H) / (0.30 + life * 1.5);
            g = g * 17.0 + n * 7.3;
            vec2 c = floor(g);
            float h = hash(c + n);
            float d = length(fract(g) - 0.5 - 0.3 * vec2(sin(u_time + h * 40.0), cos(u_time * 0.8 + h * 30.0)));
            float flake = smoothstep(0.14, 0.0, d) * step(1.0 - 0.42 * u_snow, h) * smoothstep(0.0, 0.25, life) * (1.0 - life);
            col += vec3(0.85, 0.88, 0.95) * flake * (0.35 + 1.5 * u_lights * smoothstep(0.3, 1.0, life));
        }
    }
    if (u_rain > 0.01) {
        // streaks, lit where the beams are
        vec2 g = vec2(p.x * 60.0 + p.y * 6.0, p.y * 2.6 - u_time * 6.0);
        float ci = floor(g.x);
        g.y += hash(vec2(ci, 4.0)) * 9.0;
        float h = hash(vec2(ci, floor(g.y)));
        float st = smoothstep(0.08, 0.0, abs(fract(g.x) - 0.5)) * smoothstep(0.0, 0.6, fract(g.y)) * step(1.0 - 0.25 * u_rain, h);
        float inBeam = smoothstep(0.25, 0.7, p.y) * exp(-pow(p.x - vpx, 2.0) * 3.0);
        col += vec3(0.7, 0.75, 0.85) * st * (0.012 + 0.10 * inBeam * u_lights);
        // drops on the glass, until the wiper comes by (not by the lake)
        if (u_mode < 0.5) {
        float period = mix(5.5, 2.4, u_rain);
        float ph = fract(u_time / period);
        float swing = ph < 0.36 ? (0.5 - 0.5 * cos(ph / 0.36 * 6.28318)) : 0.0;
        vec2 piv = vec2(-0.10 * asp, 1.06);
        vec2 a = p - piv;
        float ang = atan(a.x, -a.y);
        float lo = -1.20, hi = 1.22;
        float blade = mix(hi, lo, swing);
        float len = length(a);
        float swept = step(lo, ang) * step(ang, hi) * step(len, 0.98) * step(0.16, len);
        float u = clamp((hi - ang) / (hi - lo), 0.0, 1.0);
        float back = 0.36 * (1.0 - acos(1.0 - 2.0 * u) / 6.28318);
        float since = ph >= back ? ph - back : ph + 1.0 - back;
        float fresh = mix(1.0, smoothstep(0.02, 0.85, since), swept);
        vec2 dg = p * 30.0;
        vec2 dc = floor(dg);
        float dh = hash(dc + 17.0);
        vec2 dof = vec2(hash(dc + 1.3), hash(dc + 2.9)) * 0.56 + 0.22;
        vec2 dd = fract(dg) - dof;
        float dr = 0.05 + 0.12 * fract(dh * 31.0);
        float drop = smoothstep(dr, dr * 0.6, length(dd)) * step(1.0 - 0.62 * u_rain, dh) * step(dh * 0.9, fresh);
        // each drop is a little lens: it shows the world upside down, brighter, sharper
        vec2 lp = vec2(p.x - dd.x * 0.08, 2.0 * H - p.y + dd.y * 0.08);
        vec3 inner = glowAt(lp, vpx, H - lp.y, moon, 0.5) * 2.0 + airAt(0.1, day) * 0.8;
        col = mix(col, inner, drop * 0.75);
        col += vec3(0.8) * smoothstep(dr * 0.30, 0.0, length(dd + dr * 0.35)) * drop * 0.5;
        if (ph < 0.36 && len < 0.99 && len > 0.10) {
            float off = abs(ang - blade) * len;
            col *= 1.0 - 0.95 * smoothstep(0.0085, 0.0045, off);
        }
        }
    }

    // ---------------- the lens: exposure, filmic curve, vignette, a touch of grain
    vec2 v = uv - 0.5;
    col *= 1.0 - 0.45 * dot(v, v) * 1.6;
    col = aces(col * mix(2.6, 1.15, day));
    // a film's grade: shadows towards teal, lights towards warm, a little more colour
    float lum = dot(col, vec3(0.299, 0.587, 0.114));
    col *= mix(vec3(0.90, 1.0, 1.10), vec3(1.06, 1.0, 0.92), smoothstep(0.05, 0.6, lum));
    col = mix(vec3(lum), col, 1.12);
    col = pow(col, vec3(1.0 / 1.12));
    col += (hash(gl_FragCoord.xy * 0.37 + fract(u_time)) - 0.5) / 160.0;
    gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0) * alpha;
}
