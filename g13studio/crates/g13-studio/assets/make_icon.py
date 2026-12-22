"""Builds assets/g13studio.ico, g13studio.icns for the Mac app (and icon.png; a preview sheet if given a path) from the traced G13 in g13.png.

A navy rounded tile holding the G13 in cyan with its LCD lit. Big sizes keep the
key lines; 16-24 px use the plain silhouette so it stays readable in the tray.
Needs Pillow. Run: python assets/make_icon.py
"""
import sys
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFilter

HERE = Path(__file__).parent
ART = Image.open(HERE / "g13.png").convert("RGBA")
LCD = (207, 38, 213, 64)  # x, y, w, h in g13.png
STICK_RING = (515, 499, 81, 87)

S = 1024  # supersampled canvas


def lerp(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def vgrad(w, h, top, bottom):
    g = Image.new("RGBA", (w, h))
    d = ImageDraw.Draw(g)
    for y in range(h):
        d.line([(0, y), (w, y)], fill=lerp(top, bottom, y / max(1, h - 1)) + (255,))
    return g


def render(detail: bool) -> Image.Image:
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    r = round(S * 0.22)
    pad = round(S * 0.02)
    tile = Image.new("L", (S, S), 0)
    ImageDraw.Draw(tile).rounded_rectangle([pad, pad, S - pad, S - pad], r, fill=255)
    img.paste(vgrad(S, S, (0x1A, 0x24, 0x33), (0x09, 0x0D, 0x13)), (0, 0), tile)
    # Thin cyan rim.
    rim = Image.new("L", (S, S), 0)
    ImageDraw.Draw(rim).rounded_rectangle([pad, pad, S - pad, S - pad], r, outline=255, width=round(S * 0.012))
    img.paste((0x22, 0xC8, 0xEE, 90), (0, 0), rim)

    # Device, scaled to fit.
    body = ART.getchannel("R").point(lambda v: 255 if v > 128 else 0)
    lines = ART.getchannel("G")
    box = body.getbbox()
    body, lines = body.crop(box), lines.crop(box)
    bw, bh = body.size
    k = (S * (0.80 if detail else 0.86)) / bh
    w, h = round(bw * k), round(bh * k)
    ox, oy = (S - w) // 2, (S - h) // 2 + round(S * 0.01)
    body = body.resize((w, h), Image.LANCZOS)
    lines = lines.resize((w, h), Image.LANCZOS)

    glow = Image.new("L", (S, S), 0)
    glow.paste(body, (ox, oy))
    glow = glow.filter(ImageFilter.GaussianBlur(S * 0.03)).point(lambda v: v * 0.55)
    img.paste((0x22, 0xC8, 0xEE, 255), (0, 0), glow)

    fill = vgrad(w, h, (0x5C, 0xE1, 0xFF), (0x0B, 0x86, 0xA8))
    if detail:
        # Key lines from the drawing, thickened, as dark grooves.
        groove = lines.filter(ImageFilter.MaxFilter(9)).point(lambda v: min(255, v * 2))
        dark = Image.new("RGBA", (w, h), (0x0B, 0x22, 0x30, 255))
        fill = Image.composite(dark, fill, groove)
    img.paste(fill, (ox, oy), body)

    def rect(rx, ry, rw, rh):
        return [ox + (rx - box[0]) * k, oy + (ry - box[1]) * k, ox + (rx + rw - box[0]) * k, oy + (ry + rh - box[1]) * k]

    d = ImageDraw.Draw(img)
    # Lit LCD.
    x0, y0, x1, y1 = rect(*LCD)
    grow = 0 if detail else S * 0.03
    d.rounded_rectangle([x0 - grow, y0 - grow, x1 + grow, y1 + grow], round(S * 0.012), fill=(0x06, 0x14, 0x1C, 255))
    m = S * 0.012
    d.rounded_rectangle([x0 - grow + m, y0 - grow + m, x1 + grow - m, y1 + grow - m], round(S * 0.006), fill=(0xD8, 0xFA, 0xFF, 255))
    # Stick.
    x0, y0, x1, y1 = rect(*STICK_RING)
    d.ellipse([x0, y0, x1, y1], fill=(0x0B, 0x22, 0x30, 255))
    c = ((x0 + x1) / 2, (y0 + y1) / 2)
    rr = (x1 - x0) * 0.28
    d.ellipse([c[0] - rr, c[1] - rr, c[0] + rr, c[1] + rr], fill=(0xD8, 0xFA, 0xFF, 255))
    return img


def save_icns(big, small):
    """Mac icons leave a margin around the tile, so they match the others in the Dock."""
    def mac(img, s):
        inner = round(s * 0.84)
        out = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        out.paste(img.resize((inner, inner), Image.LANCZOS), ((s - inner) // 2,) * 2)
        return out
    frames = [mac(small if s <= 32 else big, s) for s in (1024, 512, 256, 128, 64, 32, 16)]
    frames[0].save(HERE / "g13studio.icns", append_images=frames[1:])


def main():
    big, small = render(True), render(False)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    frames = [(small if s <= 24 else big).resize((s, s), Image.LANCZOS) for s in sizes]
    frames[-1].save(HERE / "g13studio.ico", sizes=[(s, s) for s in sizes], append_images=frames[:-1])
    big.resize((256, 256), Image.LANCZOS).save(HERE / "icon.png")
    save_icns(big, small)
    # Preview sheet on dark and light.
    sheet = Image.new("RGBA", (sum(sizes) + 10 * len(sizes) + 10, 2 * 266), (0, 0, 0, 0))
    ImageDraw.Draw(sheet).rectangle([0, 0, sheet.width, 266], fill=(32, 32, 32, 255))
    ImageDraw.Draw(sheet).rectangle([0, 266, sheet.width, 532], fill=(243, 243, 243, 255))
    x = 10
    for s, f in zip(sizes, frames):
        sheet.alpha_composite(f, (x, 5))
        sheet.alpha_composite(f, (x, 271))
        x += s + 10
    if len(sys.argv) > 1:
        sheet.save(sys.argv[1])


if __name__ == "__main__":
    main()
