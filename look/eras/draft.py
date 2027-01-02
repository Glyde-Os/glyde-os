#!/usr/bin/env python3
"""Draft pictures of the period themes: a whole Glyde desktop each, 1707x960 (shown at 1.5x)."""
import math, random, sys
W, H, D = 1707, 960, 84          # the screen, and the dash's height
T = H - D                        # the dash's top
pt = lambda cx, cy, r, a: (cx + r * math.cos(math.radians(a)), cy + r * math.sin(math.radians(a)))
def txt(x, y, s, size, fill, font, anchor="start", extra=""):
    return f'<text x="{x:.1f}" y="{y:.1f}" font-size="{size}" fill="{fill}" font-family="{font}" text-anchor="{anchor}" {extra}>{s}</text>'
def poly(p, fill, extra=""):
    return f'<polygon points="{" ".join(f"{x:.1f},{y:.1f}" for x, y in p)}" fill="{fill}" {extra}/>'
def line(x1, y1, x2, y2, c, w, extra=""):
    return f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" stroke="{c}" stroke-width="{w}" {extra}/>'
def rect(x, y, w, h, fill, r=0, extra=""):
    return f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="{r}" fill="{fill}" {extra}/>'
def circ(x, y, r, fill, extra=""):
    return f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r:.1f}" fill="{fill}" {extra}/>'
def grad(id, stops, x2=0, y2=1):
    return f'<linearGradient id="{id}" x1="0" y1="0" x2="{x2}" y2="{y2}">' + "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops) + "</linearGradient>"
def rad(id, stops, cx=.5, cy=.5, r=.5):
    return f'<radialGradient id="{id}" cx="{cx}" cy="{cy}" r="{r}">' + "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops) + "</radialGradient>"

# ---- the road: a centre and a half-width for every y below the horizon
class Road:
    def __init__(s, hz, vx, bend, near): s.hz, s.vx, s.bend, s.near = hz, vx, bend, near
    def at(s, y, k=0.0):
        t = (y - s.hz) / (H - s.hz)
        c = s.vx + s.bend * math.sin(t ** .55 * math.pi) * (1 - t) - 60 * t
        return c + k * (3 + s.near * t ** 1.15)
    def strip(s, k0, k1, fill, extra="", y0=None, y1=H):
        ys = [(y0 or s.hz) + (y1 - (y0 or s.hz)) * i / 60 for i in range(61)]
        return poly([(s.at(y, k0), y) for y in ys] + [(s.at(y, k1), y) for y in reversed(ys)], fill, extra)

def hills(base, amp, seed, fill, extra="", step=14):
    r = random.Random(seed); ph = [r.random() * 6.28 for _ in range(4)]
    f = lambda x: base - amp * (.55 * math.sin(x / 310 + ph[0]) + .3 * math.sin(x / 140 + ph[1]) + .15 * math.sin(x / 63 + ph[2]))
    return poly([(x, f(x)) for x in range(-20, W + 40, step)] + [(W + 40, H), (-20, H)], fill, extra), f

# ---- 1900: an Art Nouveau lithograph, flat colours inside dark flowing outlines
def scene1900():
    ink = "#2c2418"; o = []; rd = Road(452, 900, 330, 520)
    o.append(rect(0, 0, W, H, "url(#sky)"))
    cx, cy = 1010, 372
    for r, c in ((330, "#f3d9a0"), (262, "#f6cf86"), (196, "#f5bd66")): o.append(circ(cx, cy, r, c, 'opacity=".75"'))
    o.append(circ(cx, cy, 128, "#ee9a4a", f'stroke="{ink}" stroke-width="3"'))
    # whiplash clouds
    def cloud(x, y, s, f):
        p = f'M{x} {y} c{40*s} {-8*s} {46*s} {-52*s} {92*s} {-46*s} c{16*s} {-44*s} {84*s} {-48*s} {102*s} {-6*s} c{50*s} {-18*s} {88*s} {10*s} {80*s} {36*s} c{44*s} {-4*s} {70*s} {10*s} {96*s} {20*s} z'
        return f'<path d="{p}" fill="{f}" stroke="{ink}" stroke-width="2.4"/><path d="M{x+70*s} {y-14*s} c{20*s} {-34*s} {60*s} {-28*s} {58*s} {-2*s} c{-2*s} {14*s} {-24*s} {12*s} {-22*s} {-2*s}" fill="none" stroke="{ink}" stroke-width="2"/>'
    o += [cloud(120, 236, 1.15, "#fbeecb"), cloud(1230, 190, 1.0, "#fbeecb"), cloud(560, 160, .7, "#f9e6ba"), cloud(1440, 330, .62, "#f9e6ba")]
    for base, amp, seed, c in ((430, 46, 3, "#9aa884"), (452, 30, 8, "#7f9468"), (476, 18, 5, "#a3a257")):
        o.append(hills(base, amp, seed, c, f'stroke="{ink}" stroke-width="2.6"')[0])
    o.append(poly([(0, 520), (W, 500), (W, H), (0, H)], "#8a9350"))
    # fields in long curves
    for i in range(9):
        y = 520 + i * i * 5.4
        o.append(f'<path d="M0 {y+26} C300 {y-12} 520 {y+30} {rd.at(min(y+20,H),-1.1):.0f} {y+12}" fill="none" stroke="#5d6a34" stroke-width="{1.2+i*.35}"/><path d="M{W} {y+6} C1500 {y-18} 1300 {y+26} {rd.at(min(y+20,H),1.1):.0f} {y+12}" fill="none" stroke="#5d6a34" stroke-width="{1.2+i*.35}"/>')
    o.append(rd.strip(-1.06, 1.06, ink)); o.append(rd.strip(-1, 1, "#dcbb84"))
    for k in (-.5, .5): o.append(rd.strip(k - .13, k + .13, "#a97f4d"))
    o.append(rd.strip(-.17, .17, "#95994f"))
    # poplars along the road
    def poplar(y, k, h):
        x = rd.at(y, k); w = h * .13
        return (f'<path d="M{x:.0f} {y} C{x-w*1.5:.0f} {y-h*.35:.0f} {x-w*.9:.0f} {y-h*.8:.0f} {x:.0f} {y-h:.0f} C{x+w*.9:.0f} {y-h*.8:.0f} {x+w*1.5:.0f} {y-h*.35:.0f} {x:.0f} {y}z" fill="#4c6240" stroke="{ink}" stroke-width="{max(1.4,h/110):.1f}"/>'
                f'<path d="M{x:.0f} {y-h*.12:.0f} C{x-w*.5:.0f} {y-h*.4:.0f} {x+w*.5:.0f} {y-h*.6:.0f} {x:.0f} {y-h*.88:.0f}" fill="none" stroke="#2f4029" stroke-width="{max(1,h/150):.1f}"/>')
    for y, k, h in ((470, -3.2, 62), (474, 3.0, 66), (492, -2.2, 104), (500, 2.2, 112), (530, -1.75, 180), (545, 1.8, 196), (610, -1.5, 330), (640, 1.55, 372)): o.append(poplar(y, k, h))
    # the motor carriage ahead, from behind: two wheels, a seat, two people in hats, oil lamps
    x, y, s = rd.at(640, .02), 640, 1.0
    g = [f'<g transform="translate({x:.0f} {y}) scale({s})" stroke="{ink}" stroke-linecap="round">']
    for sx in (-1, 1):
        g.append(f'<ellipse cx="{46*sx}" cy="-38" rx="7" ry="38" fill="#b5462c" stroke-width="3.4"/><ellipse cx="{46*sx}" cy="-38" rx="2.4" ry="8" fill="#e7b84c" stroke-width="1.6"/>')
    g += ['<path d="M-44 -38 H44" stroke-width="5"/>', '<path d="M-36 -46 C-44 -66 -42 -84 -36 -92 H36 C42 -84 44 -66 36 -46z" fill="#7c2d20" stroke-width="3"/>',
          '<path d="M-28 -54 C-32 -68 -32 -78 -28 -84 H28 C32 -78 32 -68 28 -54z" fill="#a4452f" stroke-width="1.8"/>',
          '<path d="M-31 -92 C-32 -116 -24 -124 -16 -124 C-6 -124 -2 -114 -3 -92z" fill="#35403f" stroke-width="2.4"/>', '<circle cx="-16" cy="-134" r="9" fill="#e8c29a" stroke-width="2.2"/>',
          '<path d="M-28 -139 H-4 M-24 -139 C-24 -152 -8 -152 -8 -139z" fill="#231c16" stroke-width="3"/>',
          '<path d="M4 -92 C2 -114 8 -122 16 -122 C26 -122 32 -114 31 -92z" fill="#efe0bd" stroke-width="2.4"/>', '<circle cx="17" cy="-131" r="8.5" fill="#e8c29a" stroke-width="2.2"/>',
          '<path d="M-1 -136 C8 -146 28 -146 36 -136 C26 -131 8 -131 -1 -136z" fill="#d98e4d" stroke-width="2.2"/><path d="M24 -134 C40 -126 44 -112 58 -112" fill="none" stroke="#f7ecd0" stroke-width="5"/>']
    for sx in (-1, 1): g.append(f'<rect x="{57*sx-5}" y="-86" width="10" height="15" rx="2" fill="#ffd56b" stroke-width="2.2"/>')
    o.append("".join(g) + "</g>")
    # grasses in the corners, like the frame of a poster
    for sx, x0 in ((1, 0), (-1, W)):
        for i in range(13):
            a = x0 + sx * (6 + i * 19); h = 190 - i * 10 + (i % 3) * 22
            o.append(f'<path d="M{a} {T+10} C{a+sx*6} {T-h*.5:.0f} {a+sx*(30+i*3)} {T-h*.8:.0f} {a+sx*(62+i*4)} {T-h:.0f}" fill="none" stroke="{ink}" stroke-width="3"/>')
            if i % 2 == 0: o.append(circ(a + sx * (62 + i * 4), T - h, 8, "#c8553a", f'stroke="{ink}" stroke-width="2.4"') + circ(a + sx * (62 + i * 4), T - h, 2.8, "#f2c65c"))
    return "".join(o)

# ---- 1910: a hand-coloured postcard, soft morning light, printed dots
def scene1910():
    o = []; rd = Road(440, 1120, -150, 560); R = random.Random(4)
    o.append(rect(0, 0, W, H, "url(#sky)"))
    for i in range(16):
        x, y = R.uniform(0, W), R.uniform(60, 300); o.append(f'<ellipse cx="{x:.0f}" cy="{y:.0f}" rx="{R.uniform(90,240):.0f}" ry="{R.uniform(10,30):.0f}" fill="#fff6e6" opacity="{R.uniform(.25,.6):.2f}" filter="url(#soft)"/>')
    for base, amp, seed, c in ((416, 34, 2, "#a9bcc4"), (434, 24, 11, "#8fa9a6"), (456, 14, 7, "#86a077")): o.append(hills(base, amp, seed, c, 'filter="url(#soft1)"')[0])
    o.append(poly([(0, 470), (W, 466), (W, H), (0, H)], "url(#field)"))
    for i in range(10):
        y = 486 + i * i * 4.6; o.append(line(0, y + 14, rd.at(min(y, H), -1.2), y, "#c9c07a" if i % 2 else "#6f8a52", 4 + i * 2.2, 'opacity=".35"') + line(W, y + 10, rd.at(min(y, H), 1.2), y, "#c9c07a" if i % 2 else "#6f8a52", 4 + i * 2.2, 'opacity=".35"'))
    # a farm
    for x, y, s in ((300, 486, 1.0), (840, 478, .62)):
        o.append(f'<g transform="translate({x} {y}) scale({s})"><polygon points="0,0 0,-40 34,-66 68,-40 68,0" fill="#a3493a"/><polygon points="68,0 68,-40 150,-40 150,0" fill="#8a3b30"/><polygon points="34,-66 118,-66 152,-40 68,-40" fill="#5b4a44"/><rect x="24" y="-26" width="20" height="26" fill="#efe3cb"/></g>')
    o.append(rd.strip(-1.18, 1.18, "#9a9468")); o.append(rd.strip(-1, 1, "url(#gravel)"))
    for k in (-.46, .46): o.append(rd.strip(k - .09, k + .09, "#b09b7a", 'opacity=".8"'))
    for _ in range(420):
        y = 445 + (H - 445) * R.random() ** .6; s = (y - 440) / 520; o.append(circ(rd.at(y, R.uniform(-.97, .97)), y, .6 + 2.2 * s, R.choice(("#8d7d63", "#e9dcc0", "#a08f72")), 'opacity=".7"'))
    # telegraph poles on the right, wires between
    tops = []
    for y, h in ((452, 34), (462, 52), (478, 84), (506, 138), (560, 236), (676, 440)):
        x = rd.at(y, 1.75); w = h / 46; o.append(poly([(x - w / 2, y), (x + w / 2, y), (x + w / 3, y - h), (x - w / 3, y - h)], "#4f3e30"))
        for j in (0.04, .12): o.append(line(x - h * .13, y - h * (1 - j), x + h * .13, y - h * (1 - j), "#4f3e30", w * .7) + "".join(circ(x + h * q, y - h * (1 - j) - w * .6, w * .42, "#d8ede6") for q in (-.12, -.05, .05, .12)))
        tops.append((x, y - h * .97, h))
    for (x1, y1, h1), (x2, y2, h2) in zip(tops, tops[1:]):
        for q in (-.12, -.05, .05, .12): o.append(f'<path d="M{x1+h1*q:.0f} {y1:.0f} Q{(x1+x2)/2+h1*q:.0f} {(y1+y2)/2+h2*.16:.0f} {x2+h2*q:.0f} {y2:.0f}" fill="none" stroke="#4f463e" stroke-width="{h2/300+.5:.1f}" opacity=".8"/>')
    x, y, h = tops[-1]
    for q in (-.12, -.05, .05, .12): o.append(f'<path d="M{x+h*q:.0f} {y:.0f} Q{W-40} {y-60:.0f} {W+60} {y-190:.0f}" fill="none" stroke="#4f463e" stroke-width="1.9" opacity=".8"/>')
    # round trees on the left
    for y, k, h in ((462, -2.6, 46), (476, -2.3, 72), (500, -2.0, 118), (548, -1.8, 200), (650, -1.62, 360)):
        x = rd.at(y, k); o.append(rect(x - h * .03, y - h * .45, h * .06, h * .45, "#5a4433"))
        for _ in range(46):
            a, q = R.uniform(0, 6.28), R.random() ** .5; c = R.choice(("#6f8f4e", "#5f7f45", "#86a35c", "#50703d", "#9db56d"))
            o.append(circ(x + math.cos(a) * q * h * .27, y - h * .7 + math.sin(a) * q * h * .29, h * R.uniform(.05, .1), c, 'opacity=".9"'))
    # the touring car ahead, hood folded, brass lamps
    x, y = rd.at(650, .05), 650
    o.append(f'''<g transform="translate({x:.0f} {y}) scale(1.06)"><ellipse cx="0" cy="2" rx="84" ry="9" fill="#5d4f3b" opacity=".5"/>
<rect x="-72" y="-58" width="13" height="58" rx="6" fill="#26221f"/><rect x="59" y="-58" width="13" height="58" rx="6" fill="#26221f"/><rect x="-60" y="-26" width="120" height="7" fill="#1d1a18"/>
<path d="M-78 -52 C-76 -70 -58 -72 -52 -62 M78 -52 C76 -70 58 -72 52 -62" fill="none" stroke="#14211a" stroke-width="6"/>
<path d="M-50 -24 L-54 -92 H54 L50 -24z" fill="#1f4231"/><path d="M-44 -32 L-47 -84 H47 L44 -32z" fill="none" stroke="#d9b763" stroke-width="1.6"/>
<path d="M-58 -90 C-60 -108 -30 -112 0 -112 C30 -112 60 -108 58 -90z" fill="#2b2620"/><path d="M-56 -98 H56 M-52 -104 H52" stroke="#4a4238" stroke-width="2"/>
<circle cx="-24" cy="-124" r="10" fill="#e3bd98"/><path d="M-36 -126 C-36 -142 -12 -142 -12 -126z" fill="#6f6250"/><circle cx="22" cy="-123" r="9.5" fill="#e3bd98"/><path d="M8 -126 C10 -142 34 -142 36 -126 C26 -122 18 -122 8 -126z" fill="#f2e8d4"/><path d="M28 -118 C40 -112 46 -104 60 -108" fill="none" stroke="#f7efdc" stroke-width="5"/>
<rect x="-22" y="-60" width="44" height="17" fill="#f3ecd9" stroke="#2b2620"/><text x="0" y="-47" font-size="13" text-anchor="middle" font-family="Federo" fill="#2b2620">1910</text>
<circle cx="-38" cy="-50" r="6" fill="#c8402c" stroke="#d9b763" stroke-width="2.4"/><circle cx="46" cy="-30" r="0" fill="none"/></g>''')
    o.append(rect(0, 0, W, H, "url(#dots)", 0, 'opacity=".16"')); o.append(rect(0, 0, W, H, "#e8c98e", 0, 'opacity=".10"'))
    return "".join(o)

# ---- 1920: an Art Deco poster at night: rays, a stepped skyline, electric light
def scene1920():
    o = []; gold = "#d9ae5f"; rd = Road(470, 854, 0, 600); R = random.Random(9)
    rd.at = lambda y, k=0.0: 854 + k * (4 + 600 * ((y - 470) / (H - 470)) ** 1.1)
    o.append(rect(0, 0, W, H, "url(#sky)"))
    for i in range(-18, 18):
        a = i * 5; o.append(poly([(854, 480), pt(854, 480, 1300, -90 + a), pt(854, 480, 1300, -90 + a + 2.5)], gold, f'opacity="{.17-abs(i)*.006:.3f}"'))
    for r in (150, 210, 290): o.append(circ(854, 452, r, "none", f'stroke="{gold}" stroke-width="2" opacity=".55"'))
    o.append(circ(854, 452, 112, "#f0d596"))
    # the skyline: back row, front row, stepped towers with lit windows
    def tower(x, w, h, c, steps, spire, lit):
        g = []; y = 474
        for s in range(steps):
            ww = w * (1 - s * .24); hh = h * (1 if s == 0 else .0) ; top = y - h * (.62 + .38 * (s + 1) / steps)
            g.append(rect(x - ww / 2, top, ww, y - top, c))
            for j in range(int(ww // 14) + 1): g.append(line(x - ww / 2 + j * 14 + 2, top + 3, x - ww / 2 + j * 14 + 2, y, gold, .8, 'opacity=".22"'))
            g.append(line(x - ww / 2, top, x + ww / 2, top, gold, 2))
        if spire: g.append(poly([(x - 5, y - h), (x + 5, y - h), (x, y - h - spire)], gold))
        for _ in range(lit): g.append(rect(x - w * .28 + R.random() * w * .5, y - R.uniform(.06, .88) * h, 4, 7, "#f7d98c", 0, 'opacity=".9"'))
        return "".join(g)
    for x, w, h in ((60, 110, 190), (210, 90, 250), (345, 120, 180), (480, 84, 290), (600, 100, 200), (1120, 96, 230), (1240, 110, 300), (1380, 90, 210), (1510, 120, 270), (1650, 110, 190)): o.append(tower(x, w, h, "#1d3540", 3, 0, 16))
    for x, w, h, s in ((130, 120, 270, 40), (420, 130, 330, 70), (660, 90, 180, 0), (1050, 92, 170, 0), (1320, 140, 360, 80), (1590, 130, 250, 40)): o.append(tower(x, w, h, "#10222b", 4, s, 26))
    o.append(rect(0, 470, W, H, "#0d1b21"))
    for i in range(7): o.append(line(0, 474 + i * i * 9, W, 474 + i * i * 9, gold, 1, 'opacity=".16"'))
    o.append(rd.strip(-1.1, 1.1, gold)); o.append(rd.strip(-1.07, 1.07, "#0a1115")); o.append(rd.strip(-1, 1, "#22313a"))
    for k in (-.93, .93): o.append(rd.strip(k - .012, k + .012, gold))
    ys = [474 + 486 * (i / 13) ** 2.1 for i in range(14)]
    for a, b in zip(ys[1::2], ys[2::2]): o.append(rd.strip(-.022, .022, "#f3e4bd", "", a, b))
    # lamps: fluted posts with a globe
    for y in (488, 506, 540, 606, 742):
        for sx in (-1, 1):
            x = rd.at(y, 1.24 * sx); h = (y - 462) * 1.5
            o.append(circ(x, y - h, h * .42, "url(#glow)") + rect(x - h * .014, y - h, h * .028, h, gold) + poly([(x - h * .05, y), (x + h * .05, y), (x + h * .02, y - h * .1), (x - h * .02, y - h * .1)], gold) + circ(x, y - h, h * .066, "#fff3cf") + line(x - h * .07, y - h * .92, x + h * .07, y - h * .92, gold, h * .02))
    # the coupe ahead
    x, y = 854 + 0.36 * 250, 668
    o.append(f'''<g transform="translate({x:.0f} {y}) scale(1.08)"><ellipse cx="0" cy="2" rx="92" ry="9" fill="#050a0c"/><rect x="-74" y="-40" width="19" height="42" rx="5" fill="#080c0e"/><rect x="55" y="-40" width="19" height="42" rx="5" fill="#080c0e"/>
<path d="M-82 -20 C-84 -52 -64 -58 -50 -52 V-16 H50 V-52 C64 -58 84 -52 82 -20 C76 -38 62 -42 52 -36 H-52 C-62 -42 -76 -38 -82 -20z" fill="#0f5a5c"/><path d="M-50 -14 L-53 -84 V-146 C-53 -152 -48 -154 0 -155 C48 -154 53 -152 53 -146 V-84 L50 -14z" fill="#13777a"/><path d="M-57 -146 C-57 -158 -40 -160 0 -161 C40 -160 57 -158 57 -146z" fill="#0b1114"/>
<rect x="-53" y="-87" width="106" height="4" fill="{gold}"/><rect x="-31" y="-136" width="62" height="38" rx="3" fill="#0b1a20" stroke="{gold}" stroke-width="2.2"/><path d="M-20 -104 C-20 -124 -4 -124 -5 -104z M6 -104 C5 -122 20 -122 20 -104z" fill="#26404a"/>
<circle cx="0" cy="-50" r="29" fill="#0b1114" stroke="{gold}" stroke-width="2.4"/><circle cx="0" cy="-50" r="18" fill="#b98c45"/><circle cx="0" cy="-50" r="6" fill="#0b1114"/><g stroke="#0b1114" stroke-width="1.6"><path d="M0 -67 V-33 M-17 -50 H17 M-12 -62 L12 -38 M12 -62 L-12 -38"/></g>
<rect x="-84" y="-12" width="168" height="4" rx="2" fill="#cdd6d8"/><rect x="-84" y="-5" width="168" height="4" rx="2" fill="#aab5b7"/><circle cx="-62" cy="-34" r="16" fill="#ff5436" opacity=".28"/><circle cx="-62" cy="-34" r="5" fill="#ff5a3c" stroke="{gold}" stroke-width="1.4"/></g>''')
    return "".join(o)

# ---- an instrument: a bezel, a face, ticks, a needle
def dial(x, y, r, v, label, face, ink, hand, font, bezel="url(#brass)", a0=-225, a1=45, nums=None, red=None):
    o = [circ(x, y + 1.5, r + 1, "#000", 'opacity=".45"'), circ(x, y, r, bezel), circ(x, y, r - 1, "none", 'stroke="#000" stroke-opacity=".35"'), circ(x, y, r * .86, face)]
    if red:
        x1, y1 = pt(x, y, r * .72, a0 + (a1 - a0) * red); x2, y2 = pt(x, y, r * .72, a1)
        o.append(f'<path d="M{x1:.1f} {y1:.1f} A{r*.72:.1f} {r*.72:.1f} 0 0 1 {x2:.1f} {y2:.1f}" fill="none" stroke="#b8321f" stroke-width="{r*.09:.1f}"/>')
    for i in range(21):
        a = a0 + (a1 - a0) * i / 20; big = i % 4 == 0
        (xa, ya), (xb, yb) = pt(x, y, r * .78, a), pt(x, y, r * (.62 if big else .7), a); o.append(line(xa, ya, xb, yb, ink, 1.5 if big else .7))
    o.append(txt(x, y + r * .62, label, r * .27, ink, font, "middle"))
    a = a0 + (a1 - a0) * v; tip, l, q, b = pt(x, y, r * .7, a), pt(x, y, r * .07, a + 90), pt(x, y, r * .07, a - 90), pt(x, y, r * .2, a + 180)
    o += [poly([tip, l, b, q], hand), circ(x, y, r * .1, "url(#brass)", 'stroke="#000" stroke-opacity=".4" stroke-width=".6"'), f'<ellipse cx="{x-r*.2:.1f}" cy="{y-r*.42:.1f}" rx="{r*.46:.1f}" ry="{r*.24:.1f}" fill="#fff" opacity=".16"/>']
    return "".join(o)
def clockface(x, y, r, face, ink, font, roman, bezel="url(#brass)", hand=None):
    o = [circ(x, y + 1.5, r + 1, "#000", 'opacity=".45"'), circ(x, y, r, bezel), circ(x, y, r - 1, "none", 'stroke="#000" stroke-opacity=".35"'), circ(x, y, r * .86, face)]
    R_ = "XII I II III IV V VI VII VIII IX X XI".split()
    for i in range(12):
        px, py = pt(x, y, r * .66, i * 30 - 90)
        o.append(f'<g transform="translate({px:.1f} {py:.1f}) rotate({i*30 if roman else 0})">' + txt(0, r * .1, R_[i] if roman else str(i or 12), r * (.25 if roman else .27), ink, font, "middle") + "</g>")
    for i in range(60): o.append(line(*pt(x, y, r * .84, i * 6), *pt(x, y, r * .8, i * 6), ink, .6))
    for a, l, w in ((17.7 * 30 - 90, .42, .06), (42 * 6 - 90, .64, .045)): o.append(poly([pt(x, y, r * l, a), pt(x, y, r * w, a + 90), pt(x, y, r * .14, a + 180), pt(x, y, r * w, a - 90)], hand or ink))
    return "".join(o + [circ(x, y, r * .07, hand or ink)])
def icon(kind, x, y, c, s=1.0):
    d = {"files": "M-9 -6 H-3 L-1 -4 H9 V7 H-9z M-9 -1 H9", "browser": "M0 -9 A9 9 0 1 0 .01 -9z M-9 0 H9 M0 -9 C-6 -4 -6 4 0 9 C6 4 6 -4 0 -9", "music": "M-4 6 V-7 L7 -9 V4 M-4 6 A3 2.4 0 1 1 -4.1 5.4z M7 4 A3 2.4 0 1 1 6.9 3.4z",
         "power": "M-5 -5 A8 8 0 1 0 5 -5 M0 -9 V0", "set": "M-9 -5 H9 M-9 0 H9 M-9 5 H9 M3 -7 V-3 M-4 -2 V2 M1 3 V7", "chat": "M-9 -6 H9 V4 H-1 L-5 8 V4 H-9z", "grid": "M-8 -8 h4 v4 h-4z M-2 -8 h4 v4 h-4z M4 -8 h4 v4 h-4z M-8 -2 h4 v4 h-4z M-2 -2 h4 v4 h-4z M4 -2 h4 v4 h-4z M-8 4 h4 v4 h-4z M-2 4 h4 v4 h-4z M4 4 h4 v4 h-4z"}[kind]
    return f'<path transform="translate({x} {y}) scale({s})" d="{d}" fill="none" stroke="{c}" stroke-width="1.6" stroke-linejoin="round"/>'
APPS = (("files", "Files"), ("browser", "Browser"), ("music", "Music"))
def screw(x, y, a=30): return circ(x, y, 3.6, "url(#brass)", 'stroke="#000" stroke-opacity=".5" stroke-width=".7"') + line(*pt(x, y, 2.6, a), *pt(x, y, 2.6, a + 180), "#3a2a10", 1)

def dash1900():
    ui, br = "Elsie", "ElsieSwash"; ink = "#2c2418"; y = T + D / 2; o = []
    o += [rect(0, T, W, D, "#6d3a1e"), rect(0, T, W, D, "url(#wood)"), rect(0, T, W, D, "#fff", 0, 'filter="url(#grain)" opacity=".5"'), rect(0, T, W, D, "url(#varnish)")]
    o += [rect(0, T, W, 7, "url(#brass)"), line(0, T + 7.5, W, T + 7.5, "#1d0e05", 1.5), line(14, H - 7, W - 14, H - 7, "#d7a94c", 1.2, 'opacity=".75"')]
    for x in (12, 610, 1096, W - 12): o.append(screw(x, T + 18, x % 90))
    x = 26
    for i, (k, n) in enumerate(APPS):
        w = 118; on = i == 0
        o.append(rect(x, y - 19, w, 42, "#000", 21, 'opacity=".4"') + rect(x, y - 21, w, 42, "url(#brass)", 21) + rect(x + 3, y - 18, w - 6, 36, "#fbf1d8" if on else "#e6d3a8", 18, f'stroke="{ink}" stroke-opacity=".55"') + icon(k, x + 25, y, "#8c2f1b" if on else ink, .95) + txt(x + 42, y + 5.5, n, 17, "#8c2f1b" if on else ink, br if on else ui))
        x += w + 10
    o.append(txt(x + 12, y + 9, "+", 26, "#efc873", ui))
    dx, dw = 634, 438   # the drive line: a telegram form under a brass frame
    o += [rect(dx - 5, y - 23, dw + 10, 48, "#000", 6, 'opacity=".4"'), rect(dx - 5, y - 25, dw + 10, 48, "url(#brass)", 6), rect(dx, y - 20, dw, 38, "#f6e9c9", 3), txt(dx + 16, y + 6, "Where to?", 20, ink, br), txt(dx + 122, y + 5, "start an app, find a file", 15.5, "#7b6747", ui), txt(dx + dw - 14, y + 5, "Super + Space", 13, "#8c2f1b", ui, "end")]
    for i in range(3): o.append(line(dx + 8, y - 12 + i * 12, dx + dw - 8, y - 12 + i * 12, "#b59a66", .5, 'opacity=".5"'))
    r = 33
    o.append(dial(1148, y + 2, r, .28, "CPU", "url(#enamel)", ink, "#1d3f78", ui, red=.82))
    # memory: an oiler's sight glass
    gx = 1204; o += [rect(gx, y - 30, 24, 8, "url(#brass)", 2), rect(gx + 3, y - 22, 18, 42, "#f7f0dc", 3), rect(gx + 4, y + 1, 16, 18, "url(#oil)", 2), line(gx + 4, y + 1, gx + 20, y + 1, "#ffe1a0", 1.4), rect(gx + 5, y - 21, 3.5, 40, "#fff", 2, 'opacity=".55"'), rect(gx, y + 20, 24, 8, "url(#brass)", 2)]
    for i in range(4): o.append(line(gx + 15, y - 15 + i * 9, gx + 20, y - 15 + i * 9, ink, .8))
    o.append(txt(gx + 34, y - 4, "RAM", 14, "#f3d996", ui) + txt(gx + 34, y + 14, "3.1 GB", 13, "#d9b273", ui))
    # battery: an oil lamp whose flame is the charge
    lx = 1322; o += [circ(lx, y - 8, 26, "url(#glow)"), f'<path d="M{lx-11} {y+16} C{lx-17} {y} {lx-15} {y-18} {lx-8} {y-29} H{lx+8} C{lx+15} {y-18} {lx+17} {y} {lx+11} {y+16}z" fill="#ffe9b0" opacity=".42" stroke="#f3d996" stroke-width="1.4"/>', f'<path d="M{lx} {y-22} C{lx+10} {y-6} {lx+8} {y+8} {lx} {y+9} C{lx-8} {y+8} {lx-10} {y-6} {lx} {y-22}z" fill="#ffb638"/><path d="M{lx} {y-10} C{lx+5} {y-2} {lx+4} {y+7} {lx} {y+8} C{lx-4} {y+7} {lx-5} {y-2} {lx} {y-10}z" fill="#fff3c4"/>', rect(lx - 15, y + 14, 30, 7, "url(#brass)", 2), rect(lx - 11, y + 21, 22, 7, "url(#brass)", 3), txt(lx + 22, y - 4, "Battery", 14, "#f3d996", ui), txt(lx + 22, y + 14, "86", 13, "#d9b273", ui)]
    # sound: the horn
    hx = 1418; o.append(f'<path d="M{hx} {y+2} C{hx+14} {y+2} {hx+18} {y-4} {hx+30} {y-20} L{hx+40} {y+18} C{hx+24} {y+12} {hx+14} {y+9} {hx} {y+9}z" fill="url(#brass)" stroke="#4a2e0c" stroke-width="1"/><ellipse cx="{hx+35}" cy="{y-1}" rx="5" ry="20" transform="rotate(-14 {hx+35} {y-1})" fill="#5b3512"/><ellipse cx="{hx-7}" cy="{y+5}" rx="11" ry="9" fill="#2a1712"/>')
    o.append(clockface(1514, y + 2, 35, "url(#enamel)", ink, ui, True, hand="#1d2f55"))
    for i, k in enumerate(("chat", "set", "grid", "power")): x = 1574 + i * 34; o.append(circ(x, y + 2, 14.5, "url(#brass)", 'stroke="#2d1a06" stroke-width="1"') + icon(k, x, y + 2, "#3a2208", .8))
    return "".join(o)

def dash1910():
    ui, br = "Goudy", "Federo"; ink = "#1d1a16"; y = T + D / 2; o = []
    o += [rect(0, T, W, D, "url(#lacq)"), rect(0, T, W, 5, "url(#brass)"), rect(0, H - 5, W, 5, "url(#brass)"), rect(8, T + 11, W - 16, D - 22, "none", 4, 'stroke="#d9b763" stroke-width="1.1" opacity=".8"'), rect(11, T + 14, W - 22, D - 28, "none", 3, 'stroke="#9e2f22" stroke-width=".8"')]
    x = 26
    for i, (k, n) in enumerate(APPS):
        w = 118; on = i == 0
        o.append(rect(x, y - 20, w, 40, "url(#brass)", 4) + rect(x + 2.5, y - 17.5, w - 5, 35, "#f5ecd6" if on else "url(#leather)", 2.5) + icon(k, x + 22, y, "#1f4231" if on else "#e2c88e", .95) + txt(x + 40, y + 6, n, 18, "#1f4231" if on else "#e9d7ad", br))
        if on: o.append(line(x + 8, y + 14, x + w - 8, y + 14, "#9e2f22", 2))
        x += w + 9
    o.append(txt(x + 12, y + 9, "+", 26, "#e2c88e", ui))
    dx, dw = 634, 438
    o += [rect(dx - 4, y - 23, dw + 8, 46, "url(#brass)", 23), rect(dx, y - 19, dw, 38, "#f5ecd6", 19, 'stroke="#1d1a16" stroke-opacity=".4"'), circ(dx + 22, y, 6, "#c8402c", 'stroke="#7c5a1d" stroke-width="1.6"'), txt(dx + 40, y + 6, "Where to?", 19, "#1f4231", br), txt(dx + 138, y + 5.5, "start an app, find a file", 16, "#75684f", ui), txt(dx + dw - 18, y + 5, "Super + Space", 13.5, "#9e2f22", ui, "end")]
    o.append(dial(1142, y, 36, .28, "CPU", "url(#enamel)", ink, "#9e2f22", br, red=.82)); o.append(dial(1222, y, 30, .36, "RAM", "url(#enamel)", ink, ink, br)); o.append(dial(1290, y, 30, .9, "NET", "url(#enamel)", ink, ink, br, a0=-160, a1=-20)); o.append(dial(1358, y, 30, .86, "BAT", "url(#enamel)", ink, ink, br, a0=-160, a1=-20))
    # sound: the throttle lever on its notched quadrant
    qx, qy = 1426, y + 14; o.append(f'<path d="M{qx-34+8} {qy-8} A34 34 0 0 1 {qx+34-8} {qy-8}" fill="none" stroke="url(#brass)" stroke-width="9"/>')
    for i in range(11): a = -160 + i * 14; o.append(line(*pt(qx, qy, 30, a), *pt(qx, qy, 35, a), "#4a3410", 1.2))
    tip = pt(qx, qy, 43, -55); o += [line(qx, qy, *tip, "#e7cf8e", 3.4), circ(*tip, 5.5, "#15120f", 'stroke="#d9b763" stroke-width="1"'), circ(qx, qy, 6, "url(#brass)"), txt(qx, qy + 15.5, "VOL", 8.5, "#e2c88e", br, "middle")]
    o.append(clockface(1512, y, 35, "url(#enamel)", ink, br, False))
    for i, k in enumerate(("chat", "set", "grid", "power")): x = 1574 + i * 34; o.append(circ(x, y, 14.5, "url(#brass)") + circ(x, y, 11.8, "#17130f") + icon(k, x, y, "#e2c88e", .7))
    return "".join(o)

def dash1920():
    ui, br = "Josefin", "Limelight"; gold = "#d9ae5f"; y = T + D / 2; o = []
    o += [rect(0, T, W, D, "url(#lacq)"), rect(0, T, W, D, "url(#fans)"), rect(0, T, W, D, "url(#gloss)"), rect(0, T, W, 6, "#0b0f11"), rect(0, T + 2, W, 1.6, gold), rect(0, H - 4, W, 4, "#0b0f11")]
    def plate(x, w):   # a stepped black panel edged in gold
        a, b = y - 33, y + 33; p = [(x + 12, a), (x + w - 12, a), (x + w - 12, a + 7), (x + w, a + 7), (x + w, b - 7), (x + w - 12, b - 7), (x + w - 12, b), (x + 12, b), (x + 12, b - 7), (x, b - 7), (x, a + 7), (x + 12, a + 7)]
        return poly([(px, py + 2) for px, py in p], "#000", 'opacity=".45"') + poly(p, "#0d1214", f'stroke="{gold}" stroke-width="1.8"')
    o.append(plate(16, 424)); x = 34
    for i, (k, n) in enumerate(APPS):
        w = 118; on = i == 0
        o.append(rect(x, y - 19, w, 38, "url(#bakeon)" if on else "url(#bake)", 3, f'stroke="{gold if on else "#4a4034"}"') + icon(k, x + 22, y, "#1a1206" if on else gold, .9) + txt(x + 40, y + 6, n, 16 if on else 17, "#1a1206" if on else "#eadfc6", br if on else ui, "start", "" if on else 'font-weight="500"'))
        x += w + 7
    o.append(txt(x + 6, y + 9, "+", 26, gold, ui))
    dx, dw = 634, 438; o.append(plate(dx - 22, dw + 44)); o += [rect(dx, y - 19, dw, 38, "url(#lit)", 2, f'stroke="{gold}" stroke-width="1"'), txt(dx + 18, y + 6, "Where to?", 18, "#2a1a08", br), txt(dx + 132, y + 6, "start an app, find a file", 16, "#6b5127", ui, "start", 'font-weight="500"'), txt(dx + dw - 14, y + 5, "SUPER + SPACE", 12, "#6b5127", ui, "end", 'font-weight="600"')]
    o.append(plate(1106, 446)); f, c = "#0b0e10", "#f2e6c8"; bz = "url(#brass)"
    o += [dial(1152, y, 30, .28, "CPU", f, c, "#ff7a3c", ui, bz, red=.82), dial(1216, y, 30, .36, "RAM", f, c, "#ff7a3c", ui, bz), dial(1366, y, 24, .9, "NET", f, c, "#ff7a3c", ui, bz, a0=-160, a1=-20), dial(1418, y, 24, .86, "BAT", f, c, "#ff7a3c", ui, bz, a0=-160, a1=-20)]
    # the clock: rolling drums, like the new mileage counters
    for i, ch in enumerate("17:42"):
        xx = 1254 + i * 17.4 - (5 if i > 2 else 0); o.append(txt(xx + 6, y + 7, ":", 20, gold, br, "middle") if ch == ":" else rect(xx - 1, y - 17, 18, 34, "url(#drum)", 1.5, f'stroke="{gold}" stroke-width=".7"') + txt(xx + 8, y + 7.5, ch, 20, "#14100a", br, "middle"))
    kx = 1500; o.append(circ(kx, y, 23, "url(#brass)"))
    o.append(poly([pt(kx, y, 19 if i % 2 else 21.5, i * 9) for i in range(40)], "url(#bakek)") + line(*pt(kx, y, 8, -50), *pt(kx, y, 18, -50), gold, 2.6) + txt(kx, y + 4, "VOL", 8, gold, ui, "middle", 'font-weight="600"'))
    o.append(plate(1564, 132))
    for i, k in enumerate(("chat", "set", "grid", "power")): o.append(icon(k, 1588 + i * 28, y, gold if k != "power" else "#ff7a3c", .85))
    return "".join(o)

FILES = (("Recipes", "folder", "12 items"), ("Road trip", "folder", "48 items"), ("Letters", "folder", "7 items"), ("Summer house plan", "PDF", "2.4 MB"), ("Shopping list", "note", "1 KB"), ("Lake at midnight", "picture", "3.1 MB"), ("Waltz", "music", "5.8 MB"))
def window(st):
    x, y, w, h = 64, 76, 620, 452; o = []
    if st == 1900:
        ink, ui, br, red_ = "#e8e4e0", "Elsie", "ElsieSwash", "#c4553a"
        o += [rect(x + 6, y + 10, w, h, "#000", 10, 'opacity=".35" filter="url(#soft1)"'), rect(x, y, w, h, "#0f0f12", 10, 'stroke="#2c2418" stroke-width="3"'), rect(x + 8, y + 8, w - 16, h - 16, "none", 6, 'stroke="#b98a3a" stroke-width="1.6"')]
        for sx, sy, cx_, cy_ in ((1, 1, x, y), (-1, 1, x + w, y), (1, -1, x, y + h), (-1, -1, x + w, y + h)): o.append(f'<path transform="translate({cx_} {cy_}) scale({sx} {sy})" d="M12 78 C14 40 40 14 78 12 M12 60 C30 58 34 40 24 34 C16 32 16 44 24 42 M60 12 C58 30 40 34 34 24 C32 16 44 16 42 24" fill="none" stroke="{red_}" stroke-width="2.2"/>')
        o += [txt(x + w / 2, y + 52, "Files", 34, red_, br, "middle"), line(x + 96, y + 66, x + w - 96, y + 66, "#b98a3a", 1), circ(x + w / 2, y + 66, 4, red_)]; sel, lc, row, sub = "#2a2114", "#23232a", ink, "#a7a19a"; names = ui
    elif st == 1910:
        ink, ui, br, red_ = "#e8e4e0", "Goudy", "Federo", "#4fae7f"
        o += [rect(x + 6, y + 10, w, h, "#000", 5, 'opacity=".35" filter="url(#soft1)"'), rect(x, y, w, h, "#0f0f12", 5, 'stroke="#1f4231" stroke-width="2"'), rect(x, y, w, 60, "#1f4231", 5), rect(x, y + 56, w, 8, "#0f0f12"), line(x, y + 57, x + w, y + 57, "#d9b763", 3), rect(x + 6, y + 6, w - 12, 45, "none", 3, 'stroke="#d9b763" stroke-width="1"'), txt(x + 24, y + 38, "Files", 27, "#f5ecd6", br), txt(x + w - 24, y + 36, "Home", 17, "#e2c88e", ui, "end")]; sel, lc, row, sub = "#15291f", "#23232a", ink, "#a7a19a"; names = ui
    else:
        ink, ui, br, red_ = "#f2e6c8", "Josefin", "Limelight", "#d9ae5f"
        o += [rect(x + 6, y + 12, w, h, "#000", 0, 'opacity=".5" filter="url(#soft1)"'), poly([(x + 22, y), (x + w - 22, y), (x + w - 22, y + 11), (x + w - 11, y + 11), (x + w - 11, y + 22), (x + w, y + 22), (x + w, y + h - 22), (x + w - 11, y + h - 22), (x + w - 11, y + h - 11), (x + w - 22, y + h - 11), (x + w - 22, y + h), (x + 22, y + h), (x + 22, y + h - 11), (x + 11, y + h - 11), (x + 11, y + h - 22), (x, y + h - 22), (x, y + 22), (x + 11, y + 22), (x + 11, y + 11), (x + 22, y + 11)], "#0e1518", 'stroke="#d9ae5f" stroke-width="2.2"')]
        for i in range(-6, 7): o.append(line(x + w / 2 + i * 5, y + 16, x + w / 2 + i * 22, y + 60, "#d9ae5f", .9, 'opacity=".4"'))
        o += [rect(x + w / 2 - 66, y + 20, 132, 42, "#0e1518"), txt(x + w / 2, y + 51, "FILES", 29, red_, br, "middle"), line(x + 40, y + 68, x + w - 40, y + 68, red_, 1.4), line(x + 40, y + 72, x + w - 40, y + 72, red_, .6)]; sel, lc, row, sub = "#143c40", "#27343a", ink, "#a99c7e"; names = ui
    for i, (n, kind, s) in enumerate(FILES):
        yy = y + 112 + i * 45
        if i == 1: o.append(rect(x + 26, yy - 28, w - 52, 42, sel, 0 if st == 1920 else 5, f'stroke="{red_}" stroke-width="1.2"'))
        o += [icon("files" if kind == "folder" else "music" if kind == "music" else "chat" if kind == "note" else "grid" if kind == "picture" else "set", x + 50, yy - 6, red_, .95), txt(x + 76, yy, n, 19, row, names), txt(x + w - 170, yy, kind, 16, sub, ui), txt(x + w - 46, yy, s, 16, sub, ui, "end")]
        if i < 6: o.append(line(x + 34, yy + 16, x + w - 34, yy + 16, lc, .8))
    return "".join(o)

BR = lambda a, b, c, d: grad("brass", ((0, a), (.22, b), (.5, c), (.78, d), (1, a)), .35, 1)
SOFT = '<filter id="soft" x="-50%" y="-200%" width="200%" height="500%"><feGaussianBlur stdDeviation="14"/></filter><filter id="soft1" x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="5"/></filter>'
DEFS = {
 1900: BR("#7c5119", "#f7dd93", "#c48f35", "#eac873") + SOFT + grad("sky", ((0, "#8fb3a4"), (.25, "#cfd3a6"), (.45, "#f5dfa6"), (1, "#f5dfa6"))) + grad("wood", ((0, "#8a4a25"), (.5, "#6d3a1e"), (1, "#43210f"))) + grad("varnish", ((0, "#ffdca8"), (.12, "#ffdca8"), (.16, "#8a4a25"), (1, "#2a1206"))).replace('stop-color="#ffdca8"', 'stop-color="#ffdca8" stop-opacity=".22"').replace('stop-color="#8a4a25"/><stop offset="1"', 'stop-color="#8a4a25" stop-opacity="0"/><stop offset="1" stop-opacity=".45"')
   + '<filter id="grain" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".0035 .32" numOctaves="4" seed="7"/><feColorMatrix values="0 0 0 0 .16  0 0 0 0 .06  0 0 0 0 .02  0 3.2 0 0 -1.25"/></filter>' + rad("enamel", ((0, "#fffdf4", 1), (.8, "#f7efd9", 1), (1, "#dccca4", 1))) + grad("oil", ((0, "#e6a02e"), (1, "#a5610f"))) + rad("glow", ((0, "#ffcf6a", .75), (1, "#ffcf6a", 0))),
 1910: BR("#7d5a1c", "#fbe7a6", "#c79a40", "#eed285") + SOFT + grad("sky", ((0, "#7fa9c4"), (.3, "#bcd2d2"), (.48, "#f4e2c0"), (1, "#f4e2c0"))) + grad("field", ((0, "#a5b673"), (.4, "#8aa35a"), (1, "#5f7d3f"))) + grad("gravel", ((0, "#e6d6b4"), (1, "#c5ae88"))) + grad("lacq", ((0, "#3b3631"), (.14, "#1b1714"), (.5, "#100d0b"), (1, "#1d1815"))) + grad("leather", ((0, "#5a2a1c"), (1, "#3c1a11"))) + rad("enamel", ((0, "#fffdf4", 1), (.8, "#f8f1de", 1), (1, "#dccfae", 1)))
   + '<pattern id="dots" width="4" height="4" patternUnits="userSpaceOnUse" patternTransform="rotate(30)"><circle cx="2" cy="2" r="1.1" fill="#6b4a3a"/></pattern>',
 1920: BR("#7a5a22", "#f6dc9c", "#c2943f", "#e8c97c") + SOFT + grad("lacq", ((0, "#1b5157"), (.2, "#0f383e"), (1, "#061b20"))) + grad("gloss", ((0, "#fff"), (.35, "#fff"), (1, "#000"))).replace('offset="0" stop-color="#fff"', 'offset="0" stop-color="#fff" stop-opacity=".13"').replace('offset="0.35" stop-color="#fff"', 'offset=".35" stop-color="#fff" stop-opacity="0"').replace('offset="1" stop-color="#000"', 'offset="1" stop-color="#000" stop-opacity=".35"')
   + '<pattern id="fans" width="32" height="16" patternUnits="userSpaceOnUse"><rect width="32" height="16" fill="#0c3036" opacity=".4"/><g fill="none" stroke="#d9ae5f" stroke-width=".7" opacity=".42"><path d="M0 16 A16 16 0 0 1 32 16 M5 16 A11 11 0 0 1 27 16 M10 16 A6 6 0 0 1 22 16 M-16 8 A16 16 0 0 1 16 8 M-11 8 A11 11 0 0 1 11 8 M16 8 A16 16 0 0 1 48 8 M21 8 A11 11 0 0 1 43 8" /></g></pattern>' + grad("sky", ((0, "#071319"), (.3, "#10313b"), (.5, "#2c6066"), (1, "#2c6066"))) + grad("nickel", ((0, "#f4f7f7"), (.45, "#8b9496"), (.6, "#dfe5e5"), (1, "#5e6668")), .4) + grad("sheen", ((0, "#fff"), (.4, "#fff"), (1, "#000"))).replace('offset="0" stop-color="#fff"', 'offset="0" stop-color="#fff" stop-opacity=".35"').replace('offset="0.4" stop-color="#fff"', 'offset=".4" stop-color="#fff" stop-opacity="0"').replace('offset="1" stop-color="#000"', 'offset="1" stop-color="#000" stop-opacity=".4"')
   + grad("bake", ((0, "#4a2c1c"), (.5, "#26150d"), (1, "#170b06"))) + grad("bakeon", ((0, "#fbe6a9"), (1, "#cf9c45"))) + grad("lit", ((0, "#f7e4b2"), (.5, "#fff3cf"), (1, "#eccf8c"))) + grad("drum", ((0, "#b8a67c"), (.45, "#fff6dd"), (1, "#a8956a"))) + rad("bakek", ((0, "#5a3623", 1), (1, "#1d0f08", 1)), .4, .35, .7) + rad("glow", ((0, "#ffe6a3", .6), (1, "#ffe6a3", 0)))
   + rad("tu", ((0, "#c9d0d1", 1), (.25, "#8e9799", 1), (.5, "#bac2c3", 1), (.75, "#7f888a", 1), (1, "#a9b1b2", 1)), .42, .42, .62) + '<pattern id="turned" width="21" height="21" patternUnits="userSpaceOnUse"><rect width="21" height="21" fill="#8d9698"/><circle cx="10.5" cy="10.5" r="13" fill="url(#tu)"/></pattern>'}
FONTS = "".join(f'@font-face{{font-family:"{n}";src:url("../fonts/{f}.ttf")}}' for n, f in (("Elsie", "Elsie"), ("ElsieSwash", "ElsieSwash"), ("Goudy", "Goudy1911"), ("Federo", "Federo"), ("Limelight", "Limelight"))) + '@font-face{font-family:"Josefin";src:url("../fonts/JosefinSans.ttf");font-weight:100 700}'
if __name__ == "__main__":
    for st, sc, da in ((1900, scene1900, dash1900), (1910, scene1910, dash1910), (1920, scene1920, dash1920)):
        open(f"{st}.html", "w").write(f'<!doctype html><meta charset="utf-8"><style>{FONTS}body{{margin:0;background:#000}}svg{{display:block}}text{{font-variant-ligatures:none}}</style><svg xmlns="http://www.w3.org/2000/svg" width="2560" height="1440" viewBox="0 0 {W} {H}"><defs>{DEFS[st]}</defs>{sc()}{window(st)}{da()}</svg>')
