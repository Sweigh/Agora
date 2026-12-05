"""Build Agora Light's artwork from the dark theme's (no new sources).

usage: python tools/theme-assets/build_light_assets.py [assets_dir]
       (default: src/assets/agora)

Needs only Pillow. Reads the frieze built by build_assets.py and writes
frieze-key-ink@2x.png: the same alpha (the engraving's shape) in deep bronze
ink, since pale gold disappears on cream. (The light marble and the other inked
engravings went with the Classic theme, Dec 4 2026.)
"""
import os
import sys

from PIL import Image

ASSETS = sys.argv[1] if len(sys.argv) > 1 else os.path.join("src", "assets", "agora")

ENGRAVINGS = ["frieze-key@2x.png"]
INK = (112, 78, 36)  # deep bronze: 4.9:1 on the cream surfaces as solid lines


def build_engravings():
    for name in ENGRAVINGS:
        src = Image.open(os.path.join(ASSETS, name)).convert("RGBA")
        alpha = src.getchannel("A")
        out = Image.new("RGBA", src.size, INK + (0,))
        out.putalpha(alpha)
        new_name = name.replace("@2x", "-ink@2x")
        out.save(os.path.join(ASSETS, new_name), optimize=True)
        print(f"{new_name:24s} {src.size[0]}x{src.size[1]}")


if __name__ == "__main__":
    build_engravings()
