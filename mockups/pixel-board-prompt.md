# One prompt for the pixel board

Paste the prompt below into the image model as one message. It makes **one square image with board tiles**:
a light square and a dark square, plus a second version of each to choose from. Each tile is 32 × 32 pixels,
the same pixel size as the pieces, so the board and the pieces look like one set.
Then run the script further down to cut out `light.png` and `dark.png`, and drop both into the app
(Appearance → Your own skin → Board).

The colours match Pixel Arcade (sand and lavender). For another set, change only the PALETTE lines.

---

## The prompt

```
Pixel-art floor tiles for a chessboard: one light square tile and one dark square tile, drawn as true
pixel art, for a desktop chess app whose pieces are 32 x 32 pixel sprites.

SHEET LAYOUT
- One square image, 1024 x 1024 px, divided into an invisible 2 x 2 grid of equal square cells
  (each cell 512 x 512 px). Do not draw grid lines or gaps: each tile fills its whole cell edge to edge.
- Top left: LIGHT tile, version 1.    Top right: DARK tile, version 1.
- Bottom left: LIGHT tile, version 2. Bottom right: DARK tile, version 2.
- Version 2 uses the same colours and style as version 1, with a different arrangement of the details.
- No chess pieces, no full board, no letters, numbers, coordinates, frame, text or watermark.

PIXEL GRID
- Each tile is a 32 x 32 pixel sprite, enlarged 16 times: every art pixel is a solid 16 x 16 px square
  block, aligned exactly to the grid. No half blocks, no mixed block sizes.
- Hard edges only: no anti-aliasing, no blur, no gradients, no lighting effects, no glow, no noise.
  Flat, top-down view, no perspective, no 3D.

PALETTE (use ONLY these colours; every block is exactly one of them)
  LIGHT TILE   base #E6D6AA   darker #D8C594   lighter #EFE3BF
  DARK TILE    base #8F7BAB   darker #806C9D   lighter #9D8AB8
  The light tile uses only the three LIGHT colours, the dark tile only the three DARK colours.

STYLE
- Quiet and calm: chess pieces stand on these tiles and must stay easy to read, so the tile is mostly
  flat base colour (about 80% of the blocks).
- A soft raised-tile edge: the top row and left column one step lighter, the bottom row and right
  column one step darker. 1 pixel wide, no outline in any other colour.
- Inside, a light, even sprinkle of single-pixel and 2-pixel specks in the darker and lighter colour,
  spread evenly, never in lines, never forming shapes, letters, faces or symbols.
- Optionally one or two tiny hairline cracks (3-5 pixels long, darker colour) per tile, like worn
  stone, kept away from the centre where the piece stands.
- The light and dark tiles must look like the same material in two colours: same edge treatment,
  same amount of detail.

AVOID: strong patterns, checkerboards inside a tile, high-contrast dots, dithering across the whole tile,
colours outside the palette, black, white, borders between cells, anything drawn across two cells.
```

Tips:
- Generate 2-3 sheets and keep the calmest one; busy tiles make the pieces hard to see.
- If the model can take a reference image, attach your piece sheet and add:
  "Match the pixel size and colour mood of the attached pieces."

---

## Cutting the tiles out

This script cuts the sheet into its four tiles, snaps each to a clean 32 × 32 grid using only the palette
colours, and saves `light.png` and `dark.png`. Version 1 is used by default; `--second` uses version 2.
If the model drew smaller pixels than asked (a speck is 8 px wide instead of 16), add `--grid 64`.
It needs Python with Pillow (`pip install pillow`).

1. Save the sheet as `board-sheet.png` in a folder.
2. Save the script below as `cut_board.py` in the same folder.
3. Run it there:

```bash
python3 cut_board.py board-sheet.png
```

```python
"""Cut a 2 x 2 pixel-art tile sheet into light.png and dark.png, snapped to a 32 x 32 grid and the palette."""
import sys
from PIL import Image

GRID = 32          # art pixels per tile; pass --grid 64 if the model drew smaller pixels
OUT_SIZE = 512     # saved size; whole multiples of 32 keep the pixels sharp
PALETTE = {
    "light": ["#E6D6AA", "#D8C594", "#EFE3BF"],
    "dark": ["#8F7BAB", "#806C9D", "#9D8AB8"],
}

def rgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))

args = [a for a in sys.argv[1:] if not a.startswith("--")]
row = 1 if "--second" in sys.argv else 0
if "--grid" in sys.argv:
    GRID = int(sys.argv[sys.argv.index("--grid") + 1])
    args = [a for a in args if a != str(GRID)]
sheet = Image.open(args[0] if args else "board-sheet.png").convert("RGB")
cell_w, cell_h = sheet.width / 2, sheet.height / 2
for col, name in enumerate(["light", "dark"]):
    colours = [rgb(h) for h in PALETTE[name]]
    tile = Image.new("RGB", (GRID, GRID))
    for y in range(GRID):
        for x in range(GRID):
            # Sample the centre of each art pixel instead of averaging, so edges stay hard.
            px = sheet.getpixel((int(col * cell_w + (x + 0.5) * cell_w / GRID),
                                 int(row * cell_h + (y + 0.5) * cell_h / GRID)))
            tile.putpixel((x, y), min(colours, key=lambda c: sum((a - b) ** 2 for a, b in zip(px, c))))
    tile.resize((OUT_SIZE, OUT_SIZE), Image.NEAREST).save(f"{name}.png")
    print("saved", f"{name}.png")
```

Then drop `light.png` and `dark.png` together onto Board in the app's import screen.
