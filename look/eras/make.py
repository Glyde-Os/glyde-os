#!/usr/bin/env python3
"""Draws the period themes' parts (dials, plates, trees, cars, the still background) into
compositor/src/era/YEAR/*.png, from the drawings in draft.py.   look/eras/make.py [YEAR ...]
Needs rsvg-convert. The fonts come from fonts/ here, not from the system."""
import os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import draft as d
from draft import *
OUT = os.path.join(HERE, "../../compositor/src/era")
TMP = tempfile.mkdtemp()
open(f"{TMP}/fonts.conf", "w").write(f'<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd"><fontconfig><dir>{HERE}/fonts</dir><cachedir>{TMP}/fc</cachedir></fontconfig>')
NAMES = {"ElsieSwash": "Elsie Swash Caps", "Goudy": "Goudy Bookletter 1911", "Josefin": "Josefin Sans Medium"}
jobs = []
UNITS = []
def art(era, name, w, h, body, k=3.0, x=0.0, y=0.0):
    """One picture: the part of the drawing at x, y, w by h, at k pixels a unit."""
    for a, b in NAMES.items(): body = body.replace(f'font-family="{a}"', f'font-family="{b}"')
    UNITS.append((era, name, k))
    svg = f'<svg xmlns="http://www.w3.org/2000/svg" width="{w*k:.0f}" height="{h*k:.0f}" viewBox="{x} {y} {w} {h}"><defs>{DEFS[era]}</defs>{body}</svg>'
    os.makedirs(f"{OUT}/{era}", exist_ok=True)
    f = f"{TMP}/{era}-{name}.svg"; open(f, "w").write(svg); jobs.append((f, f"{OUT}/{era}/{name}.png"))
# the dash is shown at K of its drawn height (compositor/src/era.rs K): its background is drawn
# that much wider, so its pattern keeps its shape when the screen's width is fitted to it
K = 56 / 84; WD = round(W / K)
def wide(fn):
    old = d.W; d.W = WD
    try: return fn()
    finally: d.W = old
def run(j):
    subprocess.run(["rsvg-convert", "--unlimited", "-o", j[1], j[0]], check=True, env={**os.environ, "FONTCONFIG_FILE": f"{TMP}/fonts.conf"})

def icons(era, normal, lit, blank):
    for k in ("chat", "set", "grid", "power"):
        for n, c in (("", normal), ("_on", lit)): art(era, f"i_{k}{n}", 34, 34, blank(n) + icon(k, 17, 17, c, .8), 3)

def face(*a, **k):
    """A dial without its needle."""
    s = dial(*a, **k); x, y, r = a[:3]; i = s.index(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r*.1:.1f}"')
    j = s.rindex("<polygon", 0, i); return s[:j] + s[i:]
def clock(*a, **k):
    s = clockface(*a, **k); i = s.index("<polygon"); return s[:i]

def y1900():
    E, ink = 1900, "#2c2418"
    s = scene1900()
    # the still background: sky, sun, hills, field (what moves is drawn live)
    b = [rect(0, 0, W, H, "url(#sky)")]; cx, cy = 1010, 372
    for r, c in ((330, "#f3d9a0"), (262, "#f6cf86"), (196, "#f5bd66")): b.append(circ(cx, cy, r, c, 'opacity=".75"'))
    b.append(circ(cx, cy, 128, "#ee9a4a", f'stroke="{ink}" stroke-width="3"'))
    for base, amp, seed, c in ((430, 46, 3, "#9aa884"), (452, 30, 8, "#7f9468"), (476, 18, 5, "#a3a257")): b.append(hills(base, amp, seed, c, f'stroke="{ink}" stroke-width="2.6"')[0])
    b.append(rect(0, 494, W, H, "#8a9350")); art(E, "back", W, H, "".join(b), 1.5)
    clouds = re.findall(r'<path d="M\d+ \d+ c[^>]*fill="#f(?:beecb|9e6ba)"[^>]*/><path[^>]*/>', s)
    art(E, "cloud1", 440, 130, clouds[0], 2, 108, 128); art(E, "cloud2", 390, 112, clouds[1], 2, 1220, 94)
    h, w = 372, 372 * .13
    art(E, "tree1", 92, 384, f'<path d="M46 378 C{46-w*.8:.0f} {378-h*.3:.0f} {46-w*.75:.0f} {378-h*.78:.0f} 46 {378-h} C{46+w*.75:.0f} {378-h*.78:.0f} {46+w*.8:.0f} {378-h*.3:.0f} 46 378z" fill="#4c6240" stroke="{ink}" stroke-width="3.4"/><path d="M46 {378-h*.1:.0f} C{46-w*.4:.0f} {378-h*.4:.0f} {46+w*.4:.0f} {378-h*.6:.0f} 46 {378-h*.88:.0f}" fill="none" stroke="#2f4029" stroke-width="2.6"/>', 2)
    b = f'<path d="M120 296 C116 250 126 210 122 170" fill="none" stroke="{ink}" stroke-width="13"/><path d="M120 296 C116 250 126 210 122 170" fill="none" stroke="#6b4a2c" stroke-width="8"/><path d="M122 200 C100 190 88 176 80 160 M123 190 C142 180 152 168 160 150" fill="none" stroke="{ink}" stroke-width="5"/>'
    b += f'<path d="M30 168 C2 150 8 104 42 102 C34 60 80 34 108 52 C130 14 192 30 188 70 C226 72 236 124 206 146 C204 184 150 190 130 172 C108 194 52 194 30 168z" fill="#6f8046" stroke="{ink}" stroke-width="3.4"/>'
    b += "".join(f'<path d="M{x} {y} c{14} {-26} {46} {-20} {42} {2} c-3 12 -20 9 -17 -3" fill="none" stroke="#3f5230" stroke-width="2.6"/>' for x, y in ((52, 132), (112, 100), (148, 138), (92, 156), (70, 88))); b += "".join(circ(x, y, 6, "#c8553a", f'stroke="{ink}" stroke-width="1.8"') for x, y in ((60, 112), (100, 74), (160, 92), (186, 120), (132, 150), (84, 170)))
    art(E, "tree2", 240, 300, b, 2)
    g = s[s.index('<g transform="translate('):]; g = g[:g.index("</g>") + 4]; art(E, "car", 140, 160, re.sub(r'translate\([^)]*\) scale\([^)]*\)', "translate(70 156)", g), 4)
    b = "".join(f'<path d="M{40+i*7} 78 C{40+i*7+(i-3)*3} 50 {40+i*7+(i-3)*9} 34 {40+i*7+(i-3)*15} {14+abs(i-3)*7}" fill="none" stroke="{ink}" stroke-width="2.6"/>' for i in range(7)) + "".join(circ(61 + (i - 3) * 22, 14 + abs(i - 3) * 7, 6, "#c8553a", f'stroke="{ink}" stroke-width="2"') for i in (1, 3, 5)); art(E, "grass", 122, 80, b, 2)
    # the dash
    s = wide(dash1900); i = s.index('<rect x="26.0"'); base = s[:i]
    for x in (12, 610, 1096, WD - 12): base = base.replace(screw(x, T + 18, x % 90), "")
    art(E, "dash", WD, D, base, 2, 0, T)
    for n, c, o2 in (("on", "#fbf1d8", 1), ("off", "#e6d3a8", 1)): art(E, f"tab_{n}", 80, 46, rect(0, 3, 80, 42, "#000", 21, 'opacity=".4"') + rect(0, 1, 80, 42, "url(#brass)", 21) + rect(3, 4, 74, 36, c, 18, f'stroke="{ink}" stroke-opacity=".55"'))
    art(E, "drive", 120, 48, rect(0, 2, 120, 46, "#000", 6, 'opacity=".4"') + rect(0, 0, 120, 46, "url(#brass)", 6) + rect(5, 5, 110, 36, "#f6e9c9", 3) + "".join(line(5, 13 + i * 10, 115, 13 + i * 10, "#b59a66", .5, 'opacity=".35"') for i in range(3)))
    en = "url(#enamel)"
    art(E, "cpu", 72, 72, face(36, 35, 33, 0, "CPU", en, ink, "#1d3f78", "Elsie", red=.82)); art(E, "net", 62, 62, face(31, 30, 28, 0, "NET", en, ink, "#1d3f78", "Elsie")); art(E, "clock", 74, 74, clock(37, 36, 35, en, ink, "Elsie", True))
    y = 33; gx = 4; art(E, "sight", 32, 66, rect(gx, y - 30, 24, 8, "url(#brass)", 2) + rect(gx + 3, y - 22, 18, 42, "#f7f0dc", 3) + rect(gx, y + 20, 24, 8, "url(#brass)", 2))
    art(E, "oil", 16, 40, rect(0, 0, 16, 40, "url(#oil)", 2) + line(0, .7, 16, .7, "#ffe1a0", 1.4)); art(E, "glint", 32, 66, rect(gx + 5, y - 21, 3.5, 40, "#fff", 2, 'opacity=".55"') + "".join(line(gx + 15, y - 15 + i * 9, gx + 20, y - 15 + i * 9, ink, .8) for i in range(4)))
    lx, y = 26, 36; art(E, "lamp", 52, 66, f'<path d="M{lx-11} {y+16} C{lx-17} {y} {lx-15} {y-18} {lx-8} {y-29} H{lx+8} C{lx+15} {y-18} {lx+17} {y} {lx+11} {y+16}z" fill="#ffe9b0" opacity=".42" stroke="#f3d996" stroke-width="1.4"/>' + rect(lx - 15, y + 14, 30, 7, "url(#brass)", 2) + rect(lx - 11, y + 21, 22, 7, "url(#brass)", 3))
    art(E, "flame", 52, 66, circ(26, 28, 26, "url(#glow)") + f'<path d="M26 8 C38 26 35 44 26 45 C17 44 14 26 26 8z" fill="#ffb638"/><path d="M26 24 C32 33 30 43 26 44 C22 43 20 33 26 24z" fill="#fff3c4"/>')
    i = s.index('<path d="M1418'); j = s.index("<circle", i); art(E, "horn", 66, 50, s[i:j], 3, 1398, T + 17)
    icons(E, "#3a2208", "#8c2f1b", lambda on: circ(17, 17.6, 15, "#000", 'opacity=".4"') + circ(17, 16.6, 15, "url(#brass)", 'stroke="#2d1a06" stroke-width="1"') + (circ(17, 16.6, 12, "#fbf1d8") if on else ""))
    # a page's frame: paper, two lines, whiplash corners
    w = window(1900); i = w.index('<rect x="64.0"'); j = w.index("<text"); p = w[i:j]
    art(E, "panel", 300, 300, rect(1.5, 1.5, 297, 297, "#0f0f12", 10, f'stroke="{ink}" stroke-width="3"') + rect(8, 8, 284, 284, "none", 6, 'stroke="#b98a3a" stroke-width="1.6"') + "".join(re.sub(r"translate\([^)]*\)", f"translate({a} {b})", m) for m, a, b in zip(re.findall(r'<path transform="translate[^>]*/>', p), (0, 300, 0, 300), (0, 0, 300, 300))), 2)
    art(E, "panel_s", 80, 80, rect(1, 1, 78, 78, "#0f0f12", 8, f'stroke="{ink}" stroke-width="2"') + rect(4.5, 4.5, 71, 71, "none", 5, 'stroke="#b98a3a" stroke-width="1.2"'))

def y1910():
    E, ink = 1910, "#1d1a16"; R = random.Random(4); dots = rect(0, 0, W, H, "url(#dots)", 0, 'opacity=".16"') + rect(0, 0, W, H, "#e8c98e", 0, 'opacity=".10"')
    b = [rect(0, 0, W, H, "url(#sky)")]
    for base, amp, seed, c in ((416, 34, 2, "#a9bcc4"), (434, 24, 11, "#8fa9a6"), (456, 14, 7, "#86a077")): b.append(hills(base, amp, seed, c, 'filter="url(#soft1)"')[0])
    b.append(rect(0, 466, W, H, "#a5b673")); art(E, "back", W, H, "".join(b) + dots, 1.5)
    art(E, "cloud1", 620, 150, "".join(f'<ellipse cx="{R.uniform(170,450):.0f}" cy="{R.uniform(55,95):.0f}" rx="{R.uniform(60,120):.0f}" ry="{R.uniform(9,24):.0f}" fill="#fff6e6" opacity="{R.uniform(.4,.75):.2f}" filter="url(#soft)"/>' for _ in range(5)), 1.5)
    art(E, "cloud2", 520, 120, "".join(f'<ellipse cx="{R.uniform(150,370):.0f}" cy="{R.uniform(48,72):.0f}" rx="{R.uniform(50,100):.0f}" ry="{R.uniform(6,15):.0f}" fill="#fff6e6" opacity="{R.uniform(.4,.7):.2f}" filter="url(#soft)"/>' for _ in range(4)), 1.5)
    h = 440; x, y = 64, 446; w = h / 46
    art(E, "pole", 128, 450, poly([(x - w / 2, y), (x + w / 2, y), (x + w / 3, y - h), (x - w / 3, y - h)], "#4f3e30") + "".join(line(x - h * .13, y - h * (1 - j), x + h * .13, y - h * (1 - j), "#4f3e30", w * .7) + "".join(circ(x + h * q, y - h * (1 - j) - w * .6, w * .42, "#d8ede6") for q in (-.12, -.05, .05, .12)) for j in (.04, .12)), 2)
    for n in (1, 2):
        h = 360; x, y = 130, 366; b = [poly([(x - 9, y), (x + 9, y), (x + 6, y - h * .5), (x - 6, y - h * .5)], "#5a4433")]
        for q in sorted((R.random() ** .5 for _ in range(150)), reverse=True):
            a = R.uniform(0, 6.28); cx, cy = x + math.cos(a) * q * h * .29, y - h * .68 + math.sin(a) * q * h * .28
            c = ("#50703d", "#5f7f45", "#6f8f4e", "#86a35c", "#9db56d")[min(4, max(0, int(2.4 - math.sin(a) * q * 2 + R.uniform(-1, 1))))]; b.append(circ(cx, cy, h * R.uniform(.035, .07), c, 'opacity=".92"'))
        art(E, f"tree{n}", 260, 370, "".join(b), 2)
    s = scene1910(); g = s[s.index('<g transform="translate(', s.index('<ellipse cx="0" cy="2"') - 80):]; g = g[:g.index("</g>") + 4]; art(E, "car", 176, 156, re.sub(r'translate\([^)]*\) scale\([^)]*\)', "translate(88 144)", g), 4)
    i = s.index('<g transform="translate(300 486)'); art(E, "farm", 160, 72, re.sub(r'translate\([^)]*\) scale\([^)]*\)', "translate(4 70)", s[i:s.index("</g>", i) + 4]), 2)
    art(E, "post", 30, 60, rect(9, 8, 12, 52, "#efe6d2", 2, 'stroke="#8d7d63" stroke-width="1"') + rect(9, 8, 12, 9, "#9e2f22", 2), 3)
    s = wide(dash1910); art(E, "dash", WD, D, s[:s.index('<rect x="26.0"')], 2, 0, T)
    for n, c in (("on", "#f5ecd6"), ("off", "url(#leather)")): art(E, f"tab_{n}", 80, 40, rect(0, 0, 80, 40, "url(#brass)", 4) + rect(2.5, 2.5, 75, 35, c, 2.5) + (line(8, 34, 72, 34, "#9e2f22", 2) if n == "on" else ""))
    art(E, "drive", 120, 46, rect(0, 0, 120, 46, "url(#brass)", 23) + rect(4, 4, 112, 38, "#f5ecd6", 19, 'stroke="#1d1a16" stroke-opacity=".4"'))
    en, br = "url(#enamel)", "Federo"
    art(E, "cpu", 76, 76, face(38, 37, 36, 0, "CPU", en, ink, "#9e2f22", br, red=.82)); art(E, "ram", 64, 64, face(32, 31, 30, 0, "RAM", en, ink, ink, br)); art(E, "clock", 74, 74, clock(37, 36, 35, en, ink, br, False))
    for n in ("NET", "BAT"): art(E, n.lower(), 64, 64, face(32, 31, 30, 0, n, en, ink, ink, br, a0=-160, a1=-20))
    qx, qy = 43, 50; art(E, "quad", 86, 66, f'<path d="M{qx-26} {qy-8} A34 34 0 0 1 {qx+26} {qy-8}" fill="none" stroke="url(#brass)" stroke-width="9"/>' + "".join(line(*pt(qx, qy, 30, -160 + i * 14), *pt(qx, qy, 35, -160 + i * 14), "#4a3410", 1.2) for i in range(11)) + txt(qx, qy + 14.5, "VOL", 8.5, "#e2c88e", br, "middle"))
    icons(E, "#e2c88e", "#ff9a6a", lambda on: circ(17, 17, 15, "url(#brass)") + circ(17, 17, 12.2, "#5a2a1c" if on else "#17130f"))
    art(E, "panel", 300, 300, rect(1, 1, 298, 298, "#0f0f12", 5, 'stroke="#1f4231" stroke-width="2"') + rect(6, 6, 288, 288, "none", 3, 'stroke="#d9b763" stroke-width="1.6"') + rect(10, 10, 280, 280, "none", 2, 'stroke="#1f4231" stroke-width="1"'), 2)
    art(E, "panel_s", 80, 80, rect(1, 1, 78, 78, "#0f0f12", 4, 'stroke="#1f4231" stroke-width="2"') + rect(4.5, 4.5, 71, 71, "none", 2, 'stroke="#d9b763" stroke-width="1.4"'))

def stepped(x, y, w, h, s, fill, gold, sw):
    a, b, c, e = x, y, x + w, y + h; t = s * 2
    return poly([(a + t, b), (c - t, b), (c - t, b + s), (c - s, b + s), (c - s, b + t), (c, b + t), (c, e - t), (c - s, e - t), (c - s, e - s), (c - t, e - s), (c - t, e), (a + t, e), (a + t, e - s), (a + s, e - s), (a + s, e - t), (a, e - t), (a, b + t), (a + s, b + t), (a + s, b + s), (a + t, b + s)], fill, f'stroke="{gold}" stroke-width="{sw}"')
def y1920():
    E, gold = 1920, "#d9ae5f"; s = scene1920(); i = s.index('<rect x="0.0" y="470.0"')
    art(E, "back", W, H, s[:i] + rect(0, 470, W, H, "#0d1b21"), 1.5)
    h = 420; x, y = 60, 450; art(E, "lamp_post", 120, 456, circ(x, y - h, 26, "#fff3cf", 'opacity=".25"') + rect(x - h * .014, y - h, h * .028, h, gold) + poly([(x - h * .05, y), (x + h * .05, y), (x + h * .02, y - h * .1), (x - h * .02, y - h * .1)], gold) + circ(x, y - h + 2, 22, "#fff3cf", f'stroke="{gold}" stroke-width="2"') + line(x - h * .07, y - h * .93, x + h * .07, y - h * .93, gold, h * .02), 2)
    art(E, "glow", 200, 200, circ(100, 100, 100, "url(#glow)"), 1.5)
    g = s[s.index('<g transform="translate(', s.index('<ellipse cx="0" cy="2" rx="92"') - 80):]; g = g[:g.rindex("</g>") + 4]; art(E, "car", 196, 182, re.sub(r'translate\([^)]*\) scale\([^)]*\)', "translate(98 168)", g, count=1), 4)
    b = "".join(rect(8 + i * 22, 30 - (i % 3) * 8, 18, 90, "#10222b", 0, f'stroke="{gold}" stroke-width="1.4"') for i in range(5)); art(E, "fence", 124, 64, "".join(rect(6 + i * 14, 14 if i % 2 else 22, 4, 50, gold) for i in range(8)) + rect(0, 30, 124, 3, gold) + rect(0, 52, 124, 3, gold), 2)
    s = wide(dash1920); art(E, "dash", WD, D, s[:s.index("<polygon")], 2, 0, T)
    art(E, "plate", 120, 70, (poly([(12, 4), (108, 4), (108, 11), (119, 11), (119, 61), (108, 61), (108, 68), (12, 68), (12, 61), (1, 61), (1, 11), (12, 11)], "#000", 'opacity=".45"') + poly([(12, 2), (108, 2), (108, 9), (119, 9), (119, 59), (108, 59), (108, 66), (12, 66), (12, 59), (1, 59), (1, 9), (12, 9)], "#0d1214", f'stroke="{gold}" stroke-width="1.8"')))
    for n, c, k in (("on", "url(#bakeon)", gold), ("off", "url(#bake)", "#4a4034")): art(E, f"tab_{n}", 80, 38, rect(.5, .5, 79, 37, c, 3, f'stroke="{k}"'))
    art(E, "drive", 120, 40, rect(.5, .5, 119, 39, "url(#lit)", 2, f'stroke="{gold}" stroke-width="1"'))
    f, c, bz, ui = "#0b0e10", "#f2e6c8", "url(#brass)", "Josefin"
    for n, a in (("CPU", {"red": .82}), ("RAM", {})): art(E, n.lower(), 64, 64, face(32, 31, 30, 0, n, f, c, "#ff7a3c", ui, bz, **a))
    for n in ("NET", "BAT"): art(E, n.lower(), 54, 54, face(27, 26, 25, 0, n, f, c, "#ff7a3c", ui, bz, a0=-160, a1=-20))
    art(E, "drum", 20, 36, rect(1, 1, 18, 34, "url(#drum)", 1.5, f'stroke="{gold}" stroke-width=".7"'))
    art(E, "knob", 52, 60, circ(26, 25, 23, bz) + poly([pt(26, 25, 19 if i % 2 else 21.5, i * 9) for i in range(40)], "url(#bakek)") + txt(26, 58, "VOL", 9, gold, ui, "middle"))
    icons(E, gold, "#ff8a4c", lambda on: rect(3, 3, 28, 28, "#26150d", 3, f'stroke="{gold}" stroke-width="1"') if on else "")
    art(E, "panel", 300, 300, stepped(1.5, 1.5, 297, 297, 11, "#0f0f12", gold, 2.2) + stepped(8, 8, 284, 284, 11, "none", gold, .7), 2)
    art(E, "panel_s", 80, 80, stepped(1, 1, 78, 78, 5, "#0f0f12", gold, 1.8))

# ---- the sign that comes up on the road when driving through time: the next year, as signs were made then
def sign(era):
    if era == 1900:
        b = (poly([(76, 300), (86, 300), (85, 60), (77, 60)], "url(#wood)") + rect(70, 52, 22, 6, "#43210f", 1)
             + poly([(14, 64), (128, 64), (150, 92), (128, 120), (14, 120)], "#e9d3a2", 'stroke="#43210f" stroke-width="3"')
             + poly([(20, 70), (125, 70), (142, 92), (125, 114), (20, 114)], "none", 'stroke="#8c2f1b" stroke-width="1.4"')
             + txt(76, 106, "1910", 38, "#2c2418", "ElsieSwash", "middle"))
    elif era == 1910:
        b = (rect(76, 60, 9, 240, "#4f3e30") + rect(72, 296, 17, 4, "#2e241b")
             + rect(16, 34, 128, 78, "#9e2f22", 5) + rect(21, 39, 118, 68, "#faf4e4", 3) + rect(25, 43, 110, 60, "none", 2, 'stroke="#1d1a16" stroke-width="1"')
             + "".join(circ(x, y, 1.8, "#7d5a1c") for x in (21, 139) for y in (41, 105)) + txt(80, 92, "1920", 40, "#1d1a16", "Federo", "middle"))
    else:
        g = "#d9ae5f"
        b = (rect(76, 70, 8, 230, "url(#brass)") + poly([(66, 300), (94, 300), (88, 284), (72, 284)], "url(#brass)")
             + stepped(8, 22, 144, 74, 7, "#0e1518", g, 2.4) + stepped(14, 28, 132, 62, 6, "none", g, .8)
             + txt(80, 72, "TODAY", 30, g, "Limelight", "middle"))
    art(era, "sign", 160, 300, b, 2)

# ---- the car's dashboard, over the road: a board as wide as the screen, 215 high, and what is on it
CAB = 215
def bigdial(era, name, label, sub, face_, ink, font, num, red=None):
    """A large instrument: 156 by 158, its middle at 78, 77, its needle 48 long, -225..45."""
    x, y, r = 78, 77, 74
    o = [circ(x + 1, y + 4, r, "#000", 'opacity=".5" filter="url(#soft1)"'), circ(x, y, r, "url(#brass)"), circ(x, y, r - 3, "none", 'stroke="#000" stroke-opacity=".28" stroke-width="1.4"'), circ(x, y, r - 8, "none", 'stroke="#000" stroke-opacity=".45" stroke-width="1"'), circ(x, y, r - 9, face_)]
    ang = lambda v: -225 + 270 * v
    if red:
        x1, y1 = pt(x, y, 56, ang(red)); x2, y2 = pt(x, y, 56, ang(1))
        o.append(f'<path d="M{x1:.1f} {y1:.1f} A56 56 0 0 1 {x2:.1f} {y2:.1f}" fill="none" stroke="#b8321f" stroke-width="6"/>')
    o.append(f'<path d="M{pt(x,y,60,ang(0))[0]:.1f} {pt(x,y,60,ang(0))[1]:.1f} A60 60 0 1 1 {pt(x,y,60,ang(1))[0]:.1f} {pt(x,y,60,ang(1))[1]:.1f}" fill="none" stroke="{ink}" stroke-width=".9"/>')
    for i in range(51):
        big, mid = i % 10 == 0, i % 5 == 0; o.append(line(*pt(x, y, 60, ang(i / 50)), *pt(x, y, 50 if big else 54 if mid else 56.5, ang(i / 50)), ink, 2 if big else 1.1 if mid else .6))
    for i in range(6): px, py = pt(x, y, 40.5, ang(i / 5)); o.append(txt(px, py + 4, str(i * 20), 11.5, ink, num, "middle"))
    o += [txt(x, y + 45, label, 9.6, ink, font, "middle", 'letter-spacing=".5"'), txt(x, y + 55, sub, 6.4, ink, font, "middle", 'opacity=".75"')]
    o += [circ(x, y, 7, "url(#brass)", 'stroke="#000" stroke-opacity=".5" stroke-width=".8"'), f'<ellipse cx="{x-14}" cy="{y-34}" rx="36" ry="17" fill="#fff" opacity=".12"/>']
    art(era, name, 156, 158, "".join(o), 2.5)
def bigclock(era, face_, ink, font, roman):
    s = clockface(78, 77, 74, face_, ink, font, roman); s = s[:s.index("<polygon")]
    art(era, "big_clock", 156, 158, circ(79, 81, 74, "#000", 'opacity=".5" filter="url(#soft1)"') + s + circ(78, 77, 5, ink), 2.5)
def hub(era): art(era, "hub", 16, 16, circ(8, 8.6, 7.4, "#000", 'opacity=".4"') + circ(8, 8, 6.8, "url(#brass)", 'stroke="#000" stroke-opacity=".55" stroke-width=".8"'), 4)
def wheel(era, rim, spoke, hub, glint):
    """The upper part of the steering wheel; its middle is below the picture."""
    cx, cy, r = 280, 300, 262; o = [circ(cx + 4, cy + 9, r, "none", 'stroke="#000" stroke-width="22" opacity=".4" filter="url(#soft1)"')]
    for a in (-150, -118, -62, -30) if era != 1920 else (-135, -45):
        p, q = pt(cx, cy, 40, a), pt(cx, cy, r, a); o.append(line(p[0] + 3, p[1] + 6, q[0] + 3, q[1] + 6, "#000", 15, 'opacity=".35" filter="url(#soft1)"') + line(*p, *q, "#000", 14) + line(*p, *q, spoke, 11) + line(*pt(cx, cy, 40, a - 1), *pt(cx, cy, r, a - .5), "#fff", 2, 'opacity=".35"'))
    o += [circ(cx, cy, r, "none", 'stroke="#0a0705" stroke-width="22"'), circ(cx, cy, r, "none", f'stroke="{rim}" stroke-width="18"'), circ(cx, cy, r + 4, "none", f'stroke="{glint}" stroke-width="3.4" opacity=".55"'), circ(cx, cy, r - 7, "none", 'stroke="#000" stroke-width="3" opacity=".3"')]
    if era == 1900: o += [line(*pt(cx, cy, r - 9, a), *pt(cx, cy, r + 9, a), "#2a1206", 1.4) for a in range(-168, -10, 18)]
    if era == 1910: o += [circ(*pt(cx, cy, r - 4, a), 4, "#000", 'opacity=".35"') for a in range(-170, -8, 5)]
    if era == 1920: o += [circ(cx, cy, r, "none", 'stroke="#d9ae5f" stroke-width="1.4"')]
    o += [circ(cx, cy, 98, "#000", 'opacity=".4"'), circ(cx, cy, 96, hub), circ(cx, cy, 88, "none", 'stroke="#000" stroke-opacity=".4" stroke-width="1.5"')]
    art(era, "wheel", 560, CAB, "".join(o), 2)
def roll(top, c1, c2, nail, gap=34):
    """The padded edge along the top: leather, with a row of nails."""
    y = lambda x: 34 - 18 * math.sin(math.pi * x / W); xs = range(0, W + 1, 28); up = [(x, y(x)) for x in xs] + [(W, y(W))]; lo = [(x, b + 24) for x, b in up]
    P = lambda ps: " ".join(f"{a:.1f},{b:.1f}" for a, b in ps)
    o = poly([(a, b + 10) for a, b in up] + [(a, b + 12) for a, b in reversed(lo)], "#000", 'opacity=".55" filter="url(#soft1)"') + poly(up + lo[::-1], c1) + poly([(a, b + 1) for a, b in up] + [(a, b - 13) for a, b in reversed(lo)], c2, 'opacity=".85"')
    o += f'<polyline points="{P([(a, b + 4) for a, b in up])}" fill="none" stroke="#fff" stroke-width="2" opacity=".16"/>'
    return o + "".join(circ(x, y(x) + 19, 2.3, nail, 'stroke="#000" stroke-opacity=".5" stroke-width=".6"') for x in range(gap // 2, W, gap))
def board(fill, over=""):
    """The board itself, under the padded edge."""
    ys = [(x, 48 - 18 * math.sin(math.pi * x / W)) for x in range(0, W + 1, 28)] + [(W, 48)]
    cid = '<clipPath id="bd"><polygon points="' + " ".join(f"{a:.1f},{b:.1f}" for a, b in ys + [(W, CAB), (0, CAB)]) + '"/></clipPath>'
    return cid + '<g clip-path="url(#bd)">' + rect(0, 0, W, CAB, fill) + over + "</g>"
SHADE = '<linearGradient id="bsh" x1="0" y1="0" x2="0" y2="1"><stop offset=".15" stop-opacity=".5"/><stop offset=".4" stop-opacity="0"/><stop offset="1" stop-opacity=".4"/></linearGradient>' + rect(0, 0, W, CAB, "url(#bsh)")
def sheet(era, paper, grid, ink, font, frame):
    """The recorder: a strip of paper (14..186 by 14..92) the pen draws on; the date and the weather below."""
    o = frame + rect(13, 13, 174, 80, "#000", 1, 'opacity=".5"') + rect(14, 14, 172, 78, paper)
    o += "".join(line(14, 14 + i * 13, 186, 14 + i * 13, grid, .6) for i in range(1, 6)) + "".join(line(14 + i * 17.2, 14, 14 + i * 17.2, 92, grid, .6) for i in range(1, 10))
    art(era, "sheet", 200, 168, o + txt(100, 106, "PROCESSOR, LAST HALF MINUTE", 8, ink, font, "middle", 'letter-spacing=".4"'), 2.5)
def scaled(body, k, tx=0, ty=0): return f'<g transform="translate({tx} {ty}) scale({k})">{body}</g>'

def cab1900():
    E, ink, en = 1900, "#2c2418", "url(#enamel)"
    o = board("#6d3a1e", rect(0, 0, W, CAB, "url(#wood)") + rect(0, 0, W, CAB, "#fff", 0, 'filter="url(#grain)" opacity=".65"') + SHADE)
    o += rect(0, 205, W, 3, "url(#brass)") + roll(0, "#3f160e", "#6b2a1a", "url(#brass)")
    for sx, x0 in ((1, 596), (-1, 1700)):   # a line of brass let into the wood, flowing round the instruments
        o += f'<path d="M{x0-590*(sx>0)} 196 H{x0}" stroke="#d7a94c" stroke-width="1.4" opacity=".7"/>'
    art(E, "cabin", W - 12, CAB, o, 1.5, 6); hub(E)
    wheel(E, "#8a4a25", "url(#brass)", "url(#brass)", "#ffd9a0")
    bigdial(E, "big_cpu", "PROCESSOR", "steam pressure, per cent", en, ink, "Elsie", "Elsie", .82); bigdial(E, "big_net", "WIRELESS", "strength of signal", en, ink, "Elsie", "Elsie"); bigclock(E, en, ink, "Elsie", True)
    # the oil in its glass (the level is drawn live: x 58..98, y 24..118)
    g = rect(46, 8, 64, 16, "url(#brass)", 4) + rect(54, 24, 48, 96, "#f7f0dc", 4) + rect(46, 118, 64, 16, "url(#brass)", 4) + "".join(circ(x, y, 2.4, "#5b3a10") for x in (53, 103) for y in (16, 126))
    art(E, "big_ram", 156, 158, rect(48, 14, 64, 124, "#000", 6, 'opacity=".45" filter="url(#soft1)"') + g + rect(44, 138, 68, 16, "url(#brass)", 2) + txt(78, 149.5, "MEMORY", 10.5, ink, "Elsie", "middle"), 2.5)
    art(E, "big_oil", 40, 94, rect(0, 0, 40, 94, "url(#oil)", 2) + rect(0, 0, 40, 3, "#ffe1a0"), 2.5)
    art(E, "big_glint", 156, 158, rect(60, 28, 7, 88, "#fff", 3, 'opacity=".55"') + "".join(line(86 if i % 2 else 80, 30 + i * 11, 98, 30 + i * 11, ink, 1.2) for i in range(9)), 2.5)
    L = f'<path d="M50 112 C32 76 38 40 60 12 H96 C118 40 124 76 106 112z" fill="#ffe9b0" opacity=".34" stroke="#f3d996" stroke-width="2.6"/>'
    art(E, "big_bat", 156, 158, rect(54, 5, 48, 9, "url(#brass)", 3) + L + rect(44, 110, 68, 13, "url(#brass)", 4) + rect(54, 122, 48, 14, "url(#brass)", 3) + rect(40, 138, 76, 16, "url(#brass)", 2) + txt(78, 149.5, "BATTERY", 10.5, ink, "Elsie", "middle"), 2.5)
    s = dash1900(); i = s.index('<path d="M1418'); j = s.index("<circle", i)
    art(E, "big_vol", 140, 158, scaled(s[i:j], 1.9, -2656, -1656 - 0) + rect(34, 138, 72, 16, "url(#brass)", 2) + txt(70, 149.5, "SOUND", 10.5, ink, "Elsie", "middle"), 2.5)
    sheet(E, "#f4e6c2", "#cbb184", "#2c2418", "Elsie", rect(3, 5, 196, 162, "#000", 8, 'opacity=".45" filter="url(#soft1)"') + rect(1, 1, 198, 164, "url(#brass)", 8) + rect(7, 7, 186, 152, "#fbf1d8", 4, f'stroke="{ink}" stroke-opacity=".5"'))
def cab1910():
    E, ink, en, br = 1910, "#1d1a16", "url(#enamel)", "Federo"
    grain = '<filter id="mah" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".006 .22" numOctaves="4" seed="21"/><feColorMatrix values="0 0 0 0 .12  0 0 0 0 .03  0 0 0 0 .02  0 3 0 0 -1.2"/></filter>'
    o = grain + board("#5a1f14", rect(0, 0, W, CAB, "#fff", 0, 'filter="url(#mah)" opacity=".75"') + SHADE) + rect(0, 200, W, 4, "url(#brass)") + rect(0, 208, W, 1.6, "url(#brass)") + roll(0, "#14110f", "#39322c", "url(#brass)", 46)
    art(E, "cabin", W - 12, CAB, o, 1.5, 6); hub(E); wheel(E, "#1b1714", "url(#brass)", "#14110f", "#cbbfae")
    for n, l, sub, r in (("cpu", "PROCESSOR", "PER CENT", .82), ("ram", "MEMORY", "PER CENT", None), ("net", "WIRELESS", "SIGNAL", None), ("bat", "BATTERY", "CHARGE", None)): bigdial(E, f"big_{n}", l, sub, en, ink, br, br, r)
    bigclock(E, en, ink, br, False)
    qx, qy = 70, 104; art(E, "big_vol", 140, 158, f'<path d="M{qx-46} {qy-20} A50 50 0 0 1 {qx+46} {qy-20}" fill="none" stroke="#000" stroke-width="20" opacity=".4" transform="translate(1 4)" filter="url(#soft1)"/><path d="M{qx-47} {qy-17} A50 50 0 0 1 {qx+47} {qy-17}" fill="none" stroke="url(#brass)" stroke-width="17"/>' + "".join(line(*pt(qx, qy, 44, -160 + i * 14), *pt(qx, qy, 55, -160 + i * 14), "#4a3410", 1.8) for i in range(11)) + circ(qx, qy, 13, "url(#brass)", 'stroke="#000" stroke-opacity=".4"') + rect(36, 132, 68, 17, "url(#brass)", 8) + txt(70, 144.5, "VOLUME", 11, ink, br, "middle"), 2.5)
    sheet(E, "#fbf6e6", "#cfc5a6", ink, br, rect(3, 5, 196, 162, "#000", 6, 'opacity=".5" filter="url(#soft1)"') + rect(1, 1, 198, 164, "url(#brass)", 5) + rect(7, 7, 186, 152, "#f5ecd6", 2, 'stroke="#1f4231" stroke-width="1.4"'))
def cab1920():
    E, gold, f, c, ui, br = 1920, "#d9ae5f", "#0b0e10", "#f2e6c8", "Josefin", "Limelight"
    o = board("#0b2a30", rect(0, 0, W, CAB, "url(#lacq)") + "".join(poly([(853, 330), (853 + math.cos(a) * 1400, 330 - math.sin(a) * 1400), (853 + math.cos(a + .022) * 1400, 330 - math.sin(a + .022) * 1400)], gold, 'opacity=".13"') for a in [i * math.pi / 48 for i in range(49)]) + SHADE)
    o += "".join(rect(0, y, W, h, gold) for y, h in ((203, 2.4), (209, 1))) + roll(0, "#0a0d0e", "#2b3335", gold, 60)
    art(E, "cabin", W - 12, CAB, o, 1.5, 6); hub(E); wheel(E, "#15100c", "url(#brass)", "#0d1214", "#b99")
    for n, l, sub, r in (("cpu", "PROCESSOR", "PER CENT", .82), ("ram", "MEMORY", "PER CENT", None), ("net", "WIRELESS", "SIGNAL", None), ("bat", "BATTERY", "CHARGE", None)): bigdial(E, f"big_{n}", l, sub, f, c, ui, br, r)
    bigclock(E, f, gold, br, False)
    art(E, "big_vol", 140, 158, circ(71, 72, 56, "#000", 'opacity=".5" filter="url(#soft1)"') + circ(70, 68, 55, "url(#brass)") + poly([pt(70, 68, 46 if i % 2 else 51, i * 6) for i in range(60)], "url(#bakek)") + circ(70, 68, 34, "none", f'stroke="{gold}" stroke-width="1.2"') + txt(70, 146, "VOLUME", 13, gold, ui, "middle", 'letter-spacing="1.5"'), 2.5)
    sheet(E, "#12191b", "#2f3d3c", gold, ui, stepped(1.5, 1.5, 197, 164, 7, "#0d1214", gold, 1.8))

def lock(era, sc):
    """The lock's picture: the road, and a panel in the middle for the time and the password."""
    x, y, w, h = W / 4 - 215, H / 2 - 160, 430, 300
    ink, paper = {1900: ("#2c2418", "#0f0f12"), 1910: ("#1f4231", "#0f0f12"), 1920: ("#d9ae5f", "#0f0f12")}[era]
    p = rect(x + 4, y + 9, w, h, "#000", 8, 'opacity=".35" filter="url(#soft1)"')
    if era == 1920: p += stepped(x, y, w, h, 11, paper, ink, 2.2) + stepped(x + 7, y + 7, w - 14, h - 14, 11, "none", ink, .7)
    elif era == 1910: p += rect(x, y, w, h, paper, 6, f'stroke="{ink}" stroke-width="3"') + rect(x + 8, y + 8, w - 16, h - 16, "none", 3, 'stroke="#d9b763" stroke-width="1.6"')
    else:
        p += rect(x, y, w, h, paper, 10, f'stroke="{ink}" stroke-width="3"') + rect(x + 8, y + 8, w - 16, h - 16, "none", 6, 'stroke="#b98a3a" stroke-width="1.6"')
        p += "".join(re.sub(r"translate\([^)]*\)", f"translate({a} {b})", m) for m, a, b in zip(re.findall(r'<path transform="translate[^>]*/>', window(1900)), (x, x + w, x, x + w), (y, y, y + h, y + h)))
    art(era, "lock", W, H, sc() + p, 1.5)

def card(era, sc, da): art(era, "card", W, H, sc() + window(era) + da(), .3)
want = [int(a) for a in sys.argv[1:]] or [1900, 1910, 1920]
for e, f, sc, da in ((1900, y1900, scene1900, dash1900), (1910, y1910, scene1910, dash1910), (1920, y1920, scene1920, dash1920)):
    if e in want: f(); sign(e); card(e, sc, da); lock(e, sc); {1900: cab1900, 1910: cab1910, 1920: cab1920}[e]()
with ThreadPoolExecutor(4) as p: list(p.map(run, jobs))
if len(want) == 3:
    with open(f"{OUT}/../era_art.rs", "w") as f:
        f.write("//! Written by look/eras/make.py: the period themes' pictures, and how many pixels they have a unit.\n\npub const ART: &[(&str, f32, &[u8])] = &[\n")
        f.writelines(f'    ("{e}/{n}", {k:.1f}, include_bytes!("era/{e}/{n}.png")),\n' for e, n, k in UNITS)
        if os.path.exists(f"{OUT}/today/card.png"): f.write('    ("today/card", 1.0, include_bytes!("era/today/card.png")),\n')
        f.write("];\n")
print(len(jobs), "pictures")
