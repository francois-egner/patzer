# Prompts for the pixel UI sprites (nav icons, grade badges, mascot)

The Pixel arcade theme draws its own sidebar icons, move-grade badges and a small mascot. They come from an image
model in **three sheets**, one message each. Every sheet follows the same fixed rules, so those rules are written
once as a **system prompt**. Then run the script further down to cut each sheet into the files the app loads from
`assets/theme-pixel/`.

1. Paste the SYSTEM PROMPT into the model's system / custom-instructions field. If the model has no such field,
   paste it at the top of each part message instead.
2. Send PART A, PART B and PART C as three separate messages (ideally three fresh chats with the same system prompt).
3. Save the three images as `icons-sheet.png`, `badges-sheet.png` and `mascot-sheet.png` and cut them.

The **"Chess Review" title is NOT generated.** The app writes it in the Silkscreen pixel font, so no sheet contains
any lettering at all.

The colours are the Pixel Arcade ones, the same as [pixel-pieces-prompt.md](pixel-pieces-prompt.md): cream and plum
with gold trim. The badge colours are the app's own grade colours (`Class::color` in `src/review.rs`).

---

## The system prompt

```
You draw pixel-art sprite sheets for the "Pixel arcade" theme of a desktop chess app. Every image you make is a
sprite sheet that a script cuts into single sprites, so these rules hold for every sheet, without exception.

PIXEL GRID
- True pixel art. Each sprite is a small square grid of art pixels (16 x 16 or 32 x 32; each request says which),
  enlarged by a whole number: every art pixel is one solid square block of the exact size the request gives,
  aligned exactly to the grid. No half blocks, no mixed block sizes, no sub-pixel detail.
- Hard edges only: no anti-aliasing, no blur, no gradients, no soft shading, no glow, no texture, no noise,
  no dithering. Not 3D, not painted, not vector, not photographic. Flat front or side view, no perspective.

SHEET LAYOUT
- The sheet is divided into an invisible grid of equal square cells; each request gives the grid, the sheet size
  in px and what goes in every cell. Never draw the grid lines, frames, borders or gaps.
- Exactly one sprite per cell, centred in its cell, the same size in every cell. A sprite never crosses into
  another cell. Cells the request marks EMPTY stay plain background.
- Background everywhere: flat pure magenta #FF00FF, the same value in every pixel. Nothing else in the
  background: no floor, no shadow, no scenery, no vignette.

PALETTE (use ONLY these colours; every block is exactly one of them)
  outline         #110A1A   (dark outline)        #2B1D3A  (soft outline, only where a request says so)
  plum            #2C1F45   (dark)   #4B3870 (mid)   #8A6FB8 (light)
  cream           #F4E7C6   (base)
  highlight       #FFFFFF
  shade           #C9A978
  gold            #E8A33C
  Grade-badge colours, ONLY on the move-grade badges and exactly as the badge request lists them.
  Never pure black #000000, never any colour that is not listed.

SHARED STYLE
- A 1-pixel outline in the outline colour around every shape. Outline corners meet diagonally, never in doubled
  2-pixel steps. Diagonals and curves use clean, even stair steps; no stray single pixels, no jaggies.
- One light source at the top left: a 1-pixel highlight just inside the top and left outline, a 1-pixel shade
  just inside the right and bottom outline. Everything else is flat base colour.
- Readable at 1x: bold, simple, iconic shapes. When a request gives row and column numbers, follow them exactly:
  columns are counted from 1 at the left, rows from 1 at the top, and the numbers include the outline.

NEVER
- No text, letters, digits, words, labels, captions, titles, logos, signatures or watermarks anywhere,
  except the punctuation marks (! and ?) a badge request explicitly asks for, drawn as pixel shapes.
- No grid lines, no cell borders, no colour swatches, no extra sprites, no variations, no mock-up of an app screen.
```

---

## Part A: navigation icons

```
Draw the NAVIGATION ICONS sprite sheet: 10 sidebar icons, all in one consistent style.

SHEET
- One square image, 1024 x 1024 px, an invisible 4 x 4 grid of equal square cells, each 256 x 256 px.
- Each cell holds one 16 x 16 pixel sprite enlarged 16 times: every art pixel is a 16 x 16 px block.
  The sprite fills its whole cell; the 16 x 16 art grid lines up exactly with the cell.
- Row 1: HOME, GAMES, REVIEW, PLAY.
- Row 2: PUZZLES, APPEARANCE, ANALYSIS, WATCH.
- Row 3: COMMUNITY, EVENTS, then two EMPTY cells.
- Row 4: four EMPTY cells.

COLOURS FOR THE ICONS
- Outline #110A1A on every icon. Main body cream #F4E7C6 with #FFFFFF highlight and #C9A978 shade.
- Gold #E8A33C and the plums #2C1F45, #4B3870, #8A6FB8 only where an icon below names them.
- Every icon keeps an empty 1-pixel margin (row 1, row 16, column 1, column 16 stay magenta)
  unless its description below uses those rows or columns.

THE ICONS (16 x 16 art pixels; columns 1-16 from the left, rows 1-16 from the top; all spans include the outline)
- HOME: a house seen from the front, symmetric. Roof: a solid light-plum #8A6FB8 triangle whose peak is
  2 px wide at columns 8-9 on row 2 and that widens by 1 px on each side per row: row 3 columns 7-10,
  row 4 6-11, row 5 5-12, row 6 4-13, row 7 3-14, row 8 2-15 (the eaves stick out 1 px past the walls).
  Walls: a cream rectangle, columns 3-14, rows 9-15. Door: columns 7-10, rows 11-15, dark plum #2C1F45, with one
  gold pixel as the knob at column 9, row 13. No windows, no chimney.
- GAMES: a list of games, three stacked items, each 4 rows tall: rows 2-5, rows 7-10, rows 12-15 (rows 6 and 11
  stay empty). Each item is a 4 x 4 bullet at columns 2-5 (outline ring around a 2 x 2 gold centre) and a bar
  at columns 7-15 (outline, a white top inner row, a cream bottom inner row with its last pixel in shade).
  The third bar is shorter: columns 7-12.
- REVIEW: a rising trend line with an arrow, like a stock chart going up. A gold #E8A33C line 2 px thick with a
  1-pixel outline on both sides, in even stair steps: it starts at the bottom left (columns 2-3, row 13), climbs
  up-right to a peak at columns 6-7, row 9, dips down-right to a valley at columns 9-10, row 11, then climbs
  up-right to columns 13-14, row 4. The arrowhead is a solid gold right-angled triangle in the top right corner:
  its square corner at column 15, row 2, one leg along row 2 (columns 11-15), the other down column 15 (rows 2-6),
  the long side facing down-left onto the end of the line. No axis, no grid, no bars.
- PLAY: a stopwatch (a game clock). Face: a cream circle 12 px across, columns 3-14, rows 4-15, outlined, with
  highlight top left and shade bottom right. Crown on top: a gold block columns 7-10, rows 1-2 with outline, on a
  2-px stem at columns 8-9, row 3. A small gold side button at columns 14-15, rows 3-4, angled up-right. One hand:
  dark plum #2C1F45, 2 px wide (columns 8-9), from the centre (row 10) straight up to row 6. No numbers, no ticks.
- PUZZLES: one jigsaw-puzzle piece in light plum #8A6FB8 (highlight #FFFFFF, shade #4B3870). Body: a square,
  columns 2-13, rows 4-15. A round knob on top: columns 6-9, rows 1-3 (row 1 only columns 7-8). A round knob on
  the right: columns 14-16, rows 8-11 (column 16 only rows 9-10). A round socket bitten into the bottom edge:
  columns 6-9, rows 13-15 are background, with the outline following the bite. A matching socket bitten into the
  left edge: columns 2-4, rows 8-11.
- APPEARANCE: a painter's palette. A cream rounded blob filling columns 2-15, rows 2-15 (a circle with its
  outline in clean steps), with a thumb-sized bite out of its lower edge right of centre: columns 10-12,
  rows 13-15 are background, the outline following the bite. Three 2 x 2 paint dabs, no outline: gold at
  columns 5-6, rows 9-10; light plum #8A6FB8 at columns 7-8, rows 5-6; dark plum #2C1F45 at columns 11-12,
  rows 6-7.
- ANALYSIS: a magnifying glass looking at a small chart. Lens: a circle 10 px across, columns 2-11, rows 2-11,
  outlined, glass in cream with a 2-pixel white glint at column 4, rows 4-5. Inside the lens a tiny 1-px
  dark plum #2C1F45 zig-zag: pixels at (column 4, row 8), (5, 7), (6, 8), (7, 7), (8, 6), (9, 5).
  Handle: a gold bar 2 px thick with outline, running diagonally down-right in even steps from the lens edge at
  columns 11-12, row 11 to the corner at columns 14-15, row 15.
- WATCH: a small TV showing a play button. Body: columns 1-16, rows 5-15, the four corner pixels cut off
  (rounded corners), cream frame 2 px wide inside the outline. Screen: dark plum #2C1F45, columns 4-13,
  rows 8-12, with a solid gold play triangle pointing right in its middle: column 8 rows 8-12, column 9
  rows 9-11, column 10 row 10. Antenna: two 1-px outline-colour diagonals forming a V on top of the TV: from
  column 5, row 1 down-right to column 8, row 4, and from column 12, row 1 down-left to column 9, row 4;
  one gold pixel at each antenna tip (column 5, row 1 and column 12, row 1).
- COMMUNITY: two people, head and shoulders, the front one overlapping the back one. Back person (right, light
  plum #8A6FB8): head 4 x 4 with rounded corners at columns 10-13, rows 3-6; shoulders a dome at columns 10-15,
  rows 9-14. Front person (left, cream): head 5 x 5 with rounded corners at columns 4-8, rows 3-7; shoulders a
  dome at columns 2-11, rows 9-15 (row 9 columns 4-9, row 10 columns 3-10, rows 11-15 columns 2-11). The front
  person's outline separates them. No faces.
- EVENTS: a trophy cup. Cup: gold #E8A33C, columns 5-12, rows 2-6 full width, row 7 columns 6-11,
  row 8 columns 7-10 (rounded bottom); a 1-px white highlight down its left inside edge and a 1-px #C9A978 shade
  down its right inside edge. Handles: a 1-px gold loop with outline on each side, a C shape at columns 2-4,
  rows 3-6 and its mirror at columns 13-15. Stem: gold, columns 8-9, rows 9-11. Base: mid plum #4B3870,
  row 12 columns 6-11, rows 13-15 columns 5-12. No star, no number, no engraving.

AVOID: text or letters of any kind, icons drawn as thin vector lines, emoji style, gradients, extra colours,
drop shadows, a frame or tile behind the icons, more than one icon per cell, anything in the EMPTY cells.
```

---

## Part B: move-grade badges

```
Draw the MOVE-GRADE BADGES sprite sheet: 10 round badges that mark how good a chess move was.

SHEET
- One image, 1024 x 768 px (wider than tall), an invisible grid of 4 columns x 3 rows, each cell 256 x 256 px.
- Each cell holds one 16 x 16 pixel sprite enlarged 16 times: every art pixel is a 16 x 16 px block.
  The sprite fills its whole cell; the 16 x 16 art grid lines up exactly with the cell.
- Row 1: BRILLIANT, GREAT, BEST, EXCELLENT.
- Row 2: GOOD, BOOK, INACCURACY, MISTAKE.
- Row 3: MISS, BLUNDER, then two EMPTY cells.

THE BADGE (identical round disc on all 10; only colours and symbol change)
- Draw it exactly from this 16 x 16 map (row 1 at the top). O = outline #110A1A, f = the badge colour,
  s = the badge's shade colour, h = highlight #FFFFFF, . = background magenta:
    .....OOOOOO.....
    ...OOffffffOO...
    ..OhfffffffffO..
    .OhfffffffffffO.
    .OffffffffffffO.
    OffffffffffffffO
    OffffffffffffffO
    OfffffffffffffsO
    OfffffffffffffsO
    OfffffffffffffsO
    OffffffffffffssO
    .OfffffffffffsO.
    .OffffffffffssO.
    ..OfffffffsssO..
    ...OOffssssOO...
    .....OOOOOO.....

BADGE COLOURS (fill f / shade s / symbol ink); use these exact values
  BRILLIANT    #2EC4B6 / #218D83 / ink #FFFFFF
  GREAT        #5B9CF0 / #4170AC / ink #FFFFFF
  BEST         #6CC070 / #4D8A50 / ink #110A1A
  EXCELLENT    #8FCF7A / #669557 / ink #110A1A
  GOOD         #8FAE98 / #667D6D / ink #110A1A
  BOOK         #C2A27A / #8B7457 / ink #110A1A (and #FFFFFF pages)
  INACCURACY   #F0C040 / #AC8A2E / ink #110A1A
  MISTAKE      #F0923C / #AC692B / ink #110A1A
  MISS         #EE7166 / #AB5149 / ink #FFFFFF
  BLUNDER      #E5484D / #A43337 / ink #FFFFFF

THE SYMBOLS (solid ink pixels on top of the disc; # = ink, . = leave the disc as it is, + = #FFFFFF;
each map says where its top-left character sits on the 16 x 16 badge; strokes are 2 px thick)
- BRILLIANT, two exclamation marks "!!" (top-left at column 6, row 4):
    ##..##   (rows 4-10 identical)
    ......   (row 11)
    ##..##   (rows 12-13)
- GREAT, one exclamation mark "!" (top-left at column 8, row 4): a 2-px bar at columns 8-9, rows 4-10,
  row 11 empty, a 2 x 2 dot at columns 8-9, rows 12-13.
- BEST, a five-pointed star (top-left at column 4, row 4):
    ....##....
    ....##....
    ...####...
    ##########
    .########.
    ..######..
    ..######..
    .###..###.
    .##....##.
    #........#
- EXCELLENT, a check mark (top-left at column 4, row 5):
    ........##
    .......###
    ......###.
    ##...###..
    ###.###...
    .#####....
    ..###.....
    ...#......
- GOOD, a thumbs-up hand: thumb up, fist with knuckles to the right, a cuff on the left
  (top-left at column 4, row 4):
    ....##....
    ....##....
    ...###....
    ...######.
    ##.#######
    ##.#####..
    ##.#######
    ##.#####..
    ##.######.
- BOOK, an open book seen from the front, white pages, two text lines per page, spine in the middle
  (top-left at column 3, row 4):
    ###......###
    #++##..##++#
    #++++##++++#
    #+##+##+##+#
    #++++##++++#
    #+##+##+##+#
    #++++##++++#
    ###++##++###
    ...######...
- INACCURACY, "?!" (top-left at column 4, row 4):
    .###...##
    ##.##..##
    ...##..##
    ..##...##
    .##....##
    .##....##
    .##......
    .........
    .##....##
    .##....##
- MISTAKE, "?" (top-left at column 6, row 4):
    .####.
    ##..##
    ....##
    ...##.
    ..##..
    ..##..
    ..##..
    ......
    ..##..
    ..##..
- MISS, a cross "x" (top-left at column 5, row 5):
    ##....##
    ###..###
    .######.
    ..####..
    ..####..
    .######.
    ###..###
    ##....##
- BLUNDER, "??" (top-left at column 3, row 4):
    .###...###.
    ##.##.##.##
    ...##....##
    ..##....##.
    .##....##..
    .##....##..
    .##....##..
    ...........
    .##....##..
    .##....##..

AVOID: any other symbol, letters or words, a ring or border in any other colour, a drop shadow, a glossy or
3D look, gradients, rounding the 2-px strokes, mixing up the badge colours, anything in the EMPTY cells.
```

---

## Part C: the mascot

```
Draw the MASCOT sprite sheet: one small pixel-art chess-knight character in four moods, for a desktop chess app.

SHEET
- One square image, 1024 x 1024 px, an invisible 2 x 2 grid of equal square cells, each 512 x 512 px.
- Each cell holds one 32 x 32 pixel sprite enlarged 16 times: every art pixel is a 16 x 16 px block.
  The sprite fills its whole cell; the 32 x 32 art grid lines up exactly with the cell.
- Top left: IDLE. Top right: THINKING. Bottom left: HAPPY. Bottom right: SAD.

THE CHARACTER (identical in all four cells, only the pose and face change)
- A friendly, chunky chess knight: a horse head and neck in side view, FACING LEFT, standing on a round stepped
  pedestal, like a chess piece that came to life. Cute and simple, not realistic: the head is big (about half
  the sprite), the muzzle short and rounded.
- Colours: body cream #F4E7C6 with #FFFFFF highlight and #C9A978 shade, outline #2B1D3A all around,
  a gold #E8A33C mane: a 2-px band down the back of the neck from behind the ears to the pedestal.
  The pedestal: mid plum #4B3870 with light plum #8A6FB8 highlight on its top row and #110A1A outline.
- Size and place: the pedestal is 22 px wide at the bottom, 4 rows tall (rows 27-30), narrowing by 1 px on each
  side per row going up; rows 31-32 stay empty. The body sits on the pedestal, centred left to right.
  Two pointed ears at the top reach row 3 in IDLE. The widest part of the head is about 20 px.
- The eye: a 2 x 3 block of #110A1A (2 wide, 3 tall) about a third of the way back from the nose, with one
  #FFFFFF glint pixel in its top-left corner. A nostril: one outline pixel near the tip of the muzzle.
  The mouth: a 3-px outline line under the muzzle. No eyebrows, no hands, no legs, no accessories.
- The pedestal, the neck and the mane stay on exactly the same pixels in all four cells, so the frames can be
  swapped without the character jumping. Only the head, eye, mouth, ears and the small extras below change.

THE FOUR MOODS
- IDLE: calm and friendly. Head upright, ears up, eye open looking left, mouth a short straight line,
  a slight smile (the mouth line's front end 1 px higher).
- THINKING: the head tilted back 1 px (nose 1 px higher), the eye's glint and pupil moved to the top (looking up),
  the mouth a short flat line pushed to one side. A thought bubble at the top right of the sprite: two small
  white #FFFFFF dots with #2B1D3A outline (2 x 2, then 3 x 3) rising from the head to a rounded cloud about
  9 x 7 px in white with outline; inside the cloud a tiny 3 x 5 dark plum #2C1F45 pawn silhouette. No letters.
- HAPPY: the whole head and neck 1 px higher than IDLE (the pedestal does not move), ears up and perked forward,
  the eye closed as an upward arc (a 4-px "^" in #110A1A), mouth open in a smile (a 3 x 2 #2C1F45 opening),
  two gold #E8A33C four-point sparkles (5 x 5 plus shapes, 1 px thick) floating left and right of the head.
- SAD: the head lowered 2 px and tilted down (nose 2 px lower), ears drooped flat backwards, the eye half
  closed (a flat 2-px top lid line over a 2 x 2 eye) looking down, mouth a short line with its front end 1 px
  lower, one #FFFFFF teardrop (1 x 2 with #8A6FB8 outline) just below the eye.

AVOID: text, letters, speech bubbles with words, a full horse body with legs, a rider, armour, weapons, a
background scene, a floor shadow, extra colours, a different character design in different cells.
```

---

Tips:
- Generate 2-4 sheets per part and keep the best one. If one cell is off, ask the model to redraw only that cell
  and keep everything else the same.
- If the model can take a reference image, attach the cut piece sheet from
  [pixel-pieces-prompt.md](pixel-pieces-prompt.md) and add: "Match the outline, light and colour mood of the
  attached pieces." For the mascot, attach the knight piece itself.
- Badges: the symbol maps matter more than anything else. If the model ignores them, send the badge part again
  with only one row of the sheet at a time, or draw the symbols yourself: they are small enough to fix by hand
  in any pixel editor after cutting.
- The icons stay 16 x 16 even though the sidebar shows them at 20-24 points: the app scales them by whole numbers
  with nearest-neighbour sampling, so they stay crisp.

---

## Cutting the sheets into files

The script [cut_ui_sheet.py](cut_ui_sheet.py) cuts one sheet at a time. It skips the empty cells, snaps every
sprite to a clean 16 × 16 or 32 × 32 grid by sampling the centre of each art pixel, maps every pixel to the
nearest palette colour (each badge uses only its own colours), and makes the magenta background see-through.
It saves the files with the names the app expects, at their true pixel size, plus an 8× enlarged
`preview-<part>.png` to check the result. It needs Python with Pillow (`pip install pillow`).

Run it from the repository root:

```bash
python3 mockups/cut_ui_sheet.py icons-sheet.png icons
```

```bash
python3 mockups/cut_ui_sheet.py badges-sheet.png badges
```

```bash
python3 mockups/cut_ui_sheet.py mascot-sheet.png mascot
```

Files go to `assets/theme-pixel/` unless you pass a folder as the third argument:

- icons (16 × 16): `icon-home.png`, `icon-games.png`, `icon-review.png`, `icon-play.png`, `icon-puzzles.png`,
  `icon-appearance.png`, `icon-analysis.png`, `icon-watch.png`, `icon-community.png`, `icon-events.png`
- badges (16 × 16): `badge-brilliant.png`, `badge-great.png`, `badge-best.png`, `badge-excellent.png`,
  `badge-good.png`, `badge-book.png`, `badge-inaccuracy.png`, `badge-mistake.png`, `badge-miss.png`,
  `badge-blunder.png`
- mascot (32 × 32): `mascot-idle.png`, `mascot-thinking.png`, `mascot-happy.png`, `mascot-sad.png`

If the model drew smaller pixels than asked (a block is 8 px wide instead of 16), add `--grid 32` for icons and
badges or `--grid 64` for the mascot. Open the preview first: a sprite that looks shifted by half a block means
the sheet was not the size the prompt asked for; resize it to the exact size (nearest neighbour) and cut again.
