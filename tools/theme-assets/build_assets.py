"""Build Agora's Greek key frieze (frieze-key@2x.png) from its source.

usage: build_assets.py <scratchpad> <out_dir>
Source (see CREDITS in the out dir):
  p40.jpg  Speltz, "Styles of Ornament" (1910), Greek Ornament plate 21 (public domain)

The Classic theme's other art (marble, granite, egg-and-dart, palmettes, the
upright key band, the column parts) was built here too; it was removed with
that theme on Dec 4 2026. See git history for those sections.
"""
import os, sys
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
preview(key, os.path.join(prev, "prev_key.jpg"), size=(900, 40))
