"""Writes the faces quillmark-pdf embeds where a form value leaves Windows-1252:
Google Fonts' Arimo, Tinos and Cousine, whose advances match Helvetica, Times
and Courier.

Run by hand to update them, with `pip install fonttools`. Kept: the Regular
weight's Latin, Greek and Cyrillic letters, punctuation, currency signs and
arrows. Dropped: hinting and layout tables, which a form value is set without,
and every script that needs shaping or runs right to left."""

import io
import pathlib
import urllib.request

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

SOURCE = "https://raw.githubusercontent.com/google/fonts/main/ofl"
LICENCES = "https://raw.githubusercontent.com/googlefonts"
OUT = pathlib.Path(__file__).resolve().parent.parent / "crates/quillmark-pdf/src/fonts"
BLOCKS = [
    (0x20, 0x7E), (0xA0, 0x24F), (0x2B0, 0x52F), (0x1E00, 0x1FFF),
    (0x2010, 0x2027), (0x202F, 0x205F), (0x2070, 0x22FF),
]


def fetch(url):
    with urllib.request.urlopen(url) as response:
        return response.read()


def load(data):
    return TTFont(io.BytesIO(data), lazy=False, recalcTimestamp=False)


for family, file in {
    "Arimo": "Arimo%5Bwght%5D.ttf",
    "Tinos": "Tinos-Regular.ttf",
    "Cousine": "Cousine-Regular.ttf",
}.items():
    folder = f"{SOURCE}/{family.lower()}"
    font = load(fetch(f"{folder}/{file}"))
    if "fvar" in font:
        font = instancer.instantiateVariableFont(font, {"wght": 400})
    options = subset.Options(
        hinting=False, layout_features=[], name_IDs=["*"], notdef_outline=True
    )
    options.drop_tables += ["Debg", "GDEF", "GPOS", "GSUB", "STAT", "gasp", "meta"]
    subsetter = subset.Subsetter(options)
    subsetter.populate(
        unicodes=[u for u in font.getBestCmap() if any(lo <= u <= hi for lo, hi in BLOCKS)]
    )
    subsetter.subset(font)
    font.save(OUT / f"{family}-Regular.ttf")
    licence = fetch(f"{LICENCES}/{family.lower()}/main/OFL.txt").decode().replace("\r\n", "\n")
    (OUT / f"{family}-OFL.txt").write_text(licence)
