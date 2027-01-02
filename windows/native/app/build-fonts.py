import re
import sys
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.merge import Merger
from fontTools.misc.transform import Transform
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

HERE = Path(__file__).resolve().parent
UI = HERE.parents[2] / "desktop" / "app" / "ui"
OUT = HERE / "fonts"
EM = 960
ASCENT = 1.015
DESCENT = 0.315
FIRST = 0xE000
ONLY_HERE = [
    (
        "volume-off",
        "M792-56 671-177q-25 16-53 27.5T560-131v-82q14-5 27.5-10t25.5-12L480-368v208L280-360H120v-240h128L56-792l56-56 736 736-56 56Z"
        "m-8-232-58-58q17-31 25.5-65t8.5-70q0-94-55-168T560-749v-82q124 28 202 125.5T840-481q0 53-14.5 102T784-288Z"
        "M650-422l-90-90v-130q47 22 73.5 66t26.5 96q0 15-2.5 29.5T650-422Z"
        "M480-592 376-696l104-104v208Z"
        "m-80 238v-94l-72-72H200v80h114l86 86Z",
    ),
]


def rename(font, family):
    names = font["name"]
    names.names = [entry for entry in names.names if entry.nameID in (0, 13, 14)]
    for name_id, value in {1: family, 2: "Regular", 3: family, 4: family, 5: "Version 1", 6: family.replace(" ", "")}.items():
        names.setName(value, name_id, 3, 1, 0x409)
    font["OS/2"].usWeightClass = 400
    font["OS/2"].fsSelection = (font["OS/2"].fsSelection & ~0x21) | 0x40
    font["head"].macStyle = 0
    if "STAT" in font:
        del font["STAT"]


def settle(font):
    em = font["head"].unitsPerEm
    ascent, descent = round(em * ASCENT), round(em * DESCENT)
    lines, windows = font["hhea"], font["OS/2"]
    lines.ascent, lines.descent, lines.lineGap = ascent, -descent, 0
    windows.sTypoAscender, windows.sTypoDescender, windows.sTypoLineGap = ascent, -descent, 0
    windows.usWinAscent, windows.usWinDescent = ascent, descent


def text_font(prefix, subsets, weight, family, work):
    parts = []
    for subset in subsets:
        font = TTFont(UI / "fonts" / f"{prefix}-{subset}-wght-normal.woff2")
        font = instantiateVariableFont(font, {"wght": weight})
        font.flavor = None
        for table in ("GSUB", "GPOS", "GDEF", "HVAR", "MVAR", "avar"):
            if table in font and (table != "GPOS" or subset != "latin"):
                del font[table]
        path = work / f"{family}-{subset}.ttf".replace(" ", "")
        font.save(path)
        parts.append(str(path))
    merged = Merger().merge(parts)
    rename(merged, family)
    settle(merged)
    merged.save(OUT / f"{family.replace(' ', '')}.ttf")


def icon_font():
    page = (UI / "index.html").read_text()
    symbols = re.findall(r'<symbol id="i-([\w-]+)" viewBox="0 -960 960 960"[^>]*><path d="([^"]+)"/></symbol>', page)
    glyphs = {".notdef": TTGlyphPen(None).glyph()}
    codes = {}
    for index, (name, path) in enumerate(symbols + ONLY_HERE):
        pen = TTGlyphPen(None)
        parse_path(path, TransformPen(Cu2QuPen(pen, 0.5), Transform(1, 0, 0, -1, 0, 0)))
        glyphs[name] = pen.glyph()
        codes[FIRST + index] = name
    builder = FontBuilder(EM, isTTF=True)
    builder.setupGlyphOrder(list(glyphs))
    builder.setupCharacterMap(codes)
    builder.setupGlyf(glyphs)
    table = builder.font["glyf"]
    builder.setupHorizontalMetrics({name: (EM, getattr(table[name], "xMin", 0) or 0) for name in glyphs})
    builder.setupHorizontalHeader(ascent=EM, descent=0)
    builder.setupNameTable({"familyName": "Tether Icons", "styleName": "Regular"})
    builder.setupOS2(sTypoAscender=EM, sTypoDescender=0, sTypoLineGap=0, usWinAscent=EM, usWinDescent=0)
    builder.setupPost()
    builder.save(OUT / "TetherIcons.ttf")
    lines = [
        f'pub const {name.upper().replace("-", "_")}: &str = "\\u{{{code:x}}}";' for code, name in codes.items()
    ]
    (HERE / "src" / "glyphs.rs").write_text("\n".join(lines) + "\n")


def main():
    work = Path(sys.argv[1])
    OUT.mkdir(exist_ok=True)
    inter = ["latin", "latin-ext", "greek", "cyrillic"]
    for weight, name in [(400, "Tether Text"), (500, "Tether Firm"), (600, "Tether Strong")]:
        text_font("inter", inter, weight, name, work)
    text_font("red-hat-mono", ["latin", "latin-ext"], 400, "Tether Mono", work)
    icon_font()


main()
