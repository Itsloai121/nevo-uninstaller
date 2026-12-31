"""Draws NEVO's icon: a cream N on an espresso square. Its right leg breaks into crumbs, like a program that goes away."""

import sys
from pathlib import Path

from PIL import Image, ImageDraw

BIG = 1024
TOP, BOTTOM, CREAM, CARAMEL = (122, 74, 36), (58, 34, 20), (250, 240, 226), (222, 160, 92)


def draw(size: int) -> Image.Image:
    s = BIG / 256
    colours = Image.new("RGBA", (BIG, BIG))
    pen = ImageDraw.Draw(colours)
    for y in range(BIG):
        t = y / BIG
        pen.line([(0, y), (BIG, y)], fill=(*(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM)), 255))
    mask = Image.new("L", (BIG, BIG))
    ImageDraw.Draw(mask).rounded_rectangle([6 * s, 6 * s, 250 * s, 250 * s], radius=58 * s, fill=255)
    image = Image.new("RGBA", (BIG, BIG))
    image.paste(colours, mask=mask)
    pen = ImageDraw.Draw(image)
    box = lambda x, y, w, h, r, c: pen.rounded_rectangle([x * s, y * s, (x + w) * s, (y + h) * s], radius=r * s, fill=c)
    left, top, right, bottom, w = 62, 62, 194, 194, 34
    box(left, top, w, bottom - top, 7, CREAM)
    pen.polygon([(x * s, y * s) for x, y in ((left, top + 4), (left + 8, top), (left + w + 4, top), (right, bottom - 4), (right - 8, bottom), (right - w - 4, bottom))], fill=CREAM)
    if size <= 24:                                         # crumbs would only be dirt at this size
        box(right - w, top + 44, w, bottom - top - 44, 7, CREAM)
        box(right - w + 4, top, 26, 26, 6, CARAMEL)
    else:
        box(right - w, top + 66, w, bottom - top - 66, 7, CREAM)
        for x, y, side, colour in ((right - w, 100, 21, CREAM), (right - 9, 106, 13, CARAMEL), (right - w + 7, 72, 16, CARAMEL), (right - 4, 80, 13, CREAM), (right - w - 8, 80, 9, CREAM), (right - 14, 56, 11, CREAM), (right + 10, 60, 7, CARAMEL)):
            box(x, y, side, side, side / 4, colour)
    return image.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    folder = Path(__file__).resolve().parents[1] / "app" / "assets"
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    pictures = [draw(x) for x in sizes]
    pictures[-1].save(folder / "nevo.ico", append_images=pictures[:-1], sizes=[(x, x) for x in sizes])
    pictures[-1].save(folder / "nevo.png")
    if len(sys.argv) > 1:                                  # one picture with all sizes, to look at
        sheet = Image.new("RGBA", (900, 280), (240, 240, 240, 255))
        x = 10
        for p in reversed(pictures):
            sheet.paste(p, (x, 10), p)
            x += p.width + 14
        sheet.save(sys.argv[1])
