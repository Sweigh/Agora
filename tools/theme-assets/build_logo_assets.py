"""Theme assets cut from Agora's own logo (public/splash.png, the user's artwork).

usage: build_logo_assets.py <out_dir> [<preview_dir>]
- logo-medallion@2x.png: the round logo, for the nav's Settings button
- hourglass@2x.png: the winged hourglass (taskbar icon), beside "AGORA"
- scale@2x.png: the logo's balance scale, cut out by colour and re-tinted in
  the title bar's gold (keeping the logo's own shading), for either side of "AGORA"
"""
import os, sys
import numpy as np
from PIL import Image, ImageFilter

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
out = sys.argv[1]
prev = sys.argv[2] if len(sys.argv) > 2 else None
os.makedirs(out, exist_ok=True)
logo = Image.open(os.path.join(ROOT, "public", "splash.png")).convert("RGBA")


def save(img, name):
    img.save(os.path.join(out, name), optimize=True)
    print(f"{name:24s} {img.size[0]}x{img.size[1]}  {os.path.getsize(os.path.join(out, name)) // 1024} KB")


# ---- Medallion: the whole round logo, small -------------------------------
med = logo.resize((88, 88), Image.LANCZOS)   # 44 px displayed
save(med, "logo-medallion@2x.png")

# ---- Winged hourglass: the brand mark (the taskbar icon), in its own colours
ico = Image.open(os.path.join(ROOT, "src-tauri", "icons", "icon.ico"))
ico.size = max(ico.info.get("sizes") or [ico.size])
hg = ico.convert("RGBA")
hg = hg.crop(hg.getchannel("A").point(lambda a: 255 if a > 16 else 0).getbbox())
HH = 60                                       # 30 px displayed
hg = hg.resize((round(hg.width * HH / hg.height), HH), Image.LANCZOS)
save(hg, "hourglass@2x.png")

# ---- The balance scale ------------------------------------------------------
box = (118, 232, 212, 333)
crop = np.asarray(logo.crop(box).convert("RGB"), dtype=np.float32)
r, g, b = crop[..., 0], crop[..., 1], crop[..., 2]
light = (r + g + b) / 3.0


def smooth(x, lo, hi):
    t = np.clip((x - lo) / (hi - lo), 0, 1)
    return t * t * (3 - 2 * t)


# light, blue-dominant pixels are the scale; navy sky, gold column and the
# white stars are not
mask = smooth(light, 92, 125) * smooth(b - r, 30, 60) * smooth(g, 110, 140)
m = Image.fromarray((mask * 255).astype(np.uint8), "L")
m = m.filter(ImageFilter.MedianFilter(3))     # drop single stray pixels
mask = np.asarray(m, dtype=np.float32) / 255.0

# shading: the logo's own light/dark, mapped onto gold
v = np.clip((light - 95) / (225 - 95), 0, 1)
gold = np.array([224, 182, 104], dtype=np.float32)
col = gold[None, None, :] * (0.48 + 0.72 * v[..., None])
rgba = np.dstack([np.clip(col, 0, 255), mask * 255]).astype(np.uint8)
scale_img = Image.fromarray(rgba, "RGBA")
bbox = scale_img.getchannel("A").point(lambda a: 255 if a > 24 else 0).getbbox()
scale_img = scale_img.crop(bbox)
H = 52                                        # 26 px displayed
scale_img = scale_img.resize((round(scale_img.width * H / scale_img.height), H), Image.LANCZOS)
save(scale_img, "scale@2x.png")

if prev:
    os.makedirs(prev, exist_ok=True)
    c = Image.new("RGBA", (420, 140), (30, 25, 19, 255))
    big = scale_img.resize((scale_img.width * 2, scale_img.height * 2), Image.LANCZOS)
    c.alpha_composite(big, (10, 15))
    c.alpha_composite(scale_img, (200, 40))
    c.alpha_composite(med, (300, 26))
    c.convert("RGB").save(os.path.join(prev, "prev_logo_assets.jpg"), quality=92)
