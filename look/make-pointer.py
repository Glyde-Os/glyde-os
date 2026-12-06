#!/usr/bin/env python3
"""Glyde's pointer as an Xcursor theme, for what draws its own pointer outside Glyde (the login screen).
The same arrow the desktop draws (compositor/src/shapes.rs: ARROW, white with a soft dark edge), at
24, 32 and 48 px. Other shapes (text, hand...) come from Adwaita.
   look/make-pointer.py OUTDIR      -> OUTDIR/Glyde-Pointer/{index.theme,cursors/}"""
import os, struct, sys

ARROW = [(0.0, 0.0), (0.0, 17.0), (4.2, 13.2), (7.2, 19.8), (9.6, 18.8), (6.6, 12.2), (12.0, 12.2)]


def inside(p, poly):
    c, j = False, len(poly) - 1
    for i in range(len(poly)):
        a, b = poly[i], poly[j]
        if (a[1] > p[1]) != (b[1] > p[1]) and p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]:
            c = not c
        j = i
    return c


def arrow(size):
    """ARGB pixels (premultiplied) of one size; the drawn arrow is 16x23 at size 24."""
    k = size / 24.0
    poly = [(x * k, y * k) for x, y in ARROW]
    grow = [(x * 1.12 * k + 0.4 * k, y * 1.08 * k + 0.4 * k) for x, y in ARROW]
    px = []
    for y in range(size):
        for x in range(size):
            fill = edge = 0.0
            for sy in range(4):
                for sx in range(4):
                    p = (x + (sx + 0.5) / 4 - k, y + (sy + 0.5) / 4 - k)
                    if inside(p, poly):
                        fill += 1 / 16
                    elif inside(p, grow):
                        edge += 1 / 16
            a = fill + edge
            v = (fill * 0.94 + edge * 0.05) / a if a > 0 else 0.0
            c, al = int(v * a * 255), int(a * 255)
            px.append((al << 24) | (c << 16) | (c << 8) | c)
    return px


def xcursor(sizes):
    images = [(s, arrow(s)) for s in sizes]
    head = struct.pack('<4sIII', b'Xcur', 16, 0x10000, len(images))
    pos = 16 + 12 * len(images)
    toc, body = b'', b''
    for s, px in images:
        toc += struct.pack('<III', 0xFFFD0002, s, pos + len(body))
        hot = round(s / 24.0)  # the tip, where the drawn arrow starts
        body += struct.pack('<IIIIIIIII', 36, 0xFFFD0002, s, 1, s, s, hot, hot, 0)
        body += struct.pack('<%dI' % len(px), *px)
    return head + toc + body


out = os.path.join(sys.argv[1] if len(sys.argv) > 1 else '.', 'Glyde-Pointer')
os.makedirs(os.path.join(out, 'cursors'), exist_ok=True)
with open(os.path.join(out, 'index.theme'), 'w') as f:
    f.write('[Icon Theme]\nName=Glyde Pointer\nComment=The pointer of Glyde OS\nInherits=Adwaita\n')
with open(os.path.join(out, 'cursors', 'left_ptr'), 'wb') as f:
    f.write(xcursor([24, 32, 48]))
for name in ('default', 'arrow', 'top_left_arrow', 'left_arrow'):
    link = os.path.join(out, 'cursors', name)
    if os.path.lexists(link):
        os.remove(link)
    os.symlink('left_ptr', link)
print('pointer made:', out)
