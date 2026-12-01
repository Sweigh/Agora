"""Build Agora's theme assets from the downloaded sources.

usage: build_assets.py <scratchpad> <out_dir>
Sources (see CREDITS in the out dir):
  p40.jpg  Speltz, "Styles of Ornament" (1910), Greek Ornament plate 21 (public domain)
  Marble016_2K-JPG_Color.jpg  ambientCG Marble016 (CC0)
"""
import os, sys
import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(__file__))
from engrave import load, ink_alpha, period, tint, resize_alpha, preview, GOLD, BRONZE

sp, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)
prev = os.path.join(sp, "art_out")
os.makedirs(prev, exist_ok=True)
plate = load(os.path.join(sp, "art_dl/full/p40.jpg"))
GOLD_DEEP = (204, 160, 90)


def save(img, name):
    img.save(os.path.join(out, name), optimize=True)
    print(f"{name:22s} {img.size[0]}x{img.size[1]}  {os.path.getsize(os.path.join(out, name)) // 1024} KB")


# ---- Greek key frieze (plate border), seamless along x ---------------------
band = plate.crop((300, 122, 1600, 178))
a = ink_alpha(band)
P = period(a, axis=1, lo=40, hi=90)
cols = a.mean(axis=0)
x0 = min(range(20, 20 + P), key=lambda x: cols[x])
tile = a[:, x0:x0 + P]
H = 26
key = tint(resize_alpha(tile, (round(P * H / tile.shape[0]), H)), GOLD)
save(key, "frieze-key@2x.png")
# Same band turned upright, for the nav panel's edge (seamless along y)
save(key.transpose(Image.ROTATE_270), "frieze-key-v@2x.png")
preview(key, os.path.join(prev, "prev_key.jpg"), size=(900, 40))

# ---- Egg-and-dart moulding, seamless along x (clean part right of the crack)
egg_band = plate.crop((1345, 425, 1800, 600))
ea = ink_alpha(egg_band)
EP = period(ea, axis=1, lo=70, hi=140)
ecols = ea.mean(axis=0)
ex0 = min(range(5, 5 + EP), key=lambda x: ecols[x])
etile = ea[:, ex0:ex0 + EP]
EH = 28
egg = tint(resize_alpha(etile, (round(EP * EH / etile.shape[0]), EH)), GOLD_DEEP)
save(egg, "egg-dart@2x.png")
preview(egg, os.path.join(prev, "prev_egg.jpg"), size=(900, 40))
print("egg period", EP, "key period", P)

# ---- Ionic capital (fig. 1), 112 px wide @2x (the 56 px nav rail) -----------
cap_a = ink_alpha(plate.crop((45, 195, 662, 560)))
cap_a[525 - 195:, 135 - 45:182 - 45] = 0     # the plate's figure label "1."
cap_a[:, : 54 - 45] = 0                          # a sliver of the plate border
cw = 112
cap = tint(resize_alpha(cap_a, (cw, round(cw * cap_a.shape[0] / cap_a.shape[1]))), GOLD_DEEP)
save(cap, "capital@2x.png")
scale = cw / cap_a.shape[1]

# ---- Fluted shaft: fig. 1's own fluting, right under the capital, so the
# column continues at exactly the capital's neck width. Seamless along y.
SH, K = 90, 24
SX0 = 200
sa = ink_alpha(plate.crop((SX0, 566, 548, 566 + SH + K)))
sa[610 - 566:656 - 566, : 208 - SX0] = 0     # a stray mark beside the shaft
t = sa[:SH].copy()
for i in range(K):            # crossfade the top into what follows the bottom
    w = i / K
    t[i] = sa[i] * w + sa[SH + i] * (1 - w)
shaft = tint(resize_alpha(t, (round(t.shape[1] * scale), round(SH * scale))), GOLD_DEEP)
save(shaft, "shaft@2x.png")
preview(shaft, os.path.join(prev, "prev_shaft.jpg"), size=(200, 300), repeat="y")

# ---- Base with guilloche (fig. 4), fitted to the rail width ----------------
ba = ink_alpha(plate.crop((28, 985, 694, 1215)))
ba[:, : 37 - 28] = 0                             # a sliver of the plate border
base = tint(resize_alpha(ba, (cw, round(cw * ba.shape[0] / ba.shape[1]))), GOLD_DEEP)
save(base, "base@2x.png")

# ---- Antefix palmette (fig. 11), for the title -----------------------------
PX0, PY0 = 78, 2352                          # clear of the plate border and coin 16
pa = ink_alpha(plate.crop((PX0, PY0, 462, 2790)), floor=0.24)
pa[: 2470 - PY0, 372 - PX0:] = 0          # the plate's figure number "11."
pa[pa < 0.08] = 0
PH = 52
palm = tint(resize_alpha(pa, (round(PH * pa.shape[1] / pa.shape[0]), PH)), GOLD)
save(palm, "palmette@2x.png")

# ---- Column preview: capital + shaft + base, as the rail will show it ------
col = Image.new("RGBA", (cw, 700), (24, 20, 16, 255))
col.alpha_composite(cap, (0, 0))
sx = (cw - shaft.width) // 2
faint = shaft.copy()
faint.putalpha(faint.getchannel("A").point(lambda v: int(v * 0.35)))
for y in range(cap.height, 700 - base.height, shaft.height):
    col.alpha_composite(faint, (sx, y))
col.alpha_composite(base, (0, 700 - base.height))
col.convert("RGB").save(os.path.join(prev, "prev_column.jpg"), quality=90)

# ---- Granite grain: a transparent overlay for sections and rows ----------
# Only the stone's light/dark speckle is kept (as light or dark pixels with a
# little alpha), so it textures any surface colour, incl. tier highlights.
gr = Image.open(os.path.join(sp, "art_dl/acg/Granite001A/Granite001A_1K-JPG_Color.jpg")).convert("L")
gr = gr.resize((512, 512), Image.LANCZOS)          # still seamless
g = np.asarray(gr, dtype=np.float32)
from PIL import ImageFilter
local = np.asarray(gr.filter(ImageFilter.GaussianBlur(12)), dtype=np.float32)
d = (g - local) / (np.std(g - local) + 1e-6)
light = np.clip(d / 2.6, 0, 1)
dark = np.clip(-d / 2.6, 0, 1)
rgba = np.zeros((512, 512, 4), dtype=np.uint8)
is_light = light >= dark
rgba[..., 0] = np.where(is_light, 255, 0)
rgba[..., 1] = np.where(is_light, 236, 0)
rgba[..., 2] = np.where(is_light, 196, 0)
rgba[..., 3] = np.clip(np.where(is_light, light * 0.16, dark * 0.30) * 255, 0, 255).astype(np.uint8)
grain = Image.fromarray(rgba, "RGBA")
grain.save(os.path.join(out, "granite-grain.webp"), quality=58, method=6)
print(f"{'granite-grain.webp':22s} 512x512  {os.path.getsize(os.path.join(out, 'granite-grain.webp')) // 1024} KB")
demo = Image.new("RGBA", (900, 300), (34, 28, 20, 255))
for x in range(0, 900, 512):
    for y in range(0, 300, 512):
        demo.alpha_composite(grain, (x, y))
demo.convert("RGB").save(os.path.join(prev, "prev_granite.jpg"), quality=90)

# ---- Stone: CC0 black marble, warmed and darkened --------------------------
m = Image.open(os.path.join(sp, "art_dl/acg/Marble016/Marble016_2K-JPG_Color.jpg")).convert("RGB")
m = m.resize((1600, 1600), Image.LANCZOS)
arr = np.asarray(m, dtype=np.float32) / 255.0
lum = arr @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
lo, hi = np.percentile(lum, 2), np.percentile(lum, 99.7)
v = np.clip((lum - lo) / (hi - lo), 0, 1)
base_col = np.array([15, 13, 11], dtype=np.float32)
vein_col = np.array([128, 104, 72], dtype=np.float32)
stone = base_col + (v[..., None] ** 1.35) * (vein_col - base_col) * 0.55
stone_img = Image.fromarray(np.clip(stone, 0, 255).astype(np.uint8), "RGB")
stone_img.save(os.path.join(out, "stone.jpg"), quality=78, optimize=True, progressive=True)
print(f"{'stone.jpg':22s} 1600x1600  {os.path.getsize(os.path.join(out, 'stone.jpg')) // 1024} KB")
stone_img.crop((0, 0, 900, 600)).save(os.path.join(prev, "prev_stone.jpg"), quality=88)
