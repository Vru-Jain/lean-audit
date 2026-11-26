"""Subset the report fonts to Latin, Greek and the maths blocks, rename them (OFL reserved names), write woff2."""
import sys
from fontTools import subset
from fontTools.ttLib import TTFont

RANGES = [(0x20, 0x7E), (0xA0, 0x17F), (0x300, 0x36F), (0x370, 0x3FF), (0x2000, 0x218F), (0x2190, 0x23FF),
          (0x25A0, 0x25FF), (0x27C0, 0x27EF), (0x2980, 0x2AFF), (0xFB00, 0xFB06), (0x1D400, 0x1D7FF)]
src_dir, out_dir = sys.argv[1], sys.argv[2]
jobs = [("JuliaMono-Regular.woff2", "LeanAuditMono", "Regular", "mono.woff2"),
        ("STIXTwoText-wght.ttf", "LeanAuditSerif", "Regular", "serif.woff2"),
        ("STIXTwoText-Italic-wght.ttf", "LeanAuditSerif", "Italic", "serif-italic.woff2")]
for src, family, style, out in jobs:
    font = TTFont(f"{src_dir}/{src}")
    opts = subset.Options()
    opts.flavor = "woff2"
    opts.layout_features = ["*"]
    opts.name_IDs = ["*"]
    s = subset.Subsetter(opts)
    s.populate(unicodes=[c for a, b in RANGES for c in range(a, b + 1)])
    s.subset(font)
    for rec in font["name"].names:
        if rec.nameID in (1, 16):
            rec.string = family
        elif rec.nameID in (4,):
            rec.string = f"{family} {style}"
        elif rec.nameID in (6,):
            rec.string = f"{family}-{style}"
        elif rec.nameID in (3,):
            rec.string = f"{family}-{style}-subset"
    font.flavor = "woff2"
    font.save(f"{out_dir}/{out}")
    print(out, "glyphs", len(font.getGlyphOrder()))
