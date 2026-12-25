# One prompt for the whole pixel piece set

Paste the prompt below into the image model as a single message. It asks for **one square image** with all 12 pieces
on a 4 × 4 grid, so every piece shares the same style, outline, light and colours. Then run the script further down
to cut the sheet into the 12 files the app imports (Appearance → Your own skin → Pieces).

The colours are the Pixel Arcade ones (cream and plum with gold trim). For another set, change only the PALETTE lines.

---

## The prompt

```
A pixel-art sprite sheet of a complete chess piece set: 12 pieces, all drawn in one consistent style,
for a desktop chess app.

SHEET LAYOUT
- One square image, 1024 x 1024 px, divided into an invisible 4 x 4 grid of equal square cells
  (each cell 256 x 256 px). Do not draw the grid lines.
- Row 1: white king, white queen, white rook, white bishop.
- Row 2: white knight, white pawn, then two EMPTY cells.
- Row 3: black king, black queen, black rook, black bishop.
- Row 4: black knight, black pawn, then two EMPTY cells.
- Exactly one piece per cell, centred left to right, all standing on the same baseline inside their cells.
- Background everywhere: flat pure magenta #FF00FF. Nothing else in the background.
- No board, frame, border, labels, letters, text, numbers, watermark, signature or cast shadow.

PIXEL GRID
- True pixel art. Each cell holds a 32 x 32 pixel sprite, enlarged 8 times: every art pixel is a solid
  8 x 8 px square block, aligned exactly to the grid. No half blocks, no mixed block sizes.
- Hard edges only: no anti-aliasing, no blur, no gradients, no soft shading, no glow, no texture,
  no dithering noise. Not 3D, not painted, not vector, not photographic. Pure side view, no perspective.

PALETTE (use ONLY these colours; every block is exactly one of them)
                  WHITE PIECES    BLACK PIECES
  outline         #2B1D3A         #110A1A
  highlight       #FFFFFF         #8A6FB8
  base            #F4E7C6         #4B3870
  shade           #C9A978         #2C1F45
  accent (gold)   #E8A33C         #E8A33C

SHARED STYLE (identical on all 12 pieces)
- A 1-pixel outline all around each piece in the outline colour. Outline corners meet diagonally,
  never in doubled 2-pixel steps. Diagonals use clean, even stair steps; no stray single pixels.
- One light source at the top left: a 1-pixel highlight strip just inside the left and top outline,
  a 2-pixel shade strip just inside the right outline and the rows just above the base.
  Everything else is flat base colour.
- Inner detail lines are 1 pixel thick in the outline colour.
- Gold accent only where listed below.
- The same stepped base on every piece: 26 pixels wide at the bottom, 3 rows tall, narrowing by
  1 pixel on each side per row going up. The bottom 3 rows of each 32 x 32 sprite stay empty.
- Black pieces are the exact same pixel shapes as the white pieces, only recoloured.
- All pieces are symmetric left to right, except the knight (faces left) and the bishop's slit.

HEIGHTS AND WIDTHS (on the 32 x 32 sprite, row 1 = top)
- Tops: king cross at row 1, queen balls at row 2, bishop ball at row 2, knight ears at row 2,
  rook battlements at row 5, pawn head at row 9. Order from tallest: king, queen, bishop, knight, rook, pawn.
- Widest point above the base: queen 18 px, knight 18 px, king 16 px, rook 14 px, bishop 12 px, pawn 10 px.

THE PIECES (classic Staunton silhouettes, simplified for pixels)
- KING: a cross on top (2 px thick, arms 3 px each side) with a 2 x 2 gold centre, a rounded crown head,
  a slim waist with a 1-row gold collar band, flaring into the base.
- QUEEN: a crown with five points, each topped by a 2 x 2 ball, the middle ball gold; the crown narrows
  into a slim waist with a 1-row gold collar band, flaring into the base.
- ROOK: a straight tower 10-12 px wide with three square battlements on top (two 2-px gaps), a 1-pixel
  outline-colour line under the battlements and another just above the base. No windows, no bricks.
- BISHOP: a tall egg-shaped mitre with a small round ball on top, a diagonal 1-pixel slit from upper right
  towards lower left across the mitre's upper half, a 1-row gold collar band under it, a thin neck
  flaring into the base.
- KNIGHT: a horse head and neck in side view, facing LEFT. It must read as a horse at a glance.
  * Two pointed ears at the top, one slightly behind the other.
  * The forehead runs down-left in a straight, even diagonal to a long muzzle with a rounded nose.
  * Under the jaw a clear open notch (about 3 x 3 px) between chin and throat; the throat then curves
    down and slightly left into the chest.
  * The back of the neck is one smooth convex curve from behind the ears to the base: no bumps or spikes.
  * A mane: one 1-pixel outline-colour line running parallel to the back of the neck, 2-3 px inside it,
    from behind the ears down about two thirds of the neck.
  * One eye: a single outline-colour pixel just behind the forehead line. No nostril, mouth or bridle.
  * The neck is thick (about 10-11 px at its narrowest) so the piece looks solid.
- PAWN: a round head (10 px wide, 8 rows tall), a 12-px-wide collar disc of 2 rows under it, a short neck
  flaring into the base. The shortest piece.

AVOID: anti-aliasing, blur, gradients, extra colours, pure black, 3D or isometric views, faces on any piece
except the knight's eye, ornaments, gems other than the gold listed, wood or marble texture, a chessboard,
grid lines, text.
```

Tips:
- Generate 3-4 sheets and keep the best one. If one piece is off, ask the model to redraw only that cell
  and keep everything else the same.
- Models that support a reference image do better if you attach the knight from
  [knights.html](knights.html) (option B) and add: "Match the attached knight's shape."

---

## Cutting the sheet into 12 files

This script cuts the sheet into its 16 cells and skips the empty ones. It snaps each piece to a clean
32 × 32 grid using only the palette colours and makes the magenta background see-through. It saves the files
with the names the app recognises (`wK.png`, `bN.png`, ...). It needs Python with Pillow (`pip install pillow`).

1. Save the sheet as `sheet.png` in a new folder.
2. Save the script below as `cut_sheet.py` in the same folder.
3. Run it there:

```bash
python3 cut_sheet.py sheet.png
```

```python
"""Cut a 4 x 4 pixel-art piece sheet into 12 clean, palette-exact sprites named for the app's import."""
import sys
from PIL import Image

GRID = 32          # art pixels per piece
OUT_SIZE = 512     # saved size; whole multiples of 32 keep the pixels sharp
LAYOUT = [["wK", "wQ", "wR", "wB"], ["wN", "wP", None, None],
          ["bK", "bQ", "bR", "bB"], ["bN", "bP", None, None]]
PALETTE = {
    "w": ["#2B1D3A", "#FFFFFF", "#F4E7C6", "#C9A978", "#E8A33C"],
    "b": ["#110A1A", "#8A6FB8", "#4B3870", "#2C1F45", "#E8A33C"],
}

def rgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))

def is_background(r, g, b, a):
    return a < 128 or (r > 190 and g < 90 and b > 190)   # transparent or magenta

sheet = Image.open(sys.argv[1] if len(sys.argv) > 1 else "sheet.png").convert("RGBA")
cell_w, cell_h = sheet.width / 4, sheet.height / 4
for row, names in enumerate(LAYOUT):
    for col, name in enumerate(names):
        if not name:
            continue
        colours = [rgb(h) for h in PALETTE[name[0]]]
        out = Image.new("RGBA", (GRID, GRID), (0, 0, 0, 0))
        for y in range(GRID):
            for x in range(GRID):
                # Sample the centre of each art pixel instead of averaging, so edges stay hard.
                px = sheet.getpixel((int(col * cell_w + (x + 0.5) * cell_w / GRID),
                                     int(row * cell_h + (y + 0.5) * cell_h / GRID)))
                if not is_background(*px):
                    nearest = min(colours, key=lambda c: sum((a - b) ** 2 for a, b in zip(px, c)))
                    out.putpixel((x, y), nearest + (255,))
        out.resize((OUT_SIZE, OUT_SIZE), Image.NEAREST).save(f"{name}.png")
        print("saved", f"{name}.png")
```

Then drop the 12 new files (or the whole folder) onto Pieces in the app's import screen.
