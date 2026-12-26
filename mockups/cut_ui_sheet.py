"""Cut a pixel-art UI sheet (nav icons, grade badges or mascot) into clean, palette-exact sprites.

    python3 mockups/cut_ui_sheet.py <sheet.png> <icons|badges|mascot> [out_dir] [--grid N]

Saves icon-*.png / badge-*.png (16 x 16) or mascot-*.png (32 x 32) with a see-through background,
plus preview-<part>.png enlarged 8 times. out_dir defaults to assets/theme-pixel/.
See mockups/pixel-ui-prompt.md for the prompts that make the sheets.
"""
import os
import sys
from PIL import Image

PREVIEW_SCALE = 8

# The Pixel arcade palette shared by icons and mascot.
UI = ["#110A1A", "#2B1D3A", "#2C1F45", "#4B3870", "#8A6FB8", "#F4E7C6", "#FFFFFF", "#C9A978", "#E8A33C"]

# Each badge: outline, white highlight, then its fill, shade and symbol ink (src/review.rs Class::color).
BADGE = {
    "brilliant": ["#2EC4B6", "#218D83"],
    "great": ["#5B9CF0", "#4170AC"],
    "best": ["#6CC070", "#4D8A50"],
    "excellent": ["#8FCF7A", "#669557"],
    "good": ["#8FAE98", "#667D6D"],
    "book": ["#C2A27A", "#8B7457"],
    "inaccuracy": ["#F0C040", "#AC8A2E"],
    "mistake": ["#F0923C", "#AC692B"],
    "miss": ["#EE7166", "#AB5149"],
    "blunder": ["#E5484D", "#A43337"],
}

PARTS = {
    # grid = art pixels per sprite, layout = rows of names (None = empty cell)
    "icons": dict(grid=16, prefix="icon", layout=[
        ["home", "games", "review", "play"],
        ["puzzles", "appearance", "analysis", "watch"],
        ["community", "events", None, None],
        [None, None, None, None],
    ]),
    "badges": dict(grid=16, prefix="badge", layout=[
        ["brilliant", "great", "best", "excellent"],
        ["good", "book", "inaccuracy", "mistake"],
        ["miss", "blunder", None, None],
    ]),
    "mascot": dict(grid=32, prefix="mascot", layout=[
        ["idle", "thinking"],
        ["happy", "sad"],
    ]),
}


def rgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


def palette(part, name):
    if part == "badges":
        return [rgb(h) for h in ["#110A1A", "#FFFFFF"] + BADGE[name]]
    return [rgb(h) for h in UI]


def is_background(r, g, b, a):
    return a < 128 or (r > 190 and g < 90 and b > 190)   # transparent or magenta


def main():
    args = sys.argv[1:]
    grid_override = None
    if "--grid" in args:
        i = args.index("--grid")
        grid_override = int(args[i + 1])
        del args[i:i + 2]
    if len(args) < 2 or args[1] not in PARTS:
        sys.exit(__doc__)
    sheet_path, part = args[0], args[1]
    out_dir = args[2] if len(args) > 2 else "assets/theme-pixel"
    spec = PARTS[part]
    grid = grid_override or spec["grid"]
    layout = spec["layout"]
    rows, cols = len(layout), len(layout[0])
    os.makedirs(out_dir, exist_ok=True)

    sheet = Image.open(sheet_path).convert("RGBA")
    cell_w, cell_h = sheet.width / cols, sheet.height / rows
    preview = Image.new("RGBA", (cols * grid, rows * grid), (0, 0, 0, 0))
    for row, names in enumerate(layout):
        for col, name in enumerate(names):
            if not name:
                continue
            colours = palette(part, name)
            out = Image.new("RGBA", (grid, grid), (0, 0, 0, 0))
            for y in range(grid):
                for x in range(grid):
                    # Sample the centre of each art pixel instead of averaging, so edges stay hard.
                    px = sheet.getpixel((int(col * cell_w + (x + 0.5) * cell_w / grid),
                                         int(row * cell_h + (y + 0.5) * cell_h / grid)))
                    if not is_background(*px):
                        nearest = min(colours, key=lambda c: sum((a - b) ** 2 for a, b in zip(px, c)))
                        out.putpixel((x, y), nearest + (255,))
            if out.getbbox() is None:
                print(f"warning: {part} cell '{name}' is empty on the sheet")
            path = os.path.join(out_dir, f"{spec['prefix']}-{name}.png")
            out.save(path)
            preview.paste(out, (col * grid, row * grid))
            print("saved", path)

    # Preview on a light checkerboard so see-through pixels show.
    big = preview.resize((preview.width * PREVIEW_SCALE, preview.height * PREVIEW_SCALE), Image.NEAREST)
    board = Image.new("RGBA", big.size, (0, 0, 0, 255))
    tile = PREVIEW_SCALE * 2
    for y in range(0, big.height, tile):
        for x in range(0, big.width, tile):
            shade = 214 if (x // tile + y // tile) % 2 else 236
            board.paste((shade, shade, shade, 255), (x, y, x + tile, y + tile))
    board.alpha_composite(big)
    path = os.path.join(out_dir, f"preview-{part}.png")
    board.save(path)
    print("saved", path)


if __name__ == "__main__":
    main()
