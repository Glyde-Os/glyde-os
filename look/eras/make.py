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
    s = dash1900(); i = s.index('<rect x="26.0"'); base = s[:i]
    for x in (12, 610, 1096, W - 12): base = base.replace(screw(x, T + 18, x % 90), "")
    art(E, "dash", W, D, base, 2, 0, T)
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
    art(E, "panel", 300, 300, rect(1.5, 1.5, 297, 297, "#f8edd2", 10, f'stroke="{ink}" stroke-width="3"') + rect(8, 8, 284, 284, "none", 6, 'stroke="#b98a3a" stroke-width="1.6"') + "".join(re.sub(r"translate\([^)]*\)", f"translate({a} {b})", m) for m, a, b in zip(re.findall(r'<path transform="translate[^>]*/>', p), (0, 300, 0, 300), (0, 0, 300, 300))), 2)
    art(E, "panel_s", 80, 80, rect(1, 1, 78, 78, "#f8edd2", 8, f'stroke="{ink}" stroke-width="2"') + rect(4.5, 4.5, 71, 71, "none", 5, 'stroke="#b98a3a" stroke-width="1.2"'))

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
    s = dash1910(); art(E, "dash", W, D, s[:s.index('<rect x="26.0"')], 2, 0, T)
    for n, c in (("on", "#f5ecd6"), ("off", "url(#leather)")): art(E, f"tab_{n}", 80, 40, rect(0, 0, 80, 40, "url(#brass)", 4) + rect(2.5, 2.5, 75, 35, c, 2.5) + (line(8, 34, 72, 34, "#9e2f22", 2) if n == "on" else ""))
    art(E, "drive", 120, 46, rect(0, 0, 120, 46, "url(#brass)", 23) + rect(4, 4, 112, 38, "#f5ecd6", 19, 'stroke="#1d1a16" stroke-opacity=".4"'))
    en, br = "url(#enamel)", "Federo"
    art(E, "cpu", 76, 76, face(38, 37, 36, 0, "CPU", en, ink, "#9e2f22", br, red=.82)); art(E, "ram", 64, 64, face(32, 31, 30, 0, "RAM", en, ink, ink, br)); art(E, "clock", 74, 74, clock(37, 36, 35, en, ink, br, False))
    for n in ("NET", "BAT"): art(E, n.lower(), 64, 64, face(32, 31, 30, 0, n, en, ink, ink, br, a0=-160, a1=-20))
    qx, qy = 43, 50; art(E, "quad", 86, 66, f'<path d="M{qx-26} {qy-8} A34 34 0 0 1 {qx+26} {qy-8}" fill="none" stroke="url(#brass)" stroke-width="9"/>' + "".join(line(*pt(qx, qy, 30, -160 + i * 14), *pt(qx, qy, 35, -160 + i * 14), "#4a3410", 1.2) for i in range(11)) + txt(qx, qy + 14.5, "VOL", 8.5, "#e2c88e", br, "middle"))
    icons(E, "#e2c88e", "#ff9a6a", lambda on: circ(17, 17, 15, "url(#brass)") + circ(17, 17, 12.2, "#5a2a1c" if on else "#17130f"))
    art(E, "panel", 300, 300, rect(1, 1, 298, 298, "#faf4e4", 5, 'stroke="#1f4231" stroke-width="2"') + rect(6, 6, 288, 288, "none", 3, 'stroke="#d9b763" stroke-width="1.6"') + rect(10, 10, 280, 280, "none", 2, 'stroke="#1f4231" stroke-width="1"'), 2)
    art(E, "panel_s", 80, 80, rect(1, 1, 78, 78, "#faf4e4", 4, 'stroke="#1f4231" stroke-width="2"') + rect(4.5, 4.5, 71, 71, "none", 2, 'stroke="#d9b763" stroke-width="1.4"'))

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
    s = dash1920(); art(E, "dash", W, D, s[:s.index("<polygon")], 2, 0, T)
    art(E, "plate", 120, 70, (poly([(12, 4), (108, 4), (108, 11), (119, 11), (119, 61), (108, 61), (108, 68), (12, 68), (12, 61), (1, 61), (1, 11), (12, 11)], "#000", 'opacity=".45"') + poly([(12, 2), (108, 2), (108, 9), (119, 9), (119, 59), (108, 59), (108, 66), (12, 66), (12, 59), (1, 59), (1, 9), (12, 9)], "#0d1214", f'stroke="{gold}" stroke-width="1.8"')))
    for n, c, k in (("on", "url(#bakeon)", gold), ("off", "url(#bake)", "#4a4034")): art(E, f"tab_{n}", 80, 38, rect(.5, .5, 79, 37, c, 3, f'stroke="{k}"'))
    art(E, "drive", 120, 40, rect(.5, .5, 119, 39, "url(#lit)", 2, f'stroke="{gold}" stroke-width="1"'))
    f, c, bz, ui = "#0b0e10", "#f2e6c8", "url(#nickel)", "Josefin"
    for n, a in (("CPU", {"red": .82}), ("RAM", {})): art(E, n.lower(), 64, 64, face(32, 31, 30, 0, n, f, c, "#ff7a3c", ui, bz, **a))
    for n in ("NET", "BAT"): art(E, n.lower(), 54, 54, face(27, 26, 25, 0, n, f, c, "#ff7a3c", ui, bz, a0=-160, a1=-20))
    art(E, "drum", 20, 36, rect(1, 1, 18, 34, "url(#drum)", 1.5, f'stroke="{gold}" stroke-width=".7"'))
    art(E, "knob", 52, 60, circ(26, 25, 23, bz) + poly([pt(26, 25, 19 if i % 2 else 21.5, i * 9) for i in range(40)], "url(#bakek)") + txt(26, 58, "VOL", 9, gold, ui, "middle"))
    icons(E, gold, "#ff8a4c", lambda on: rect(3, 3, 28, 28, "#26150d", 3, f'stroke="{gold}" stroke-width="1"') if on else "")
    art(E, "panel", 300, 300, stepped(1.5, 1.5, 297, 297, 11, "#0e1518", gold, 2.2) + stepped(8, 8, 284, 284, 11, "none", gold, .7), 2)
    art(E, "panel_s", 80, 80, stepped(1, 1, 78, 78, 5, "#0e1518", gold, 1.8))

def lock(era, sc):
    """The lock's picture: the road, and a panel in the middle for the time and the password."""
    x, y, w, h = W / 2 - 215, H / 2 - 160, 430, 300
    ink, paper = {1900: ("#2c2418", "#f8edd2"), 1910: ("#1f4231", "#faf4e4"), 1920: ("#d9ae5f", "#0e1518")}[era]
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
    if e in want: f(); card(e, sc, da); lock(e, sc)
with ThreadPoolExecutor(4) as p: list(p.map(run, jobs))
if len(want) == 3:
    with open(f"{OUT}/../era_art.rs", "w") as f:
        f.write("//! Written by look/eras/make.py: the period themes' pictures, and how many pixels they have a unit.\n\npub const ART: &[(&str, f32, &[u8])] = &[\n")
        f.writelines(f'    ("{e}/{n}", {k:.1f}, include_bytes!("era/{e}/{n}.png")),\n' for e, n, k in UNITS)
        if os.path.exists(f"{OUT}/today/card.png"): f.write('    ("today/card", 1.0, include_bytes!("era/today/card.png")),\n')
        f.write("];\n")
print(len(jobs), "pictures")
