"""Generates the binary resources of fixtures/projects/BrandApp (Stage 14a): the "Peek Test"
fonts, the light and dark PNGs of the `hero` image set and the compressed PDF of `badge`.

The fonts are a tiny geometric typeface written for SwiftPeek's tests: capitals are frames, small letters
are blocks, digits are diamonds, so a golden image shows at a glance that a project font
(`Font.custom`) was used instead of the bundled Inter. Its metrics differ from SF Pro on
purpose (ascender 800, descender 200, line gap 100 per 1000 em). It is part of SwiftPeek and
shares its license (MIT OR Apache-2.0).

Run with fontTools (`pip install fonttools`), from the repository root:

    python fixtures/projects/tools/make_brand_app.py

The output is deterministic (fixed timestamps, no randomness), so re-running it changes
nothing.
"""

import struct
import zlib
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

APP = Path(__file__).resolve().parent.parent / "BrandApp" / "Sources" / "BrandApp" / "Resources"
OUT = APP / "Fonts"
CATALOG = APP / "Assets.xcassets"
# 2026-01-01 in the font epoch (seconds since 1904-01-01).
STAMP = 3_850_329_600


def rect(pen, x0, y0, x1, y1):
    pen.moveTo((x0, y0))
    pen.lineTo((x0, y1))
    pen.lineTo((x1, y1))
    pen.lineTo((x1, y0))
    pen.closePath()


def hole(pen, x0, y0, x1, y1):
    # Counter-clockwise: a hole in the nonzero fill.
    pen.moveTo((x0, y0))
    pen.lineTo((x1, y0))
    pen.lineTo((x1, y1))
    pen.lineTo((x0, y1))
    pen.closePath()


def diamond(pen, cx, cy, rx, ry):
    pen.moveTo((cx, cy - ry))
    pen.lineTo((cx - rx, cy))
    pen.lineTo((cx, cy + ry))
    pen.lineTo((cx + rx, cy))
    pen.closePath()


def build(style, weight):
    bold = weight >= 700
    stem = 130 if bold else 70
    extra = 40 if bold else 0
    chars = (
        [chr(c) for c in range(ord("A"), ord("Z") + 1)]
        + [chr(c) for c in range(ord("a"), ord("z") + 1)]
        + [chr(c) for c in range(ord("0"), ord("9") + 1)]
        + list(".,!?-'")
    )
    names = [".notdef", "space"] + [f"u{ord(c):04X}" for c in chars]
    cmap = {32: "space"}
    glyphs = {}
    metrics = {}

    pen = TTGlyphPen(None)
    rect(pen, 50, 0, 450, 700)
    hole(pen, 100, 50, 400, 650)
    glyphs[".notdef"] = pen.glyph()
    metrics[".notdef"] = (500, 50)
    glyphs["space"] = TTGlyphPen(None).glyph()
    metrics["space"] = (250 + extra // 2, 0)

    for c in chars:
        name = f"u{ord(c):04X}"
        cmap[ord(c)] = name
        pen = TTGlyphPen(None)
        code = ord(c)
        side = 40
        if c.isupper():
            width = 460 + (code % 5) * 50 + extra
            rect(pen, side, 0, width - side, 700)
            hole(pen, side + stem, stem, width - side - stem, 700 - stem)
        elif c.islower():
            width = 380 + (code % 4) * 40 + extra
            top = 500 + (180 if c in "bdfhklt" else 0)
            bottom = -200 if c in "gjpqy" else 0
            rect(pen, side, bottom, width - side, top)
        elif c.isdigit():
            width = 520 + extra
            diamond(pen, width / 2, 350, width / 2 - side, 350)
        else:
            width = 240 + extra
            if c in ".,":
                rect(pen, 80, -60 if c == "," else 0, 80 + stem + 30, 100)
            elif c in "!?":
                rect(pen, 80, 0, 80 + stem + 30, 100)
                rect(pen, 80, 180, 80 + stem + 30, 700)
            elif c == "-":
                rect(pen, 30, 300, width - 30, 300 + stem)
            else:
                rect(pen, 80, 500, 80 + stem, 700)
        glyphs[name] = pen.glyph()
        metrics[name] = (int(width), side)

    family = "Peek Test"
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(names)
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=800, descent=-200, lineGap=100)
    fb.setupNameTable(
        {
            "familyName": family,
            "styleName": style,
            "uniqueFontIdentifier": f"SwiftPeek:PeekTest-{style}:2026",
            "fullName": f"{family} {style}",
            "psName": f"PeekTest-{style}",
            "version": "Version 1.000",
            "copyright": "Copyright 2026 the SwiftPeek authors (MIT OR Apache-2.0)",
        }
    )
    fb.setupOS2(
        usWeightClass=weight,
        fsSelection=0x20 if bold else 0x40,
        sTypoAscender=800,
        sTypoDescender=-200,
        sTypoLineGap=100,
        usWinAscent=900,
        usWinDescent=260,
        sxHeight=500,
        sCapHeight=700,
        achVendID="SWPK",
    )
    fb.setupPost()
    fb.setupHead(unitsPerEm=1000, created=STAMP, modified=STAMP, macStyle=1 if bold else 0)
    fb.font["head"].checkSumAdjustment = 0
    OUT.mkdir(parents=True, exist_ok=True)
    fb.font.recalcTimestamp = False
    fb.save(OUT / f"PeekTest-{style}.ttf")


def png(path, width, height, pixel):
    """An RGBA PNG whose pixel (x, y) is `pixel(x, y)` (no ancillary chunks)."""
    rows = b"".join(
        b"\x00" + b"".join(bytes(pixel(x, y)) for x in range(width)) for y in range(height)
    )

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    data = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(rows, 9))
        + chunk(b"IEND", b"")
    )
    path.write_bytes(data)


def hero():
    # 48 × 24 pt at 2x: a sunrise in light, a moon in dark.
    w, h = 96, 48
    folder = CATALOG / "hero.imageset"

    def light(x, y):
        if (x - 48) ** 2 + (y - 48) ** 2 < 24**2:
            return (255, 176, 32, 255)
        return (120, 190, 255, 255)

    def dark(x, y):
        if (x - 60) ** 2 + (y - 20) ** 2 < 12**2:
            return (240, 240, 210, 255)
        return (16, 24, 64, 255)

    png(folder / "hero-light@2x.png", w, h, light)
    png(folder / "hero-dark@2x.png", w, h, dark)


def badge():
    # A 40 × 40 pt PDF: a purple rounded square with a white check, content compressed.
    content = (
        b"q 0.45 0.25 0.85 rg 8 0 m 32 0 l 36.4 0 40 3.6 40 8 c 40 32 l 40 36.4 36.4 40 32 40 c"
        b" 8 40 l 3.6 40 0 36.4 0 32 c 0 8 l 0 3.6 3.6 0 8 0 c h f"
        b" 1 1 1 RG 4 w 10 20 m 17 13 l 30 28 l S Q"
    )
    stream = zlib.compress(content, 9)
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 40 40] /Contents 4 0 R /Resources << >> >>",
        b"<< /Length %d /Filter /FlateDecode >>\nstream\n" % len(stream)
        + stream
        + b"\nendstream",
    ]
    out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = []
    for i, body in enumerate(objects, start=1):
        offsets.append(len(out))
        out += b"%d 0 obj\n" % i + body + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    for o in offsets:
        out += b"%010d 00000 n \n" % o
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (
        len(objects) + 1,
        xref,
    )
    (CATALOG / "badge.imageset" / "badge.pdf").write_bytes(bytes(out))


build("Regular", 400)
build("Bold", 700)
hero()
badge()
