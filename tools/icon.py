#!/usr/bin/env python3
"""Draws AIDirectio's mark and writes it everywhere it is used: python3 tools/icon.py

A classical villa with a lit door. On the icon it stands in a laurel wreath. All shapes are here and nowhere else;
afterwards make the desktop's PNG files as described in docs/DESIGN.md.
"""
from math import cos, pi, sin
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "android/app/src/main/res"


def n(value):
    return f"{value:.2f}".rstrip("0").rstrip(".")


class Shape:
    """A path that can be moved and scaled: a list of (letter, points)."""

    def __init__(self, parts=()):
        self.parts = list(parts)

    def __add__(self, other):
        return Shape(self.parts + other.parts)

    def poly(self, *points):
        return self + Shape([("M", [points[0]]), *(("L", [p]) for p in points[1:]), ("Z", [])])

    def rect(self, x1, y1, x2, y2):
        return self.poly((x1, y1), (x2, y1), (x2, y2), (x1, y2))

    def circle(self, x, y, r):
        k = r * 0.5523
        return self + Shape([
            ("M", [(x + r, y)]), ("C", [(x + r, y + k), (x + k, y + r), (x, y + r)]), ("C", [(x - k, y + r), (x - r, y + k), (x - r, y)]),
            ("C", [(x - r, y - k), (x - k, y - r), (x, y - r)]), ("C", [(x + k, y - r), (x + r, y - k), (x + r, y)]), ("Z", [])])

    def arch(self, x1, top, x2, bottom):
        r = (x2 - x1) / 2
        k, x, y = r * 0.5523, (x1 + x2) / 2, top + r
        return self + Shape([
            ("M", [(x1, bottom)]), ("L", [(x1, y)]), ("C", [(x1, y - k), (x - k, top), (x, top)]),
            ("C", [(x + k, top), (x2, y - k), (x2, y)]), ("L", [(x2, bottom)]), ("Z", [])])

    def at(self, scale, dx, dy):
        return Shape([(c, [(x * scale + dx, y * scale + dy) for x, y in p]) for c, p in self.parts])

    def __str__(self):
        return "".join(c + " ".join(f"{n(x)},{n(y)}" for x, y in p) for c, p in self.parts)


# The villa, in a square of 64. Holes come from the even-odd rule.
def villa(fine):
    k = 12.5 * 0.5523
    s = Shape([  # the dome, cut off along the gable
        ("M", [(19.5, 20)]), ("L", [(19.5, 18)]), ("C", [(19.5, 18 - k), (32 - k, 5.5), (32, 5.5)]),
        ("C", [(32 + k, 5.5), (44.5, 18 - k), (44.5, 18)]), ("L", [(44.5, 20)]), ("L", [(32, 14.5)]), ("Z", [])])
    s = s.circle(32, 1.9, 1.5).rect(31.3, 3.2, 32.7, 5.7) if fine else s.rect(30.8, 2, 33.2, 5.7)
    s = s.poly((32, 16), (58.5, 27.6), (5.5, 27.6))  # the gable
    s = s.poly((32, 19.4), (47, 26), (17, 26)).circle(32, 23.3, 1.4) if fine else s
    s = s.rect(8, 28.7, 56, 31.5)  # the beam
    for x in (13.5, 22.5, 41.5, 50.5) if fine else (14.5, 49.5):
        w = 2.1 if fine else 3.4
        s = s.rect(x - w - 1.1, 32.5, x + w + 1.1, 34.2).poly((x - w + 0.3, 34.2), (x + w - 0.3, 34.2), (x + w, 48.3), (x - w, 48.3))
        s = s.rect(x - w - 1.1, 48.3, x + w + 1.1, 50)
        s = s.rect(x - 0.35, 35.6, x + 0.35, 47) if fine else s
    return s.rect(7, 51, 57, 53.2).rect(3.5, 54.2, 60.5, 57)  # the steps


VILLA = villa(True)
DOOR = Shape().arch(27.4, 35.4, 36.6, 50)
SMALL = villa(False)
SMALL_DOOR = Shape().arch(25, 34, 39, 50)


def wreath(radius, leaf, pairs=10):
    """Two laurel branches around (0, 0), open at the top. Each leaf has a bright and a shaded half."""
    bright, shade = Shape(), Shape()
    for side in (1, -1):
        bend = [pi / 2 - side * (0.02 + 2.45 * i / 30) for i in range(31)]
        shade = shade.poly(*((r * cos(a), r * sin(a)) for r, way in ((radius + leaf * 0.035, bend), (radius - leaf * 0.035, bend[::-1])) for a in way))
        for i in range(pairs):
            angle = pi / 2 - side * (0.14 + i * 2.32 / (pairs - 1))  # from the bottom upwards
            size = leaf * (1 - 0.3 * i / (pairs - 1))
            x, y = radius * cos(angle), radius * sin(angle)
            along = angle - side * pi / 2
            for turn in (0.55, -0.55):
                a = along + turn
                ux, uy, vx, vy = cos(a), sin(a), -sin(a), cos(a)

                def p(u, v):
                    return x + size * (u * ux + v * vx), y + size * (u * uy + v * vy)
                for v, half in ((0.3, "b"), (-0.3, "s")):
                    one = Shape([("M", [p(0, 0)]), ("C", [p(0.25, v), p(0.65, v), p(1, 0)]), ("Z", [])])
                    if half == "b":
                        bright += one
                    else:
                        shade += one
    # A small knot holds them together.
    return bright.circle(0, radius, leaf * 0.17), shade


BRASS = ((0, "#fbf0cf"), (0.45, "#d8b873"), (1, "#98742f"))
STOPS = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in BRASS)


def svg(small):
    """The desktop's icon, 512 wide. The small one leaves out what 32 pixels can't show."""
    house, door = (SMALL, SMALL_DOOR) if small else (VILLA, DOOR)
    k = 6.4 if small else 3.95
    x, y = 256 - 32 * k, 256 - 29.5 * k - (0 if small else 8)
    house, door = house.at(k, x, y), door.at(k, x, y)
    bright, shade = (s.at(1, 256, 256) for s in wreath(180, 58))
    frame = "" if small else '<rect x="17" y="17" width="478" height="478" rx="102" fill="none" stroke="url(#b)" stroke-width="5"/>'
    laurel = "" if small else f'<path d="{bright}" fill="url(#b)"/><path d="{shade}" fill="#8f6d2c"/>'
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><defs>'
        '<radialGradient id="a" cx=".5" cy=".35" r=".8"><stop stop-color="#23604b"/><stop offset=".6" stop-color="#0f3227"/><stop offset="1" stop-color="#071712"/></radialGradient>'
        f'<linearGradient id="b" gradientUnits="userSpaceOnUse" x1="120" y1="90" x2="380" y2="430">{STOPS}</linearGradient>'
        '<radialGradient id="c"><stop stop-color="#ffd98a" stop-opacity=".75"/><stop offset="1" stop-color="#ffd98a" stop-opacity="0"/></radialGradient></defs>'
        f'<rect width="512" height="512" rx="116" fill="url(#a)"/>{frame}{laurel}<circle cx="256" cy="{n(y + 43 * k)}" r="{n(19 * k)}" fill="url(#c)"/>'
        f'<path d="{house}" fill="url(#b)" fill-rule="evenodd"/><path d="{door}" fill="#ffe6ae"/></svg>\n')


NS = 'xmlns:android="http://schemas.android.com/apk/res/android"'
SIZE = 'android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108"'
NOTE = "<!-- Written by tools/icon.py. -->\n"


def android():
    """Launchers cut the 108 wide picture to a shape. Only the circle in the middle, 66 wide, is always seen."""
    k = 0.61
    x, y = 54 - 32 * k, 54 - 29.5 * k - 1.1
    house, door = VILLA.at(k, x, y), DOOR.at(k, x, y)
    bright, shade = (s.at(1, 54, 54) for s in wreath(27, 8.4))
    items = "".join(f'<item android:offset="{o}" android:color="{c}" />' for o, c in BRASS)
    brass = f'<aapt:attr name="android:fillColor"><gradient android:type="linear" android:startX="34" android:startY="29" android:endX="73" android:endY="80">{items}</gradient></aapt:attr>'
    glow = f'<gradient android:type="radial" android:centerX="54" android:centerY="{n(y + 43 * k)}" android:gradientRadius="{n(19 * k)}" android:startColor="#bfffd98a" android:endColor="#00ffd98a" />'
    halo = Shape().circle(54, y + 43 * k, 19 * k)
    front = (
        f'<vector {NS} xmlns:aapt="http://schemas.android.com/aapt" {SIZE}>\n'
        f'    <path android:pathData="{bright}">{brass}</path>\n    <path android:fillColor="#8f6d2c" android:pathData="{shade}" />\n'
        f'    <path android:pathData="{halo}"><aapt:attr name="android:fillColor">{glow}</aapt:attr></path>\n'
        f'    <path android:fillType="evenOdd" android:pathData="{house}">{brass}</path>\n    <path android:fillColor="#ffe6ae" android:pathData="{door}" />\n</vector>\n')
    back = (
        f'<vector {NS} xmlns:aapt="http://schemas.android.com/aapt" {SIZE}>\n    <path android:pathData="M0,0h108v108h-108z"><aapt:attr name="android:fillColor">'
        '<gradient android:type="radial" android:centerX="54" android:centerY="42" android:gradientRadius="62"><item android:offset="0" android:color="#23604b" /><item android:offset="0.6" android:color="#0f3227" /><item android:offset="1" android:color="#071712" /></gradient>'
        '</aapt:attr></path>\n</vector>\n')
    # One colour, which Android takes from the wallpaper. Paler parts are see-through, so it keeps some depth.
    mono = (
        f'<vector {NS} {SIZE}>\n    <path android:fillColor="#fff" android:pathData="{bright}" />\n    <path android:fillColor="#fff" android:fillAlpha="0.6" android:pathData="{shade}" />\n'
        f'    <path android:fillColor="#fff" android:fillType="evenOdd" android:pathData="{house}" />\n    <path android:fillColor="#fff" android:fillAlpha="0.6" android:pathData="{door}" />\n</vector>\n')
    for name, text in (("back", back), ("front", front), ("mono", mono)):
        (RES / f"drawable/icon_{name}.xml").write_text(NOTE + text)


def square():
    """For home screens, which cut the picture themselves: colour up to the edge, and the house in the part that is always seen."""
    k = 4.1
    x, y = 256 - 32 * k, 256 - 29.5 * k
    text = svg(False)
    house, door = VILLA.at(k, x, y), DOOR.at(k, x, y)
    start = text[: text.index('<rect')]
    return start + f'<rect width="512" height="512" fill="url(#a)"/><circle cx="256" cy="{n(y + 43 * k)}" r="{n(19 * k)}" fill="url(#c)"/><path d="{house}" fill="url(#b)" fill-rule="evenodd"/><path d="{door}" fill="#ffe6ae"/></svg>\n'


def main():
    site = ROOT / "crates/gateway/site"
    (site / "icon.svg").write_text(svg(True))
    (site / "square.svg").write_text(square())
    (site / "villa.js").write_text(f'// Written by tools/icon.py.\nexport const VILLA = "{VILLA}";\nexport const DOOR = "{DOOR}";\n')
    (ROOT / "app/public/icon.svg").write_text(svg(False))
    (ROOT / "app/src-tauri/icons/small.svg").write_text(svg(True))
    (ROOT / "app/src/lib/villa.ts").write_text(f'// Written by tools/icon.py.\nexport const VILLA = "{VILLA}";\nexport const DOOR = "{DOOR}";\n// For small sizes.\nexport const SMALL = "{SMALL}";\nexport const SMALL_DOOR = "{SMALL_DOOR}";\n')
    code = ROOT / "android/app/src/main/kotlin/aidirectio/aid/Villa.kt"
    code.parent.mkdir(parents=True, exist_ok=True)
    code.write_text(f'package aidirectio.aid\n\n// Written by tools/icon.py.\ninternal const val VILLA = "{VILLA}"\ninternal const val DOOR = "{DOOR}"\n// For small sizes.\ninternal const val SMALL = "{SMALL}"\ninternal const val SMALL_DOOR = "{SMALL_DOOR}"\n')
    android()


if __name__ == "__main__":
    main()
