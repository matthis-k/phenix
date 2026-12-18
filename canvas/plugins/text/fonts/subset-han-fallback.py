"""Build the portable Han fallback with fontTools (tested with 4.61.1)."""
import argparse
from fontTools import subset
from fontTools.ttLib import TTFont


def level_one_han():
    # GB2312 first-level (rows 16–55), not a one-off sample glyph.
    for row in range(0xB0, 0xD8):
        for column in range(0xA1, 0xFF):
            try:
                yield ord(bytes((row, column)).decode("gb2312"))
            except UnicodeDecodeError:
                continue


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("noto_sans_cjk_ttc")
    parser.add_argument("output_otf")
    args = parser.parse_args()
    font = TTFont(args.noto_sans_cjk_ttc, fontNumber=2, recalcTimestamp=False)
    if font["name"].getDebugName(6) != "NotoSansCJKsc-Regular":
        parser.error("TTC face 2 must be Noto Sans CJK SC Regular")
    codepoints = set(level_one_han())
    assert len(codepoints) == 3755
    assert codepoints <= set(font.getBestCmap())
    options = subset.Options()
    options.name_IDs = [0, 1, 2, 4, 6, 13, 14]
    options.hinting = False
    cutter = subset.Subsetter(options)
    cutter.populate(unicodes=codepoints)
    cutter.subset(font)
    names = {1: "Phenix Han Fallback", 4: "Phenix Han Fallback Regular", 6: "PhenixHanFallback-Regular"}
    for record in font["name"].names:
        if record.nameID in names:
            record.string = names[record.nameID]
    for top in font["CFF "].cff.topDictIndex:
        top.FullName = "Phenix Han Fallback Regular"
        top.FamilyName = "Phenix Han Fallback"
    font["CFF "].cff.fontNames = ["PhenixHanFallback-Regular"]
    font.save(args.output_otf)


if __name__ == "__main__":
    main()
