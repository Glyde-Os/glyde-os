// The ground of the period themes' roads, from the horizon down: what moves under the wheels.
// (The sky and the hills are a still picture, trees and lamps are pictures too: era.rs places them.)
precision highp float;

varying vec2 v_coords;
uniform vec2 size;
uniform float alpha;
uniform float u_dist;
uniform float u_era;      // 1: 1900, 2: 1910, 3: 1920; 12: 1910's telegraph wires, over the sky
uniform vec4 u_road;      // its middle far away and near, how it bends, its half width near (in picture heights)
uniform vec2 u_frame;     // the whole picture's height in pixels, the horizon (from the top, 0..1)

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 345.45));
    p += dot(p, p + 34.345);
    return fract(p.x * p.y);
}
float noise2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
// (as era.rs: middle, half)
float middle(float v) { return u_road.y * v + u_road.x * (1.0 - v) + u_road.z * sin(3.14159 * sqrt(v)) * (1.0 - v); }
float halfw(float v) { return u_road.w * v + 0.0025; }
// a stripe between a and b, soft over w
float band(float x, float a, float b, float w) { return smoothstep(a - w, a + w, x) * (1.0 - smoothstep(b - w, b + w, x)); }

void main() {
    float H = u_frame.x, hz = u_frame.y;
    float px = 1.0 / (H * (1.0 - hz));       // one pixel, in v
    vec3 col;
    if (u_era > 10.0) {
        // wires: they run beside the road from pole to pole, hanging a little between them
        float x = (v_coords.x - 0.5) * size.x / H;
        float y = v_coords.y * size.y / H;
        float a = 0.0;
        for (int i = 0; i < 4; i++) {
            float q = (i < 2 ? -1.0 : 1.0) * (i == 0 || i == 3 ? 0.12 : 0.05);
            float lo = 0.02, hi = 1.6;
            for (int k = 0; k < 11; k++) {
                float m = (lo + hi) * 0.5;
                if (middle(min(m, 1.0)) + 1.75 * halfw(m) + q * 1.0 * m < x) lo = m; else hi = m;
            }
            float v = (lo + hi) * 0.5;
            if (v > 0.03 && v < 1.55) {
                float along = 2.6 / (v + 0.012) + u_dist;
                float f = fract(along / 15.0) - 0.5;
                float sag = (0.25 - f * f) * 0.30;
                float yy = hz + v * (1.0 - hz) - (0.975 - sag) * v;
                float w = 0.0007 + 0.0011 * v;
                // (steep near the poles: the distance across the line, not down)
                a = max(a, (1.0 - smoothstep(w, w + 1.4 / H, abs(y - yy) * 0.8)) * smoothstep(0.03, 0.08, v));
            }
        }
        gl_FragColor = vec4(vec3(0.30, 0.26, 0.23), 1.0) * a * 0.8 * alpha;
        return;
    }
    float v = max(v_coords.y * size.y / H / (1.0 - hz), 0.0005);
    float x = (v_coords.x - 0.5) * size.x / H;
    float along = 2.6 / (v + 0.012) + u_dist;
    float per = 2.6 / ((v + 0.012) * (v + 0.012)) * px;     // how much road one pixel down is
    float hw = halfw(v);
    float k = (x - middle(v)) / hw;
    float kp = 1.0 / (H * hw);                              // one pixel across, in k
    float ak = abs(k);

    if (u_era < 1.5) {
        // 1900: flat colours inside dark lines; a dirt track with grass in its middle
        vec3 ink = vec3(0.172, 0.141, 0.094);
        col = mix(vec3(0.639, 0.635, 0.341), vec3(0.541, 0.576, 0.314), smoothstep(0.0, 0.10, v));
        float f = along / 5.0 + 0.10 * sin(x / (v + 0.1) * 2.3) + 0.06 * sin(x / (v + 0.1) * 5.1 + 2.0);
        float w = (0.8 + 3.0 * v) * per / 5.0;
        float l = 1.0 - smoothstep(w * 0.6, w * 1.4, abs(fract(f) - 0.5));
        col = mix(col, vec3(0.365, 0.416, 0.204), l * (1.0 - smoothstep(0.10, 0.30, w)));
        // tufts
        vec2 c = vec2(floor(along / 1.3), floor(k * 4.0));
        vec2 o = vec2(fract(along / 1.3), fract(k * 4.0)) - 0.5;
        float tuft = step(0.86, hash(c)) * (1.0 - smoothstep(0.05, 0.16, length(o * vec2(1.6, 0.7))));
        col = mix(col, vec3(0.43, 0.48, 0.235), tuft * smoothstep(0.1, 0.25, v));
        float wob = (noise2(vec2(along * 1.4, 3.0)) - 0.5) * 0.05;
        float edge = 1.0 + wob;
        float line = max(0.028, 1.6 * kp);
        col = mix(col, ink, 1.0 - smoothstep(edge + line - kp, edge + line + kp, ak));
        vec3 road = vec3(0.863, 0.733, 0.518);
        float rw = (noise2(vec2(along * 0.9, 11.0 + sign(k))) - 0.5) * 0.07;
        road = mix(road, vec3(0.663, 0.498, 0.302), band(ak, 0.37 + rw, 0.63 + rw, kp));
        float jag = 0.15 + 0.07 * noise2(vec2(along * 5.0, 5.0 + sign(k)));
        road = mix(road, vec3(0.584, 0.600, 0.310), 1.0 - smoothstep(jag - kp, jag + kp, ak));
        vec2 s = vec2(floor(along / 0.55), floor(k * 7.0));
        vec2 so = vec2(fract(along / 0.55), fract(k * 7.0)) - 0.5;
        float r = hash(s);
        float stone = step(0.90, r) * (1.0 - smoothstep(0.12, 0.24, length(so * vec2(1.0, 0.9) + (r - 0.95) * 2.0)));
        road = mix(road, vec3(0.760, 0.610, 0.400), stone * smoothstep(0.08, 0.2, v));
        col = mix(col, road, 1.0 - smoothstep(edge - kp, edge + kp, ak));
    } else if (u_era < 2.5) {
        // 1910: a tinted postcard; fields in soft strips, gravel
        col = mix(vec3(0.647, 0.714, 0.451), vec3(0.373, 0.490, 0.247), smoothstep(0.0, 1.0, v));
        float f = fract(along / 10.0);
        float soft = per / 10.0 * 2.0;
        float strip = band(f, 0.08, 0.40, soft + 0.015), strip2 = band(f, 0.55, 0.80, soft + 0.015);
        float far = 1.0 - smoothstep(0.15, 0.5, soft);
        col = mix(col, vec3(0.788, 0.753, 0.478), strip * 0.36 * far);
        col = mix(col, vec3(0.435, 0.541, 0.322), strip2 * 0.36 * far);
        col *= 0.97 + 0.06 * noise2(vec2(along * 3.0, k * 9.0));
        float edge = 1.0 + (noise2(vec2(along * 0.8, 1.0)) - 0.5) * 0.06;
        col = mix(col, vec3(0.604, 0.580, 0.408), 1.0 - smoothstep(edge + 0.16, edge + 0.20 + kp, ak));
        vec3 road = mix(vec3(0.902, 0.839, 0.706), vec3(0.773, 0.682, 0.533), v);
        float rw = (noise2(vec2(along * 0.6, 4.0 + sign(k))) - 0.5) * 0.05;
        road = mix(road, vec3(0.690, 0.608, 0.478), 0.75 * band(ak, 0.36 + rw, 0.56 + rw, 0.02 + kp));
        for (int i = 0; i < 2; i++) {
            float g = i == 0 ? 0.16 : 0.31;
            vec2 q = vec2(along / g, k * (i == 0 ? 26.0 : 13.0) + float(i) * 7.3);
            vec2 id = floor(q);
            float r = hash(id + float(i) * 31.0);
            float d = length((fract(q) - 0.5 + (vec2(r, fract(r * 7.0)) - 0.5) * 0.4) * vec2(1.0, 1.0));
            float dot_ = step(0.80, r) * (1.0 - smoothstep(0.14, 0.26, d)) * (1.0 - smoothstep(0.2, 0.6, per / g));
            road = mix(road, fract(r * 13.0) > 0.45 ? vec3(0.553, 0.490, 0.388) : vec3(0.93, 0.875, 0.765), dot_ * 0.7);
        }
        col = mix(col, road, 1.0 - smoothstep(edge - 0.01 - kp, edge + 0.01 + kp, ak));
        // the print's dots, and its warm tone
        vec2 g = mat2(0.866, 0.5, -0.5, 0.866) * gl_FragCoord.xy / (H / 240.0);
        col = mix(col, vec3(0.42, 0.29, 0.227), 0.10 * (1.0 - smoothstep(0.22, 0.34, length(fract(g) - 0.5))));
        col = mix(col, vec3(0.91, 0.788, 0.557), 0.10);
    } else {
        // 1920: asphalt, gold edges, a dashed middle
        vec3 gold = vec3(0.851, 0.682, 0.373);
        col = vec3(0.051, 0.106, 0.129);
        float w = 0.7 * per / 6.0;
        col = mix(col, gold, 0.20 * (1.0 - smoothstep(w, w * 2.2, abs(fract(along / 6.0) - 0.5))) * (1.0 - smoothstep(0.06, 0.22, w)));
        float line = max(0.030, 1.2 * kp);
        col = mix(col, gold, 1.0 - smoothstep(1.07 + line - kp, 1.07 + line + kp, ak));
        col = mix(col, vec3(0.039, 0.067, 0.082), 1.0 - smoothstep(1.07 - kp, 1.07 + kp, ak));
        vec3 road = vec3(0.133, 0.192, 0.227) * (0.97 + 0.05 * noise2(vec2(along * 9.0, k * 40.0)));
        // the light of the lamps on the road, every 14
        float lamp = fract(along / 15.0) - 0.5;
        road += vec3(0.16, 0.13, 0.075) * exp(-lamp * lamp * 34.0) * smoothstep(0.1, 1.1, ak) * smoothstep(0.02, 0.15, v);
        road = mix(road, gold, band(ak, 0.918, 0.942, kp));
        float dash = band(fract(along / 3.0), 0.12, 0.60, per / 3.0 + 0.004);
        float far = smoothstep(0.35, 0.8, per / 3.0);
        road = mix(road, vec3(0.953, 0.894, 0.741), (1.0 - smoothstep(max(0.022, 0.7 * kp) - kp * 0.5, max(0.022, 0.7 * kp) + kp, ak)) * mix(dash, 0.4, far));
        col = mix(col, road, 1.0 - smoothstep(1.0 - kp, 1.0 + kp, ak));
        col = mix(vec3(0.10, 0.20, 0.23), col, smoothstep(0.0, 0.05, v));
    }
    gl_FragColor = vec4(col, 1.0) * alpha;
}
