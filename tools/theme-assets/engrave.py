"""Turn scanned engravings (dark ink on paper) into tinted, transparent assets."""
import numpy as np
from PIL import Image, ImageFilter

GOLD = (222, 184, 112)      # gold leaf
BRONZE = (176, 128, 64)


def load(path):
    return Image.open(path).convert("L")


def ink_alpha(gray: Image.Image, lo_pct=4, hi_pct=88, floor=0.12, thicken=0) -> np.ndarray:
    """0..1 ink coverage: paper -> 0, ink -> 1, paper speckle suppressed."""
    if thicken:
        gray = gray.filter(ImageFilter.MinFilter(thicken))  # dark lines grow
    g = np.asarray(gray, dtype=np.float32)
    ink, paper = np.percentile(g, lo_pct), np.percentile(g, hi_pct)
    a = (paper - g) / max(1.0, paper - ink)
    a = np.clip((a - floor) / (1 - floor), 0, 1)
    return a


def period(alpha: np.ndarray, axis: int, lo: int, hi: int) -> int:
    """Repeat length of a band along `axis` (autocorrelation of the profile)."""
    prof = alpha.mean(axis=1 - axis)
    prof = prof - prof.mean()
    best, best_p = -1e9, lo
    for p in range(lo, hi + 1):
        c = float(np.dot(prof[:-p], prof[p:]) / (len(prof) - p))
        if c > best:
            best, best_p = c, p
    return best_p


def tint(alpha: np.ndarray, color=GOLD, max_alpha=1.0) -> Image.Image:
    h, w = alpha.shape
    rgba = np.zeros((h, w, 4), dtype=np.uint8)
    rgba[..., 0], rgba[..., 1], rgba[..., 2] = color
    rgba[..., 3] = np.clip(alpha * 255 * max_alpha, 0, 255).astype(np.uint8)
    return Image.fromarray(rgba, "RGBA")


def resize_alpha(alpha: np.ndarray, size) -> np.ndarray:
    im = Image.fromarray((alpha * 255).astype(np.uint8), "L").resize(size, Image.LANCZOS)
    return np.asarray(im, dtype=np.float32) / 255.0


def preview(rgba_tiles, out, bg=(22, 19, 15), size=(900, 160), repeat="x"):
    """Lay an asset out (tiled along x or y, or once) on a dark stone colour."""
    canvas = Image.new("RGBA", size, bg + (255,))
    t = rgba_tiles
    if repeat == "x":
        y = (size[1] - t.height) // 2
        for x in range(0, size[0], t.width):
            canvas.alpha_composite(t, (x, y))
    elif repeat == "y":
        x = (size[0] - t.width) // 2
        for y in range(0, size[1], t.height):
            canvas.alpha_composite(t, (x, y))
    else:
        canvas.alpha_composite(t, ((size[0] - t.width) // 2, (size[1] - t.height) // 2))
    canvas.convert("RGB").save(out, quality=90)
