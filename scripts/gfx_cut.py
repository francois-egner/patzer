#!/usr/bin/env python3
"""Cuts an image-model sheet (flat magenta #FF00FF background) into transparent sprites.

  gfx_cut.py SHEET OUTDIR NAME,NAME,... --cols N --rows M [--size 256] [--pieces]
  gfx_cut.py IMAGE OUTDIR NAME --tile [--size 256]     # opaque square texture
  gfx_cut.py IMAGE OUTDIR NAME --art [--width 1200]    # one keyed illustration, aspect kept

Names are given row by row, left to right. --pieces takes names like wk or bp and
gives every piece its height from HEIGHTS and a common baseline.
"""
import argparse, sys
from pathlib import Path
import numpy as np
from PIL import Image, ImageFilter

# Share of the square, measured on the standard Lichess sets. A test in src/skins.rs checks them.
HEIGHTS = {"k": 0.85, "q": 0.81, "b": 0.80, "n": 0.79, "r": 0.74, "p": 0.68}
BASELINE = 0.91

def key(img):
    a = np.asarray(img.convert("RGB")).astype(np.float32)
    h, w, _ = a.shape
    corners = np.concatenate([a[:8, :8], a[:8, -8:], a[-8:, :8], a[-8:, -8:]]).reshape(-1, 3)
    bg = np.median(corners, axis=0)
    if not (bg[0] > 180 and bg[2] > 180 and bg[1] < 110):
        sys.exit(f"background is not magenta: {bg.astype(int)}")
    dist = np.sqrt(((a - bg) ** 2).sum(axis=2))
    alpha = np.clip((dist - 70) / 80, 0, 1)
    # Remove the magenta tint from soft edges and the few solid pixels beside them.
    edge = np.asarray(Image.fromarray(((alpha < 1) * 255).astype(np.uint8)).filter(ImageFilter.MaxFilter(9))) > 0
    spill = np.clip(np.minimum(a[..., 0], a[..., 2]) - a[..., 1], 0, None) * edge
    a[..., 0] -= spill
    a[..., 2] -= spill
    return Image.fromarray(np.dstack([a.clip(0, 255), alpha * 255]).astype(np.uint8), "RGBA")

def bands(filled, count):
    """`count` runs of non-empty lines, merging the closest ones; None if there are too few."""
    idx = np.flatnonzero(filled)
    if not len(idx):
        return None
    runs = [[idx[0], idx[0] + 1]]
    for i in idx[1:]:
        if i == runs[-1][1]:
            runs[-1][1] = i + 1
        else:
            runs.append([i, i + 1])
    while len(runs) > count:
        g = min(range(len(runs) - 1), key=lambda k: runs[k + 1][0] - runs[k][1])
        runs[g] = [runs[g][0], runs.pop(g + 1)[1]]
    return runs if len(runs) == count else None

def cells(sheet, cols, rows):
    solid = np.asarray(sheet)[..., 3] > 60
    h, w = solid.shape
    ys = bands(solid.sum(axis=1) > 2, rows) or [[h * r // rows, h * (r + 1) // rows] for r in range(rows)]
    out = []
    for y0, y1 in ys:
        xs = bands(solid[y0:y1].sum(axis=0) > 1, cols)
        if xs is None:
            print("warning: could not find the gaps in a row, cutting it evenly", file=sys.stderr)
            xs = [[w * c // cols, w * (c + 1) // cols] for c in range(cols)]
        for x0, x1 in xs:
            cell = sheet.crop((x0, y0, x1, y1))
            box = cell.getchannel("A").point(lambda v: 255 if v > 60 else 0).getbbox()
            if not box:
                sys.exit("an empty cell: wrong --cols/--rows?")
            out.append(cell.crop(box))
    return out

def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("sheet"); p.add_argument("outdir"); p.add_argument("names")
    p.add_argument("--cols", type=int, default=1); p.add_argument("--rows", type=int, default=1)
    p.add_argument("--size", type=int, default=256); p.add_argument("--width", type=int, default=1200)
    for f in ("--pieces", "--tile", "--art"):
        p.add_argument(f, action="store_true")
    o = p.parse_args()
    out = Path(o.outdir); out.mkdir(parents=True, exist_ok=True)
    names = o.names.split(",")
    img = Image.open(o.sheet)
    if o.tile:
        s = int(min(img.size) * 0.92)
        x, y = (img.width - s) // 2, (img.height - s) // 2
        img.convert("RGB").crop((x, y, x + s, y + s)).resize((o.size, o.size), Image.LANCZOS).save(out / f"{names[0]}.png", optimize=True)
        return
    sheet = key(img)
    if o.art:
        cut = sheet.crop(sheet.getchannel("A").point(lambda v: 255 if v > 60 else 0).getbbox())
        cut.resize((o.width, round(cut.height * o.width / cut.width)), Image.LANCZOS).save(out / f"{names[0]}.png", optimize=True)
        return
    parts = cells(sheet, o.cols, o.rows)
    if len(parts) != len(names):
        sys.exit(f"{len(parts)} cells but {len(names)} names")
    s = o.size
    for name, c in zip(names, parts):
        k = min(s * HEIGHTS[name[-1]] / c.height, s * 0.94 / c.width) if o.pieces else min(s * 0.94 / c.width, s * 0.94 / c.height)
        c = c.resize((max(1, round(c.width * k)), max(1, round(c.height * k))), Image.LANCZOS)
        canvas = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        y = round(s * BASELINE) - c.height if o.pieces else (s - c.height) // 2
        canvas.paste(c, ((s - c.width) // 2, y))
        canvas.save(out / f"{name}.png", optimize=True)

if __name__ == "__main__":
    main()
