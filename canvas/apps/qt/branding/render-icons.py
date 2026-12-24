#!/usr/bin/env python3
"""Regenerate launcher assets from the transparent, native Canvas export."""
from pathlib import Path
from math import hypot

from PIL import Image, ImageColor, ImageDraw

HERE = Path(__file__).resolve().parent
RES = HERE.parent / "android" / "res"
NAVY = "#131d30"
BIRD = Image.open(HERE / "canvas-brush.png").convert("RGBA")
BIRD = BIRD.crop(BIRD.getchannel("A").getbbox())


def centered_bird(size, extent):
    scale = extent / max(BIRD.size)
    bird = BIRD.resize(tuple(round(dim * scale) for dim in BIRD.size), Image.Resampling.LANCZOS)
    output = Image.new("RGBA", (size, size))
    output.alpha_composite(bird, ((size - bird.width) // 2, (size - bird.height) // 2))
    return output


def icon_tile(size):
    tile = Image.new("RGBA", (size, size))
    inset = size // 32
    ImageDraw.Draw(tile).rounded_rectangle(
        (inset, inset, size - inset - 1, size - inset - 1), radius=size // 5, fill=NAVY
    )
    tile.alpha_composite(centered_bird(size, round(size * .77)))
    return tile


def main():
    tile = icon_tile(512)
    tile.save(HERE / "phenix-canvas.png", optimize=True)
    tile.save(
        HERE / "phenix-canvas.ico", sizes=[(i, i) for i in (16, 24, 32, 48, 64, 128, 256)]
    )
    icon_tile(192).save(RES / "mipmap-xxxhdpi" / "phenix_canvas.png", optimize=True)

    # Adaptive layers are 108 dp. Leave the entire mark inside the
    # 66 dp safety circle; the launcher owns the background mask.
    mask = BIRD.getchannel("A")
    radius = max(
        hypot(x + .5 - BIRD.width / 2, y + .5 - BIRD.height / 2)
        for y in range(BIRD.height)
        for x in range(BIRD.width)
        if mask.getpixel((x, y)) > 8
    )
    extent = int(127 * max(BIRD.size) / radius)
    centered_bird(432, extent).save(
        RES / "mipmap-xxxhdpi" / "phenix_canvas_foreground.png", optimize=True
    )
    r, g, b = ImageColor.getrgb(NAVY)
    (RES / "values" / "phenix_canvas_icon.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<resources>\n'
        f'    <color name="phenix_canvas_icon_background">#{r:02X}{g:02X}{b:02X}</color>\n'
        '</resources>\n', encoding="utf-8"
    )


if __name__ == "__main__":
    main()
