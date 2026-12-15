#!/usr/bin/env python3
"""Build a small N64-style RGBA texture from a text pixel grid.

  python3 make_texture.py face.json --out face.png [--preview face_preview.png]

face.json:
  {"palette": {".": null, "k": [20,14,10], "w": [255,255,255], "b": [40,90,200]},
   "rows": ["................................", ...]}     # 32 rows of 32 chars

"." (or any key mapped to null) is transparent. Keep a 1-pixel transparent
border. Use 16 colours or fewer. The grid is drawn exactly where the
decal_anchor frame lands on the model: row 0 = top of the frame.
"""
import argparse
import json
import sys

import numpy as np
from PIL import Image


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("spec")
    ap.add_argument("--out", required=True)
    ap.add_argument("--preview", help="optional enlarged copy (nearest neighbour, 8x)")
    ap.add_argument("--tile", action="store_true", help="repeating texture: fully opaque, no border rule")
    a = ap.parse_args()
    spec = json.load(open(a.spec))
    rows, pal = spec["rows"], spec["palette"]
    h, w = len(rows), len(rows[0])
    if any(len(r) != w for r in rows):
        sys.exit("all rows must have the same length")
    if w & (w - 1) or h & (h - 1) or max(w, h) > 64:
        sys.exit(f"size {w}x{h}: use power-of-two sizes of 64 or less")
    used = {c for r in rows for c in r}
    unknown = used - set(pal)
    if unknown:
        sys.exit(f"characters missing from palette: {sorted(unknown)}")
    opaque = [c for c in used if pal[c] is not None]
    if len(opaque) > 16:
        sys.exit(f"{len(opaque)} colours used; keep it to 16 or fewer")
    img = np.zeros((h, w, 4), np.uint8)
    img[:, :, :3] = 255
    for y, r in enumerate(rows):
        for x, c in enumerate(r):
            col = pal[c]
            if col is not None:
                img[y, x] = list(col[:3]) + [col[3] if len(col) > 3 else 255]
    if a.tile and (img[:, :, 3] < 255).any():
        sys.exit("tiled textures must be fully opaque (no '.' pixels)")
    if not a.tile and (img[0, :, 3].any() or img[-1, :, 3].any() or img[:, 0, 3].any() or img[:, -1, 3].any()):
        sys.exit("keep a 1-pixel transparent border (UVs outside the decal clamp to it)")
    im = Image.fromarray(img, "RGBA")
    im.save(a.out)
    if a.preview:
        im.resize((w * 8, h * 8), Image.NEAREST).save(a.preview)
    if a.preview and a.tile:
        Image.fromarray(np.tile(img, (3, 3, 1)), "RGBA").resize((w * 24, h * 24), Image.NEAREST).save(a.preview)
    print(f"ok {a.out} {w}x{h}, {len(opaque)} colours")


if __name__ == "__main__":
    main()
