# Draws the app icon: a grey glass tile with two yellow rectangle eyes.
# Writes res/settpixel.ico (every size Windows asks for, each drawn on its
# own so small ones stay crisp).
#
#   python scripts/make-icon.py
import os

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
SS = 8  # supersampling

TOP = (118, 123, 132)
BOTTOM = (62, 66, 74)
EYE = (255, 209, 59)
EYE_SHADE = (240, 184, 32)


def lerp(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def draw(size):
    n = size * SS
    pad = max(1, round(size * 0.06)) * SS if size >= 24 else SS // 2
    tile = (pad, pad, n - pad, n - pad)
    w = tile[2] - tile[0]
    radius = round(w * 0.24)

    # Diagonal grey gradient, clipped to the rounded tile.
    grad = Image.new("RGBA", (n, n))
    px = grad.load()
    for y in range(n):
        for x in range(n):
            px[x, y] = lerp(TOP, BOTTOM, (x + y) / (2 * n)) + (255,)
    mask = Image.new("L", (n, n), 0)
    ImageDraw.Draw(mask).rounded_rectangle(tile, radius, fill=255)
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    img.paste(grad, (0, 0), mask)

    # Soft glass sheen on the top half.
    sheen = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sheen)
    half = tile[1] + w // 2
    for y in range(tile[1], half):
        a = round(40 * (1 - (y - tile[1]) / (half - tile[1])))
        sd.line([(tile[0], y), (tile[2], y)], fill=(255, 255, 255, a))
    clipped = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    clipped.paste(sheen, (0, 0), mask)
    img = Image.alpha_composite(img, clipped)

    # Two yellow rounded rectangles as eyes, side by side.
    d = ImageDraw.Draw(img)
    eye_w = round(w * 0.20)
    eye_h = round(w * 0.42)
    eye_r = max(round(eye_w * 0.34), SS)
    gap = round(w * 0.13)
    cx, cy = tile[0] + w // 2, tile[1] + round(w * 0.52)
    left_x = cx - gap // 2 - eye_w
    right_x = cx + gap // 2
    top_y = cy - eye_h // 2
    for x in (left_x, right_x):
        d.rounded_rectangle((x, top_y, x + eye_w, top_y + eye_h), eye_r, fill=EYE + (255,))
        # A slightly darker lower edge gives the eyes depth.
        lip = max(round(eye_h * 0.16), SS)
        d.rounded_rectangle((x, top_y + eye_h - lip - eye_r // 2, x + eye_w, top_y + eye_h), eye_r, fill=EYE_SHADE + (255,))
        d.rounded_rectangle((x, top_y, x + eye_w, top_y + eye_h), eye_r, outline=EYE + (255,), width=max(round(eye_w * 0.10), SS))
    return img.resize((size, size), Image.LANCZOS)


def main():
    frames = [draw(s) for s in ICO_SIZES]
    frames[-1].save(os.path.join(ROOT, "res", "settpixel.ico"), sizes=[(s, s) for s in ICO_SIZES], append_images=frames[:-1])
    print("icon written:", ICO_SIZES)


if __name__ == "__main__":
    main()
