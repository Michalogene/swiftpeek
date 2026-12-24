"""Makes the small fonts the tests use instead of the fonts of Windows (ADR-0036).

    python fixtures/fonts/make-test-fonts.py

Needs fontTools. The glyphs are plain shapes drawn for SwiftPeek (nobody else's design), told apart at
a glance: a test sees which font drew a character. Same bytes on every run.
"""

import pathlib

from fontTools.colorLib.builder import buildCOLR, buildCPAL
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import newTable
from fontTools.ttLib.tables import otTables as ot

HERE = pathlib.Path(__file__).parent
# The screen of the golden image: the fonts have its characters too.
SCREEN = (HERE / "../languages/Languages.swift").read_text(encoding="utf-8")
HAN = "".join(sorted({c for c in SCREEN if "\u3000" <= c <= "\u303f" or "\u4e00" <= c <= "\u9fff" or c == "，"}))
KANA = "".join(sorted({c for c in SCREEN if "\u3040" <= c <= "\u30ff"}))
HANGUL = "".join(sorted({c for c in SCREEN if "\uac00" <= c <= "\ud7ff"}))
EM = 1000
NOTICE = "Copyright 2026 The SwiftPeek Authors"
LICENSE = "This Font Software is licensed under the SIL Open Font License, Version 1.1."


def polygon(pen, points):
    pen.moveTo(points[0])
    for p in points[1:]:
        pen.lineTo(p)
    pen.closePath()


def rect(pen, x0, y0, x1, y1):
    polygon(pen, [(x0, y0), (x0, y1), (x1, y1), (x1, y0)])


def disc(pen, cx, cy, r):
    k = round(r * 0.4142)
    pen.moveTo((cx + r, cy))
    for corner, end in [
        [(cx + r, cy - k), (cx + r - (r - k) // 2, cy - k - (r - k) // 2)],
        [(cx + k, cy - r), (cx, cy - r)],
        [(cx - k, cy - r), (cx - r + (r - k) // 2, cy - k - (r - k) // 2)],
        [(cx - r, cy - k), (cx - r, cy)],
        [(cx - r, cy + k), (cx - r + (r - k) // 2, cy + k + (r - k) // 2)],
        [(cx - k, cy + r), (cx, cy + r)],
        [(cx + k, cy + r), (cx + r - (r - k) // 2, cy + k + (r - k) // 2)],
        [(cx + r, cy + k), (cx + r, cy)],
    ]:
        pen.qCurveTo(corner, end)
    pen.closePath()


def drawn(draw):
    pen = TTGlyphPen(None)
    draw(pen)
    return pen.glyph()


def save(file, family, weight, glyphs, cmap, advances, features=None, color=None):
    order = [".notdef", *[g for g in glyphs if g != ".notdef"]]
    fb = FontBuilder(EM, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    glyf = fb.font["glyf"]
    fb.setupHorizontalMetrics(
        {g: (advances.get(g, EM), getattr(glyf[g], "xMin", 0) or 0) for g in order}
    )
    fb.setupHorizontalHeader(ascent=880, descent=-120)
    fb.setupNameTable(
        {
            "copyright": NOTICE,
            "familyName": family,
            "styleName": "Bold" if weight > 400 else "Regular",
            "licenseDescription": LICENSE,
            "licenseInfoURL": "https://openfontlicense.org",
        }
    )
    fb.setupOS2(sTypoAscender=880, sTypoDescender=-120, usWeightClass=weight)
    fb.setupPost()
    if color:
        paints, palette = color
        fb.font["COLR"] = buildCOLR(paints, version=1, glyphMap=fb.font.getReverseGlyphMap())
        fb.font["CPAL"] = buildCPAL([palette])
    if features:
        addOpenTypeFeaturesFromString(fb.font, features)
    fb.font["head"].created = fb.font["head"].modified = 0
    fb.font.recalcTimestamp = False
    fb.save(HERE / file)


def emoji():
    glyphs = {
        ".notdef": drawn(lambda p: rect(p, 100, 0, 900, 800)),
        "blank": drawn(lambda p: None),
        "disc": drawn(lambda p: disc(p, 600, 350, 450)),
        "eyes": drawn(lambda p: (rect(p, 420, 420, 500, 580), rect(p, 700, 420, 780, 580))),
        "mouth": drawn(lambda p: rect(p, 400, 130, 800, 210)),
        "square": drawn(lambda p: rect(p, 150, -100, 1050, 800)),
        "digit": drawn(lambda p: rect(p, 540, 80, 660, 620)),
        "hand": drawn(lambda p: (rect(p, 250, -100, 950, 400), rect(p, 250, 400, 480, 800))),
        "half": drawn(lambda p: rect(p, 150, -100, 600, 800)),
        "third": drawn(lambda p: rect(p, 150, -100, 450, 800)),
        "third2": drawn(lambda p: rect(p, 450, -100, 750, 800)),
        "third3": drawn(lambda p: rect(p, 750, -100, 1050, 800)),
        "diamond": drawn(lambda p: polygon(p, [(600, -100), (150, 350), (600, 800), (1050, 350)])),
    }
    palette = [
        (1.0, 0.8, 0.1, 1.0),  # 0 yellow
        (0.35, 0.2, 0.05, 1.0),  # 1 brown
        (0.9, 0.1, 0.2, 1.0),  # 2 red
        (0.1, 0.4, 0.9, 1.0),  # 3 blue
        (1.0, 1.0, 1.0, 1.0),  # 4 white
        (0.1, 0.7, 0.3, 1.0),  # 5 green
        (1.0, 0.5, 0.0, 1.0),  # 6 orange
    ]

    def solid(glyph, i):
        return {
            "Format": ot.PaintFormat.PaintGlyph,
            "Glyph": glyph,
            "Paint": {"Format": ot.PaintFormat.PaintSolid, "PaletteIndex": i, "Alpha": 1.0},
        }

    def vertical(glyph, bottom, top):
        return {
            "Format": ot.PaintFormat.PaintGlyph,
            "Glyph": glyph,
            "Paint": {
                "Format": ot.PaintFormat.PaintLinearGradient,
                "ColorLine": {
                    "ColorStop": [
                        {"StopOffset": 0.0, "PaletteIndex": bottom, "Alpha": 1.0},
                        {"StopOffset": 1.0, "PaletteIndex": top, "Alpha": 1.0},
                    ]
                },
                "x0": 0, "y0": -100, "x1": 0, "y1": 800, "x2": 900, "y2": -100,
            },
        }

    def layers(*paints):
        return {"Format": ot.PaintFormat.PaintColrLayers, "Layers": list(paints)}

    paints = {
        "face": layers(vertical("disc", 6, 0), solid("eyes", 1), solid("mouth", 1)),
        "heart": layers(solid("diamond", 2), solid("mouth", 4)),
        "check": layers(solid("square", 5), solid("digit", 4)),
        "white": layers(solid("square", 4), solid("mouth", 3)),
        "thumb": layers(solid("hand", 0), solid("mouth", 1)),
        "thumb_dark": layers(solid("hand", 1), solid("mouth", 0)),
        "tone": layers(solid("square", 1), solid("mouth", 0)),
        "man": layers(solid("disc", 3), solid("eyes", 4)),
        "woman": layers(solid("disc", 2), solid("eyes", 4)),
        "family": layers(solid("square", 0), solid("half", 3), solid("eyes", 4)),
        "keycap1": layers(solid("square", 3), solid("digit", 4)),
        "flag_fr": layers(solid("third", 3), solid("third2", 4), solid("third3", 2)),
    }
    for name in paints:
        glyphs[name] = drawn(lambda p: rect(p, 150, -100, 1050, 800))
    for name in ("one", "keycap", "ri_f", "ri_r", "ri_d", "ri_e"):
        glyphs[name] = drawn(lambda p: rect(p, 100, 0, 200, 600))
    cmap = {
        0x31: "one", 0x200D: "blank", 0x20E3: "keycap", 0xFE0F: "blank",
        0x1F600: "face", 0x2764: "heart", 0x2705: "check", 0x2B1C: "white",
        0x1F44D: "thumb", 0x1F3FF: "tone", 0x1F468: "man", 0x1F469: "woman",
        0x1F1EB: "ri_f", 0x1F1F7: "ri_r", 0x1F1E9: "ri_d", 0x1F1EA: "ri_e",
    }  # fmt: skip
    for c in SCREEN:
        if ord(c) >= 0x1F300 or c in "⭐⚠":
            cmap.setdefault(ord(c), "face")
    features = """
        feature ccmp {
            sub one blank keycap by keycap1;
            sub one keycap by keycap1;
            sub thumb tone by thumb_dark;
            sub man blank woman by family;
            sub ri_f ri_r by flag_fr;
        } ccmp;
    """
    advances = dict.fromkeys(glyphs, 1200) | {"blank": 0, "keycap": 0, "one": 500}
    advances |= dict.fromkeys(("ri_f", "ri_r", "ri_d", "ri_e"), 400)
    save(
        "TestEmoji.ttf", "SwiftPeek Test Emoji", 400, glyphs, cmap, advances, features,
        (paints, palette),
    )  # fmt: skip


def script(file, family, weight, chars, mark):
    """One glyph for all `chars`: a frame with `mark` in it, thick in bold; small punctuation."""
    t = 130 if weight > 400 else 60

    def frame(p):
        rect(p, 60, -60, 940, 820)
        polygon(p, [(60 + t, -60 + t), (940 - t, -60 + t), (940 - t, 820 - t), (60 + t, 820 - t)])
        mark(p, t)

    glyphs = {
        ".notdef": drawn(lambda p: rect(p, 100, 0, 900, 800)),
        "frame": drawn(frame),
        "stop": drawn(lambda p: rect(p, 80, -40, 280, 160)),
    }
    # Japanese has no simplified characters.
    chars = [c for c in chars if family[-8:] != "Japanese" or c not in "汉语们个换"]
    cmap = {ord(c): "stop" if c in "。、，" else "frame" for c in chars}
    save(file, family, weight, glyphs, cmap, {})


def line(p, t):  # Japanese: a horizontal line
    rect(p, 250, 380 - t // 2, 750, 380 + t // 2)


def cross(p, t):  # simplified Chinese: a cross
    line(p, t)
    rect(p, 500 - t // 2, 380 + t // 2, 500 + t // 2, 630)
    rect(p, 500 - t // 2, 130, 500 + t // 2, 380 - t // 2)


def bars(p, t):  # traditional Chinese: two lines
    rect(p, 250, 500, 750, 500 + t)
    rect(p, 250, 260 - t, 750, 260)


def dot(p, _):  # Korean: a disc
    disc(p, 500, 380, 170)


emoji()
# The kana and Han of the tests; 汉 is not Japanese, 漢 is in every font.
script("TestJapanese.ttf", "SwiftPeek Test Japanese", 400, "日本語漢直東京あいうえおかなカナ" + KANA + HAN, line)
script("TestJapanese-Bold.ttf", "SwiftPeek Test Japanese", 700, "日本語漢直東京あいうえおかなカナ" + KANA + HAN, line)
script("TestSimplified.ttf", "SwiftPeek Test Simplified", 400, "日本语语漢汉直京中文字你好" + HAN, cross)
script("TestTraditional.ttf", "SwiftPeek Test Traditional", 400, "日本語漢直東京中文字ㄅㄆ" + HAN, bars)
script("TestKorean.ttf", "SwiftPeek Test Korean", 400, "漢直한국어미리보기가나다라마바사" + HANGUL, dot)
