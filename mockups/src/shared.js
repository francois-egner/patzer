// Board and piece skins shared by the mockup pages.

// ---------------------------------------------------------------------------
// Piece shapes (100 x 100 box). {d} is the detail colour.
// ---------------------------------------------------------------------------

// Today's app pieces.
const CLASSIC = {
  base: '<rect x="22" y="79" width="56" height="11" rx="4"/>',
  p: '<path d="M41 50 Q45 66 30 79 H70 Q55 66 59 50 Z"/><ellipse cx="50" cy="49" rx="17" ry="5"/><circle cx="50" cy="31" r="14"/>',
  r: '<path d="M35 38 H65 L69 79 H31 Z"/><path d="M27 16 H38 V24 H45 V16 H55 V24 H62 V16 H73 V38 H27 Z"/>',
  b: '<path d="M42 56 Q45 68 30 79 H70 Q55 68 58 56 Z"/><ellipse cx="50" cy="54" rx="16" ry="5"/><path d="M50 14 C66 28 68 42 59 52 H41 C32 42 34 28 50 14 Z"/><circle cx="50" cy="11" r="4.5"/><path d="M55 25 L46 38" fill="none" stroke="{d}" stroke-width="3.5"/>',
  n: '<path d="M33 79 C33 63 47 57 44 45 L33 52 L23 45 L34 27 L37 11 L48 20 C68 22 76 46 71 79 Z"/><circle cx="41" cy="31" r="3" fill="{d}" stroke="none"/><path d="M55 28 C62 36 65 48 64 60" fill="none" stroke="{d}" stroke-width="3"/>',
  q: '<path d="M35 62 H65 L70 79 H30 Z"/><path d="M22 30 L34 61 H66 L78 30 L63 47 L50 22 L37 47 Z"/><circle cx="22" cy="27" r="5"/><circle cx="50" cy="18" r="5"/><circle cx="78" cy="27" r="5"/>',
  k: '<path d="M36 62 H64 L70 79 H30 Z"/><path d="M47 7 H53 V13 H59 V19 H53 V28 H47 V19 H41 V13 H47 Z"/><path d="M28 36 Q50 22 72 36 L65 61 H35 Z"/><path d="M50 34 V55" fill="none" stroke="{d}" stroke-width="3"/>',
};

// Lathe-turned pieces with collars, for the wooden set.
const TURNED = {
  base: '<rect x="30" y="73" width="40" height="7" rx="3.5"/><path d="M23 91 Q23 80 34 80 H66 Q77 80 77 91 Z"/>',
  p: '<path d="M41 46 Q44 63 34 73 H66 Q56 63 59 46 Z"/><ellipse cx="50" cy="45" rx="13" ry="4"/><circle cx="50" cy="29" r="12"/>',
  r: '<path d="M36 34 H64 L61 73 H39 Z"/><path d="M31 14 H40 V20 H46 V14 H54 V20 H60 V14 H69 V30 Q69 34 64 34 H36 Q31 34 31 30 Z"/><path d="M41 52 H59" fill="none" stroke="{d}" stroke-width="2.5"/>',
  b: '<path d="M43 54 Q45 65 35 73 H65 Q55 65 57 54 Z"/><ellipse cx="50" cy="53" rx="14" ry="4"/><path d="M50 15 C63 25 66 38 58 50 H42 C34 38 37 25 50 15 Z"/><circle cx="50" cy="11" r="4"/><path d="M54 26 L47 37" fill="none" stroke="{d}" stroke-width="3"/>',
  n: '<path d="M36 73 C34 62 44 56 43 48 C37 51 31 55 27 51 C23 47 26 41 32 37 C38 31 40 21 46 13 L51 20 C65 20 75 36 72 56 L68 73 Z"/><circle cx="41" cy="31" r="2.6" fill="{d}" stroke="none"/><path d="M53 24 C63 30 67 42 66 56" fill="none" stroke="{d}" stroke-width="2.5"/>',
  q: '<path d="M39 50 Q44 63 34 73 H66 Q56 63 61 50 Z"/><ellipse cx="50" cy="49" rx="15" ry="4"/><path d="M29 24 L37 48 H63 L71 24 L60 36 L50 18 L40 36 Z"/><circle cx="29" cy="22" r="4"/><circle cx="50" cy="15" r="4"/><circle cx="71" cy="22" r="4"/>',
  k: '<path d="M39 52 Q44 63 34 73 H66 Q56 63 61 52 Z"/><ellipse cx="50" cy="51" rx="15" ry="4"/><path d="M33 30 Q50 21 67 30 L61 49 H39 Z"/><path d="M47 5 H53 V10 H58 V16 H53 V24 H47 V16 H42 V10 H47 Z"/>',
};

// Flat shapes: a circle, a square, a triangle... Colour accents mark each piece type.
const RED = '#d8432c', YEL = '#e8b628', BLU = '#2d5fa8';
const BAUHAUS = {
  base: '<rect x="22" y="80" width="56" height="8"/>',
  p: '<circle cx="50" cy="48" r="17"/>',
  r: `<rect x="30" y="24" width="40" height="52"/><rect x="30" y="38" width="40" height="9" fill="${YEL}"/>`,
  b: `<path d="M50 14 L76 76 H24 Z"/><circle cx="50" cy="56" r="7" fill="${RED}" stroke="none"/>`,
  n: `<path d="M27 76 V24 A52 52 0 0 1 79 76 Z"/><circle cx="42" cy="44" r="7" fill="${BLU}" stroke="none"/>`,
  q: `<path d="M29 76 L50 36 L71 76 Z"/><circle cx="50" cy="25" r="13"/><circle cx="50" cy="25" r="5.5" fill="${RED}" stroke="none"/>`,
  k: `<rect x="32" y="36" width="36" height="40"/><path d="M44 6 H56 V14 H64 V26 H56 V34 H44 V26 H36 V14 H44 Z"/><rect x="44" y="50" width="12" height="12" fill="${YEL}" stroke="none"/>`,
};

// Pixel pieces: 32 x 32 sprites cut from an AI-generated sheet (mockups/pieces/arcade-ai-palette).
// Each cell names a palette slot: o outline, h highlight, f base, s shade, a accent. '.' is empty.
const PIXEL_SPRITES = {"wk":["................................","...............oo...............","..............oaao..............",".............oaaaao.............",".............oossoo.............","..............oaao..............","............ooossooo............","...........ohhhhfffso...........","...........ofhffffsso...........","...........offffffsso...........","............offffsso............",".............osssso.............",".............ohffso.............","............osssssso............","...........ofhhffssso...........","............oooooooo............",".............osssso.............",".............offfso.............",".............offfso.............",".............ohffso.............",".............ohffso.............","............ofhffsso............","............offfffso............","...........osssssssso...........","..........ofhhhffffsso..........",".........offffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "wq":["................................","................................","...............oo...............","..............ohfo..............","..............osso..............",".............offfso.............","..........oooffssssooo..........","..........ofhssffssfso..........","...........ofhhffffso...........","...........offffffsso...........","............offffsso............","............osssssso............",".............ohffso.............","............osssssso............","...........ofhhffssso...........","............oooooooo............",".............osssso.............",".............offfso.............",".............offfso.............",".............ohffso.............",".............ohffso.............","............ofhffsso............","............offfffso............","...........osssssssso...........","..........ofhhhffffsso..........",".........offffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "wr":["................................","................................","................................","................................","................................","................................","................................","..........ooo.oooo.ooo..........","..........oho.offo.oso..........","..........ofsooffoosso..........","..........ofhffffffsso..........","..........ofhfffffssso..........","...........osssssssso...........","...........offfffssso...........","............osssssso............","............offffsso............","............ofhffsso............","............ofhffsso............","............ofhffsso............","............ofhffsso............","............ofhffsso............","...........ofhhfffsso...........","...........ofhffffsso...........","..........osssssssssso..........","..........ofhhhffffsso..........",".........offffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "wb":["................................","................................","................................","...............oo...............","..............ohfo..............","..............osso..............","..............ofso..............",".............ohffso.............","............ohhffoso............","...........ofhffoffso...........","...........offffsffso...........","...........offffffsso...........","............offffsso............",".............osssso.............",".............ohffso.............","............osssssso............","...........ofhhfffsso...........","............oossssoo............",".............osssso.............",".............offfso.............",".............ohffso.............","............ohhffsso............","............offfffso............","...........osssssssso...........","..........ofhhhffffsso..........",".........offffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "wn":["................................","................................","................................","................................","...............oo...............","............oooofooo............","............ofsoffsfo...........","............ossfsfssfo..........","............ohhffffssfo.........","...........ohssfffffssfo........","..........ohfsffffffssfo........","........oohffffffsffsssfo.......",".......ohhfffffffsffsssfo.......",".......ofsfffsffssffsssso.......",".......offsfoooossffsssfo.......","........osso..ossfffsssso.......",".........oo...osfffssssfo.......",".............ofhfffsssfo........","............ofhffffsssfo........","...........ofhhfffsssfo.........","..........offhffffssssfo........","..........offhffffsssssfo.......","..........offffffssssooo........","...........ossssssssoo..........","..........ofhhhffffsso..........",".........osfffffsssssoo.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "wp":["................................","................................","................................","................................","................................","................................","................................","................................","..............oooo..............",".............offfso.............","............ofhhffso............","............ofhfffso............","............offfffso............","............osfffsso............",".............osssso.............","............ooossooo............","...........ofhhfffsso...........","............oossssoo............",".............osssso.............",".............offfso.............",".............ohffso.............","............ofhffsso............","............offfffso............","...........osssssssso...........","..........ofhhhffffsso..........",".........offffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "bk":["................................","...............oo...............","..............oaao..............",".............oaaaao.............",".............oofaoo.............","..............oaao..............","............ooossooo............","...........ohhhhfffso...........","...........ofhffffsso...........","...........offffffsso...........","............offffsso............",".............osssso.............",".............ohffso.............","............osssssso............","...........ofhhffssso...........","............oooooooo............",".............osssso.............",".............offfso.............",".............offfso.............",".............ohffso.............",".............ohffso.............","............ohhffsso............","............offfffso............","...........ossssssooo...........","..........ofhhhffffsso..........",".........offffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "bq":["................................","................................","...............oo...............","..............ohfo..............","..............osso..............",".............offfso.............","..........oooffoossooo..........","..........ohhooffoohso..........","...........ofhhffffso...........","...........offffffsso...........","............offffsso............","............osssssoo............",".............ohffso.............","............osssssso............","...........ofhhffssso...........","............oooooooo............",".............osssso.............",".............offfso.............",".............offfso.............",".............ohffso.............",".............ohffso.............","............ohhffsso............","............offfffso............","...........osssssoooo...........","..........ofhhhffffsso..........",".........offffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "br":["................................","................................","................................","................................","................................","................................","................................","..........ooo.oooo.ooo..........","..........oho.offo.oso..........","..........ofsooffoosso..........","..........ofhffffffsso..........","..........ofhfffffssso..........","...........osssssoooo...........","...........ohhfffssso...........","............ossssooo............","............offffsso............","............ofhffsso............","............ofhffsso............","............ofhffsso............","............ofhffsso............","............ofhffsso............","...........ofhhfffsso...........","...........ofhffffsso...........","..........ossssssoooso..........","..........ofhhhffffsso..........",".........offffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "bb":["................................","................................","................................","...............oo...............","..............ohfo..............","..............osso..............","..............ofso..............",".............ohffso.............","............ohhffoso............","...........ofhffoffso...........","...........offffoffso...........","...........offffffsso...........","............offffsso............",".............osssso.............",".............ohffso.............","............ossssoso............","...........ofhhfffsso...........","............oooooooo............",".............osssso.............",".............offfso.............",".............ohffso.............","............ohhffsso............","............offfffso............","...........osssssoooo...........","..........ofhhhffffsso..........",".........osfffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "bn":["................................","................................","................................","................................","...............oo...............","............oooohooo............","............ofsoffsfo...........","............osofsfosfo..........","............ohhffffssfo.........","...........ohssfffffosfo........","..........ohfsffffffsofo........","........oohffffffsffsssfo.......",".......ohhfffffffsffsssfo.......",".......ofofffsffsoffssoso.......",".......offsfooooosffssofo.......","........osso..ossfffssoso.......",".........oo...osfffssosfo.......",".............ofhfffssofo........","............ofhffffsosfo........","...........ofhhfffssoso.........","..........offhffffssosfo........","..........offhffffsssosfo.......","..........offffffssssooo........","...........ossssoooooo..........","..........ofhhhffffsso..........",".........osfffffsssssoo.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"],
  "bp":["................................","................................","................................","................................","................................","................................","................................","................................","..............oooo..............",".............offfso.............","............ofhhffso............","............ofhfffso............","............offfffso............","............osfffsso............",".............osssso.............","............ooossooo............","...........ofhhfffsso...........","............oooooooo............",".............osssso.............",".............offfso.............",".............ohffso.............","............ofhffsso............","............offfffso............","...........osssssoooo...........","..........ofhhhffffsso..........",".........osfffffsssssso.........","........offhhhhfffffssso........","........offffffffffsssso........",".........osssssssssssso.........","........offffffffffsssso........","........oooooooooooooooo........","................................"]};

/** Draws a sprite in a skin's colours; white and black each have their own palette. */
function pixelPiece(pal, side) {
  const cache = {};
  return role => cache[role] ??= (() => {
    const rows = PIXEL_SPRITES[side + role], u = 100 / 32;
    let h = '<g shape-rendering="crispEdges">';
    rows.forEach((row, y) => {
      // Merge runs of the same colour into one rectangle to keep the SVG small.
      for (let x = 0; x < 32;) {
        const c = row[x]; let e = x + 1;
        while (e < 32 && row[e] === c) e++;
        if (c !== '.') h += `<rect x="${(x * u).toFixed(2)}" y="${(y * u).toFixed(2)}" width="${((e - x) * u + .05).toFixed(2)}" height="${(u + .05).toFixed(2)}" fill="${pal[c] || pal.f}"/>`;
        x = e;
      }
    });
    return h + '</g>';
  })();
}

/** Pieces from image files the user imported. */
function imagePiece(images) {
  return (role, white) => {
    const src = images[(white ? 'w' : 'b') + role];
    return src ? `<image href="${src}" x="2" y="2" width="96" height="96" preserveAspectRatio="xMidYMid meet"/>`
               : `<rect x="30" y="30" width="40" height="40" rx="6" fill="none" stroke="#e5484d" stroke-width="3" stroke-dasharray="6 5"/>`;
  };
}

// ---------------------------------------------------------------------------
// Skins
// ---------------------------------------------------------------------------

function vector(set, fill, stroke, detail, sw) {
  return role => `<g fill="${fill}" stroke="${stroke}" stroke-width="${sw}" stroke-linejoin="round" stroke-linecap="round">` +
    set[role].replaceAll('{d}', detail) + set.base + '</g>';
}

// Ink: the outline is drawn twice, slightly offset, like a pen sketch.
function ink(fill, detail) {
  return role => {
    const body = CLASSIC[role].replaceAll('{d}', detail) + CLASSIC.base;
    return `<g fill="none" stroke="#2a2118" stroke-width="2" opacity=".4" transform="translate(1.3 1)" stroke-linejoin="round">${body}</g>` +
      `<g fill="${fill}" stroke="#2a2118" stroke-width="2.6" stroke-linejoin="round" stroke-linecap="round">${body}</g>`;
  };
}

const SKINS = [
  {
    id: 'night', name: 'Night Hall', tag: 'Today\'s look',
    desc: 'The current design: ivory and steel-blue squares, clean ivory and navy pieces.',
    light: '#ece5d3', dark: '#6584a8', coordLight: '#6584a8', coordDark: '#ece5d3',
    last: 'rgba(230,180,80,.45)', sel: 'rgba(79,179,106,.55)', dot: 'rgba(19,32,47,.38)',
    white: vector(CLASSIC, '#fbf7ec', '#1b2233', '#1b2233', 3.5),
    black: vector(CLASSIC, '#232a3d', '#0b101c', '#c9d3e6', 3.5),
  },
  {
    id: 'walnut', name: 'Walnut Club', tag: 'Wood',
    desc: 'Maple and walnut squares with grain. Lathe-turned boxwood and ebony pieces with collars, lit from the left.',
    light: 'url(#grainLight)', dark: 'url(#grainDark)', coordLight: '#8c5b36', coordDark: '#f0d6a6',
    frame: '#3b2414', last: 'rgba(255,214,120,.5)', sel: 'rgba(255,240,180,.45)', dot: 'rgba(40,20,5,.35)',
    white: vector(TURNED, 'url(#ww)', '#4a2f19', '#4a2f19', 3),
    black: vector(TURNED, 'url(#wb)', '#080503', '#c9a27a', 3),
  },
  {
    id: 'pixel', name: 'Pixel Arcade', tag: 'Pixel art',
    desc: 'Cream and plum 32 × 32 pixel pieces with a gold cross, on bevelled sand and lavender stone tiles.',
    light: '#e6d6aa', dark: '#8f7bab', coordLight: '#6b5888', coordDark: '#f2e6c4', pixel: true,
    // Tiles cut from an AI-generated sheet (mockups/pieces/arcade-ai-board-v2).
    tiles: { light: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAABQElEQVR4nO2aPWrEMBSEvwxuUkTgIr7/TXKKvcCmslMYXoptAykCCexiW/bqDdmvNFia0c8Y6flpfn/DlvF8EraM5xMga/VA9/Po8vmBIcIcYY4wR60FEPPUxsDzyyt7UPrBewYq2W4gSezqbou1vYFSt1gPQpijewZOMwOXHPvVbAnFssxIaiDmaWFmyFo9NwzEPDUJ/lij/teBpnnqx/d4re33qoHkA59rD8RW9SkMRIX69gaiTn17A/U0NlCqs+4xA60R5ghzhDnCHGGOMEeYI8wR5ghzhDnCHGGO9m2u5iYmNr2rPAeU4nsrUYMcqzIrDOSsyvynJZQfYY5ISSwOj6QGSj/sU2K60crRFZCyV4npmsrSDweFbKwZly7hd6Cs6TTpHljOw0BrhDnCHGFO9+dPXssZGG3VA7JWD3wBNupgRgg4EfIAAAAASUVORK5CYII=',
             dark: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAABJklEQVR4nO3ay23DMBCE4T8DXc3tOz2kD9djwQVQbsBAAuSQgx6kKXKMfEcdBA52lwLW/vj6vGJrvt2Frfl2B2R9emD6fbTkB4aEOWFOmBPmhDlhTowq5yXn5cUBUlw4V97KcCzAgB+7iVFFJO8Z2Gk7QIrL+a3/ygAD9v3hFmqaIe+4K0efgVyRYXK5bYauQE19DALEaokMAqw7L0Cjj4k4S6O7WJgT5oQ5YU6YE+aEOWFOmBPmhDlhTpgT5oQ5YU6YE+aEOfH2AXLd7nLltXvevLnLUOvVX+tdhugkIkWk+vJ2noGoztB/iOM7Q3GM/gGoa6chAvwoy1AYYJxf/jTUpjaOF6G8hdplwHQGyvwH6E2YE+aEuenPP3ktKzDbnh6Q9emBJ3cLWbXgvxtmAAAAAElFTkSuQmCC' },
    frame: '#2b1d3a', last: 'rgba(242,193,78,.6)', sel: 'rgba(120,214,160,.6)', dot: '#2b1d3a',
    white: pixelPiece({ o: '#2b1d3a', h: '#ffffff', f: '#f4e7c6', s: '#c9a978', a: '#e8a33c' }, 'w'),
    black: pixelPiece({ o: '#110a1a', h: '#8a6fb8', f: '#4b3870', s: '#2c1f45', a: '#e8a33c' }, 'b'),
  },
  {
    id: 'handheld', name: 'Handheld', tag: 'Pixel art',
    desc: 'Four greens and nothing else, like an old pocket console screen. No gradients, no smoothing.',
    light: '#c5d69a', dark: '#7d9858', coordLight: '#4d6a35', coordDark: '#dfe9bd', pixel: true,
    frame: '#1d2b14', last: 'rgba(45,70,30,.35)', sel: 'rgba(240,250,210,.55)', dot: '#1d2b14',
    white: pixelPiece({ o: '#1d2b14', h: '#f2f8dc', f: '#dfe9bd', s: '#9db570', a: '#f2f8dc' }, 'w'),
    black: pixelPiece({ o: '#0f170a', h: '#5f7d40', f: '#3a5226', s: '#25371a', a: '#9db570' }, 'b'),
  },
  {
    id: 'dungeon', name: 'Dungeon', tag: 'Pixel art',
    desc: 'A 16-bit role-playing look: steel pieces with blue gems against iron pieces with ember red, on worn stone tiles.',
    light: 'url(#stoneLight)', dark: 'url(#stoneDark)', coordLight: '#6d6356', coordDark: '#c9bfae', pixel: true,
    frame: '#1a1612', last: 'rgba(240,160,60,.45)', sel: 'rgba(110,200,255,.4)', dot: '#1a1612',
    white: pixelPiece({ o: '#1c2230', h: '#ffffff', f: '#c9d3e0', s: '#7f8ea6', a: '#3aa0ff' }, 'w'),
    black: pixelPiece({ o: '#0b0a0c', h: '#6b5f66', f: '#3b3338', s: '#211c20', a: '#ff4b2b' }, 'b'),
  },
  {
    id: 'swiss', name: 'Swiss', tag: 'Minimal',
    desc: 'Light and mid-grey squares with flat white and black pieces. No texture, no frame, a red last-move mark.',
    light: '#f2f2f2', dark: '#c8c8c8', coordLight: '#888888', coordDark: '#ffffff',
    last: 'rgba(230,51,34,.22)', sel: 'rgba(17,17,17,.14)', dot: 'rgba(17,17,17,.35)',
    white: vector(CLASSIC, '#ffffff', '#111111', '#111111', 3),
    black: vector(CLASSIC, '#111111', '#111111', '#ffffff', 3),
  },
  {
    id: 'bauhaus', name: 'Bauhaus', tag: 'Flat and geometric',
    desc: 'Each piece is a basic shape: pawn a circle, rook a square, bishop a triangle. A red, yellow or blue mark tells the types apart at a glance.',
    light: '#ece5d4', dark: '#a7b3c3', coordLight: '#5d6b7e', coordDark: '#f5efe2',
    last: 'rgba(232,182,40,.5)', sel: 'rgba(216,67,44,.35)', dot: 'rgba(29,29,31,.55)',
    white: vector(BAUHAUS, '#f7f2e7', '#1d1d1f', '#1d1d1f', 4),
    black: vector(BAUHAUS, '#1d1d1f', '#1d1d1f', '#f7f2e7', 4),
  },
  {
    id: 'marble', name: 'Marble Atelier', tag: 'Stone',
    desc: 'White marble and green serpentine squares with veins that run across the board. Carved pieces with soft light on the top left.',
    light: 'url(#marbleLight)', dark: 'url(#marbleDark)', coordLight: '#5d6f69', coordDark: '#e2ddd3',
    frame: '#2a3532', last: 'rgba(214,190,130,.5)', sel: 'rgba(160,210,190,.45)', dot: 'rgba(20,30,28,.35)',
    white: vector(CLASSIC, 'url(#mw)', '#5f5a50', '#5f5a50', 2.6),
    black: vector(CLASSIC, 'url(#mb)', '#0b110f', '#b5c6bf', 2.6),
  },
  {
    id: 'ink', name: 'Ink and Paper', tag: 'Hand-drawn',
    desc: 'A sketchbook board: plain paper squares and pen-hatched dark squares. Pieces drawn with a doubled pen line; Black is filled with hatching.',
    light: '#f6eedc', dark: 'url(#hatchSquare)', coordLight: '#7a5c3e', coordDark: '#3d2e20',
    frame: '#2a2118', last: 'rgba(200,80,50,.25)', sel: 'rgba(45,95,168,.22)', dot: 'ring',
    white: ink('#fdf8ec', '#2a2118'),
    black: ink('url(#hatchPiece)', '#f6eedc'),
  },
];


// ---------------------------------------------------------------------------
// Shared defs (gradients and patterns used by the skins)
// ---------------------------------------------------------------------------
document.body.insertAdjacentHTML('afterbegin',
  `<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs>
    <!-- Pixel boards -->
    <pattern id="ditherSand" width="8.3333" height="8.3333" patternUnits="userSpaceOnUse"><rect width="10" height="10" fill="#e6d6aa"/><rect width="4.1667" height="4.1667" fill="#d8c594"/></pattern>
    <pattern id="ditherLav" width="8.3333" height="8.3333" patternUnits="userSpaceOnUse"><rect width="10" height="10" fill="#8f7bab"/><rect width="4.1667" height="4.1667" fill="#806c9d"/></pattern>
    <pattern id="stoneLight" width="100" height="100" patternUnits="userSpaceOnUse"><rect width="100" height="100" fill="#b9ad98"/><rect x="29.17" y="75.00" width="4.17" height="4.17" fill="#8d8270" opacity="0.55"/><rect x="45.83" y="79.17" width="4.17" height="4.17" fill="#8d8270" opacity="0.55"/><rect x="75.00" y="8.33" width="4.17" height="4.17" fill="#d8cfbd" opacity="0.55"/><rect x="62.50" y="33.33" width="4.17" height="4.17" fill="#8d8270" opacity="0.55"/><rect x="25.00" y="91.67" width="4.17" height="4.17" fill="#8d8270" opacity="0.55"/><rect x="70.83" y="62.50" width="4.17" height="4.17" fill="#8d8270" opacity="0.55"/><rect x="16.67" y="29.17" width="4.17" height="4.17" fill="#d8cfbd" opacity="0.55"/><rect x="66.67" y="50.00" width="4.17" height="4.17" fill="#d8cfbd" opacity="0.55"/><rect x="87.50" y="8.33" width="4.17" height="4.17" fill="#8d8270" opacity="0.55"/><rect x="75.00" y="4.17" width="4.17" height="4.17" fill="#8d8270" opacity="0.55"/><rect x="0.00" y="33.33" width="4.17" height="4.17" fill="#8d8270" opacity="0.55"/><rect x="95.83" y="50.00" width="4.17" height="4.17" fill="#d8cfbd" opacity="0.55"/><rect x="54.17" y="50.00" width="4.17" height="4.17" fill="#d8cfbd" opacity="0.55"/><rect x="75.00" y="58.33" width="4.17" height="4.17" fill="#d8cfbd" opacity="0.55"/><rect x="33.33" y="62.50" width="4.17" height="4.17" fill="#8d8270" opacity="0.8"/><rect x="29.17" y="66.67" width="4.17" height="4.17" fill="#8d8270" opacity="0.8"/><rect x="25.00" y="70.83" width="4.17" height="4.17" fill="#8d8270" opacity="0.8"/><rect x="20.83" y="75.00" width="4.17" height="4.17" fill="#8d8270" opacity="0.8"/><rect x="25.00" y="79.17" width="4.17" height="4.17" fill="#8d8270" opacity="0.8"/><rect x="20.83" y="83.33" width="4.17" height="4.17" fill="#8d8270" opacity="0.8"/><rect x="0" y="0" width="100" height="4.17" fill="#d8cfbd" opacity=".35"/><rect x="0" y="0" width="4.17" height="100" fill="#d8cfbd" opacity=".25"/><rect x="0" y="95.83" width="100" height="4.17" fill="#8d8270" opacity=".35"/></pattern>
    <pattern id="stoneDark" width="200" height="100" patternUnits="userSpaceOnUse"><rect width="100" height="100" fill="#57524c"/><rect x="41.67" y="16.67" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="4.17" y="8.33" width="4.17" height="4.17" fill="#77716a" opacity="0.55"/><rect x="12.50" y="45.83" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="66.67" y="25.00" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="54.17" y="54.17" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="8.33" y="70.83" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="75.00" y="12.50" width="4.17" height="4.17" fill="#77716a" opacity="0.55"/><rect x="83.33" y="83.33" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="4.17" y="75.00" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="4.17" y="29.17" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="16.67" y="37.50" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="70.83" y="12.50" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="70.83" y="87.50" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="75.00" y="75.00" width="4.17" height="4.17" fill="#77716a" opacity="0.55"/><rect x="62.50" y="29.17" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="58.33" y="33.33" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="54.17" y="37.50" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="50.00" y="41.67" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="54.17" y="45.83" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="58.33" y="50.00" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="0" y="0" width="100" height="4.17" fill="#77716a" opacity=".35"/><rect x="0" y="0" width="4.17" height="100" fill="#77716a" opacity=".25"/><rect x="0" y="95.83" width="100" height="4.17" fill="#3a3632" opacity=".35"/><g transform="translate(100 0)"><rect width="100" height="100" fill="#55504a"/><rect x="58.33" y="70.83" width="4.17" height="4.17" fill="#77716a" opacity="0.55"/><rect x="58.33" y="58.33" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="75.00" y="25.00" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="66.67" y="62.50" width="4.17" height="4.17" fill="#77716a" opacity="0.55"/><rect x="20.83" y="12.50" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="16.67" y="8.33" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="91.67" y="83.33" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="50.00" y="58.33" width="4.17" height="4.17" fill="#77716a" opacity="0.55"/><rect x="79.17" y="83.33" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="0.00" y="66.67" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="4.17" y="25.00" width="4.17" height="4.17" fill="#77716a" opacity="0.55"/><rect x="79.17" y="0.00" width="4.17" height="4.17" fill="#77716a" opacity="0.55"/><rect x="41.67" y="58.33" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="25.00" y="66.67" width="4.17" height="4.17" fill="#3a3632" opacity="0.55"/><rect x="54.17" y="79.17" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="50.00" y="83.33" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="45.83" y="87.50" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="50.00" y="91.67" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="54.17" y="95.83" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="58.33" y="100.00" width="4.17" height="4.17" fill="#3a3632" opacity="0.8"/><rect x="0" y="0" width="100" height="4.17" fill="#77716a" opacity=".35"/><rect x="0" y="0" width="4.17" height="100" fill="#77716a" opacity=".25"/><rect x="0" y="95.83" width="100" height="4.17" fill="#3a3632" opacity=".35"/></g></pattern>
    <!-- Walnut -->
    <linearGradient id="ww" x1="0" x2="1" y1="0" y2="0">
      <stop offset="0" stop-color="#b98447"/><stop offset=".42" stop-color="#f6e2b8"/>
      <stop offset=".7" stop-color="#e2bd80"/><stop offset="1" stop-color="#a8733c"/>
    </linearGradient>
    <linearGradient id="wb" x1="0" x2="1" y1="0" y2="0">
      <stop offset="0" stop-color="#140c07"/><stop offset=".42" stop-color="#6e4c35"/>
      <stop offset=".7" stop-color="#3a271a"/><stop offset="1" stop-color="#0f0905"/>
    </linearGradient>
    <pattern id="grainLight" patternUnits="userSpaceOnUse" width="400" height="60">
      <rect width="400" height="60" fill="#e8c992"/>
      <path d="M0 12 C80 6 160 18 240 10 S360 14 400 9" stroke="#d8b173" stroke-width="3" fill="none"/>
      <path d="M0 34 C100 40 180 28 260 36 S360 30 400 35" stroke="#dcb87c" stroke-width="2" fill="none"/>
      <path d="M0 50 C90 46 190 56 280 49 S370 52 400 50" stroke="#d6ad6c" stroke-width="2.5" fill="none"/>
    </pattern>
    <pattern id="grainDark" patternUnits="userSpaceOnUse" width="400" height="56">
      <rect width="400" height="56" fill="#8c5b36"/>
      <path d="M0 10 C90 4 170 16 250 9 S350 13 400 8" stroke="#7a4c2b" stroke-width="3" fill="none"/>
      <path d="M0 30 C100 36 190 24 270 32 S360 27 400 31" stroke="#9a6943" stroke-width="2" fill="none"/>
      <path d="M0 47 C80 43 200 52 290 45 S370 48 400 46" stroke="#744628" stroke-width="2.5" fill="none"/>
    </pattern>
    <!-- Marble -->
    <radialGradient id="mw" cx=".35" cy=".3" r=".8">
      <stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#cfc8bb"/>
    </radialGradient>
    <radialGradient id="mb" cx=".35" cy=".3" r=".8">
      <stop offset="0" stop-color="#71857e"/><stop offset="1" stop-color="#18211f"/>
    </radialGradient>
    <pattern id="marbleLight" patternUnits="userSpaceOnUse" width="520" height="520">
      <rect width="520" height="520" fill="#ebe7df"/>
      <path d="M-10 80 C90 120 140 60 230 140 S380 120 530 220" stroke="#cdc6b8" stroke-width="3" fill="none"/>
      <path d="M40 300 C120 260 200 380 300 330 S440 400 530 360" stroke="#d6d0c4" stroke-width="2" fill="none"/>
      <path d="M150 0 C170 90 120 160 190 260 S160 420 230 520" stroke="#ddd8cd" stroke-width="1.5" fill="none"/>
    </pattern>
    <pattern id="marbleDark" patternUnits="userSpaceOnUse" width="520" height="520">
      <rect width="520" height="520" fill="#5d6f69"/>
      <path d="M-10 60 C100 110 160 40 250 120 S390 90 530 200" stroke="#7d918a" stroke-width="3" fill="none"/>
      <path d="M20 320 C110 270 210 390 310 340 S450 410 530 370" stroke="#6f837c" stroke-width="2" fill="none"/>
      <path d="M330 0 C350 100 300 170 370 270 S330 430 400 520" stroke="#526560" stroke-width="2" fill="none"/>
    </pattern>
    <!-- Ink & paper -->
    <pattern id="hatchSquare" patternUnits="userSpaceOnUse" width="14" height="14" patternTransform="rotate(45)">
      <rect width="14" height="14" fill="#e9ddc2"/>
      <line x1="0" y1="0" x2="0" y2="14" stroke="#9a7a54" stroke-width="3"/>
    </pattern>
    <pattern id="hatchPiece" patternUnits="userSpaceOnUse" width="5" height="5" patternTransform="rotate(-35)">
      <rect width="5" height="5" fill="#4b3c2e"/>
      <line x1="0" y1="0" x2="0" y2="5" stroke="#1f1812" stroke-width="2.6"/>
    </pattern>
</defs></svg>`);

const SKIN_BY_ID = Object.fromEntries(SKINS.map(s => [s.id, s]));

function pieceSvg(skin, ch) {
  const role = ch.toLowerCase();
  return ch === role ? skin.black(role, false) : skin.white(role, true);
}

function parseFen(fen) {
  const pos = {};
  fen.split(' ')[0].split('/').forEach((row, r) => {
    let f = 0;
    for (const ch of row) {
      if (/\d/.test(ch)) { f += +ch; continue; }
      pos[String.fromCharCode(97 + f) + (8 - r)] = ch;
      f++;
    }
  });
  return pos;
}

/**
 * A board element.
 * opts: { pos, flipped, last:[from,to], sel, targets:{sq:capture}, arrows:[{from,to,color}],
 *         badge:{sq, color, text}, coords:true, onMove(from,to) -> bool, size }
 */
function makeBoard(skin, opts) {
  const NS = 'http://www.w3.org/2000/svg';
  const SQ = 100;
  const el = document.createElementNS(NS, 'svg');
  const pad = skin.frame ? 14 : 0;
  el.setAttribute('viewBox', `${-pad} ${-pad} ${800 + 2 * pad} ${800 + 2 * pad}`);
  el.classList.add('board');
  if (skin.pixel) el.classList.add('pixel');
  el.style.touchAction = 'none';
  const state = { ...opts, sel: opts.sel || null };

  const xy = sq => {
    const f = sq.charCodeAt(0) - 97, r = +sq[1] - 1;
    return state.flipped ? [(7 - f) * SQ, r * SQ] : [f * SQ, (7 - r) * SQ];
  };
  const sqAt = (x, y) => {
    let f = Math.floor(x / SQ), r = Math.floor(y / SQ);
    if (f < 0 || f > 7 || r < 0 || r > 7) return null;
    return state.flipped ? String.fromCharCode(97 + 7 - f) + (r + 1) : String.fromCharCode(97 + f) + (8 - r);
  };

  function render() {
    let h = skin.frame ? `<rect x="-14" y="-14" width="828" height="828" fill="${skin.frame}"/>` : '';
    if (skin.boardImage) h += `<image href="${skin.boardImage}" x="0" y="0" width="800" height="800" preserveAspectRatio="none" style="image-rendering:${skin.pixel ? 'pixelated' : 'auto'}"/>`;
    else for (let r = 0; r < 8; r++) for (let f = 0; f < 8; f++) {
      const light = (r + f) % 2 === 0;
      const tile = skin.tiles && skin.tiles[light ? 'light' : 'dark'];
      h += tile ? `<image href="${tile}" x="${f * SQ}" y="${r * SQ}" width="${SQ}" height="${SQ}" preserveAspectRatio="xMidYMid slice" style="image-rendering:pixelated"/>`
                : `<rect x="${f * SQ}" y="${r * SQ}" width="${SQ}" height="${SQ}" fill="${light ? skin.light : skin.dark}"/>`;
    }
    for (const s of state.last || []) { const [x, y] = xy(s); h += `<rect x="${x}" y="${y}" width="${SQ}" height="${SQ}" fill="${skin.last}"/>`; }
    for (const s of state.marks || []) { const [x, y] = xy(s.sq); h += `<rect x="${x}" y="${y}" width="${SQ}" height="${SQ}" fill="${s.color}"/>`; }
    if (state.sel) { const [x, y] = xy(state.sel); h += `<rect x="${x}" y="${y}" width="${SQ}" height="${SQ}" fill="${skin.sel}"/>`; }
    if (state.coords !== false) {
      const font = skin.pixel ? 'font-family="ui-monospace,Menlo" font-weight="700"' : 'font-family="-apple-system,Avenir Next,sans-serif" font-weight="600"';
      for (let i = 0; i < 8; i++) {
        const rank = state.flipped ? i + 1 : 8 - i;
        const file = String.fromCharCode(97 + (state.flipped ? 7 - i : i));
        const c1 = i % 2 === 0 ? skin.coordLight : skin.coordDark;
        const c2 = (7 + i) % 2 === 0 ? skin.coordLight : skin.coordDark;
        h += `<text x="7" y="${i * SQ + 22}" font-size="18" ${font} fill="${c1}">${rank}</text>`;
        h += `<text x="${i * SQ + 90}" y="${8 * SQ - 8}" font-size="18" ${font} fill="${c2}" text-anchor="end">${file}</text>`;
      }
    }
    for (const [s, capture] of Object.entries(state.targets || {})) {
      const [x, y] = xy(s); const cx = x + 50, cy = y + 50;
      if (skin.pixel) h += `<rect x="${cx - 12.5}" y="${cy - 12.5}" width="25" height="25" fill="${skin.dot}" shape-rendering="crispEdges" opacity="${capture ? 1 : .9}"/>`;
      else if (skin.dot === 'ring') h += `<circle cx="${cx}" cy="${cy}" r="${capture ? 44 : 11}" fill="none" stroke="#2a2118" stroke-width="3" ${capture ? 'stroke-dasharray="9 5"' : ''}/>`;
      else h += capture ? `<circle cx="${cx}" cy="${cy}" r="43" fill="none" stroke="${skin.dot}" stroke-width="8"/>` : `<circle cx="${cx}" cy="${cy}" r="15" fill="${skin.dot}"/>`;
    }
    h += '<g class="pieces">';
    for (const [s, ch] of Object.entries(state.pos)) {
      const [x, y] = xy(s);
      h += `<g class="piece" data-sq="${s}" transform="translate(${x} ${y})">${pieceSvg(skin, ch)}</g>`;
    }
    h += '</g>';
    for (const a of state.arrows || []) {
      const [x1, y1] = xy(a.from), [x2, y2] = xy(a.to);
      const sx = x1 + 50, sy = y1 + 50, tx = x2 + 50, ty = y2 + 50;
      const dx = tx - sx, dy = ty - sy, len = Math.hypot(dx, dy), ux = dx / len, uy = dy / len, nx = -uy, ny = ux;
      const a0x = sx + ux * 24, a0y = sy + uy * 24, bx = tx - ux * 30, by = ty - uy * 30;
      const p = (x, y) => `${x.toFixed(1)},${y.toFixed(1)}`;
      h += `<polygon fill="${a.color}" points="${p(a0x + nx * 9, a0y + ny * 9)} ${p(bx + nx * 9, by + ny * 9)} ${p(bx + nx * 25, by + ny * 25)} ${p(tx + ux * 6, ty + uy * 6)} ${p(bx - nx * 25, by - ny * 25)} ${p(bx - nx * 9, by - ny * 9)} ${p(a0x - nx * 9, a0y - ny * 9)}"/>`;
    }
    if (state.badge) {
      const [x, y] = xy(state.badge.sq);
      const bx = Math.min(x + 82, 780), by = Math.max(y + 2, 22);
      h += `<g><circle cx="${bx}" cy="${by}" r="23" fill="#11151d"/><circle cx="${bx}" cy="${by}" r="20" fill="${state.badge.color}"/>` +
           `<text x="${bx}" y="${by + 7}" font-size="21" font-weight="800" text-anchor="middle" fill="#fff" font-family="-apple-system,sans-serif">${state.badge.text}</text></g>`;
    }
    el.innerHTML = h;
  }

  // Click-to-move and drag-and-drop share one handler.
  let drag = null;
  const toBoard = e => {
    const pt = el.createSVGPoint(); pt.x = e.clientX; pt.y = e.clientY;
    return pt.matrixTransform(el.getScreenCTM().inverse());
  };
  const tryMove = (from, to) => {
    if (!state.onMove || from === to) return false;
    return state.onMove(from, to, state) !== false;
  };
  if (state.onMove) {
    el.style.cursor = 'pointer';
    el.addEventListener('pointerdown', e => {
      const p = toBoard(e); const sq = sqAt(p.x, p.y); if (!sq) return;
      if (state.sel && state.sel !== sq && !(state.pos[sq] && state.canPick?.(sq, state))) {
        const from = state.sel; state.sel = null; state.targets = {};
        tryMove(from, sq); render(); return;
      }
      if (!state.pos[sq] || (state.canPick && !state.canPick(sq, state))) { state.sel = null; state.targets = {}; render(); return; }
      state.sel = sq; state.targets = state.targetsFor ? state.targetsFor(sq, state) : {};
      render();
      const g = el.querySelector(`.piece[data-sq="${sq}"]`);
      g.parentNode.appendChild(g);
      g.style.filter = 'drop-shadow(0 10px 8px rgba(0,0,0,.45))';
      drag = { g, from: sq, moved: false };
      el.setPointerCapture(e.pointerId);
    });
    el.addEventListener('pointermove', e => {
      if (!drag) return;
      const p = toBoard(e);
      drag.moved = true;
      drag.g.setAttribute('transform', `translate(${p.x - 50} ${p.y - 58}) scale(1.08)`);
    });
    el.addEventListener('pointerup', e => {
      if (!drag) return;
      const p = toBoard(e); const to = sqAt(p.x, p.y);
      const d = drag; drag = null;
      if (d.moved && to && to !== d.from) {
        state.sel = null; state.targets = {};
        tryMove(d.from, to);
      }
      render();
    });
  }
  el.update = patch => { Object.assign(state, patch); render(); };
  el.state = state;
  render();
  return el;
}

