// The game describes a place by name. These are illustrations, never facts about
// the terrain, destinations or possible moves. Work from the same words on old
// maps as on new ones. In particular there is no lookup by room number.
const scenes = [
  ['sky', /\b(portals?|astral|stars?|constellations?|sky|skies|clouds?|void|limbo|celestial|dimensional rift)\b/i],
  ['cave', /\b(caves?|caverns?|cavernous|catacombs?|dungeons?|mines?|mineshaft|sewers?|tunnels?|underground|cellars?|crypts?|grotto|burrow|stalagmites?)\b/i],
  ['ruins', /\b(ruins?|ruined|temples?|shrines?|altars?|cathedral|chapel|tombs?|burial grounds?|graveyard|cemetery|abbey|academy)\b/i],
  ['water', /\b(seas?|ocean|lake|river|stream|pond|pool|water|beach|shore|coast|bay|harbou?r|docks?|wharf|ship|boat|canal|bridge|waterfall|riverbank|rapids)\b/i],
  ['forest', /\b(forests?|woods?|wooded|woodlands?|grove|glade|trees?|garden|park|jungle|meadows?|marsh|swamp|thicket|grassland|tall grass)\b/i],
  ['desert', /\b(desert|dunes?|sands?|sandy|oasis|pyramids?)\b/i],
  ['mountain', /\b(mountains?|peaks?|cliffs?|ridge|hills?|canyon|valley|volcano|lava|glacier|ice|snow|snowy|tundra|frozen|high pass)\b/i],
  ['city', /\b(city|town|village|sanctuary|markets?|square|streets?|alley|gates?|inn|tavern|shops?|guilds?|guildhalls?|castle|tower|palace|warehouse|courtyard|fort|fortress|keep|house|dwellings?)\b/i],
];

export function landscape({ name, zone }) {
  const match = (words) => scenes.find(([, pattern]) => pattern.test(words))?.[0];
  return match(name) ?? match(zone) ?? 'plain';
}

// Landmarks use a small set of ink symbols, drawn in a 16 by 16 square.
// Streets and unremarkable rooms stay quiet.
const landmarks = [
  ['inn', /\b(inn|tavern|bar|pub)\b/i, 'M2 5h9v7q0 2-2 2H4q-2 0-2-2z M11 6h1a2.5 2.5 0 0 1 0 5h-1 M4 2h5 M5 8v3 M8 8v3'],
  ['shop', /\b(shop|store|market|bakery|supplies)\b/i, 'M2 6l1-4h10l1 4a2 2 0 0 1-4 0 2 2 0 0 1-4 0 2 2 0 0 1-4 0z M3 9v5h10V9 M7 14v-4h2v4'],
  ['guild', /\b(guilds?|guildhalls?)\b/i, 'M8 1.5l5.5 2v4Q13.5 12 8 15 2.5 12 2.5 7.5v-4z M8 5v5M6 7h4'],
  ['temple', /\b(temple|shrine|cathedral|chapel)\b/i, 'M1 6l7-4.5L15 6z M3 8v4M8 8v4M13 8v4M1 14h14'],
  ['gate', /\b(gates?|castle|keep|fortress)\b/i, 'M2 14V2h2v2h3V2h2v2h3V2h2v12h-4v-3a2 2 0 0 0-4 0v3z'],
  ['fountain', /\bfountain\b/i, 'M1 8h14Q8 16 1 8 M8 8V3M8 6Q4 0 2 5M8 6q4-6 6-1M8 12v2M5 14h6'],
  ['portal', /\bportal\b/i, 'M8 1Q9 7 15 8 9 9 8 15 7 9 1 8 7 7 8 1z M2 2v2M1 3h2'],
];

export function landmark(name) {
  if (/\b(outside|entrance|near|towards?)\b/i.test(name)) return null;
  return landmarks.find(([, pattern]) => pattern.test(name))?.[0] ?? null;
}

// Each repeating tile spans four rooms. Marks sit mainly between the roads.
// A shared pattern keeps the grain fixed to the grid when panning or zooming.
const tiles = {
  city: 'M10 19h12v5H10 M16 24v5h12v-5h-6 M26 19h5 M62 25h6 M73 22h2 M18 59h8v4h-8z M21 67h9 M55 66h10v4H55z M65 66h8 M60 66v-5h11',
  forest: 'M11 28l5-9h-3l5-9 5 9h-3l5 9z M18 28v4 M25 26l4-9 5 9z M29 26v3 M60 26l6-12 6 12z M66 26v4 M58 31h5 M18 70l5-10 5 10z M23 70v4 M55 69l4-9 4 9z M59 69v3 M63 72l6-10h-3l5-9 5 9h-3l5 10z M71 72v4',
  water: 'M5 19q4 4 8 0t8 0t8 0t8 0 M13 25q4 4 8 0t8 0 M57 25q4 4 8 0t8 0t8 0 M58 19q4 4 8 0t8 0 M11 66q4 4 8 0t8 0 M49 64q4 4 8 0t8 0t8 0t8 0 M57 70q4 4 8 0t8 0',
  mountain: 'M4 28l12-16 11 16 M12 18l4 2 3-3 M23 21l4-5 9 12 M54 26l10-13 12 13 M61 23l3-6 M10 71l9-12 6 8 4-5 6 9 M54 72l12-18 12 18 M62 60l4 3 3-4',
  cave: 'M9 21l8-10 12 5 3 11-11 5z M9 21l12 1 8-6 M21 22v10 M56 21l7-7 11 3 4 10-13 1z M13 60l11-3 7 11-13 4z M24 57l-2 9-9-6 M61 71l-4-10 13-5 7 9-5 9z M57 61l12 4 1-9',
  desert: 'M4 26q14-18 30-7 M14 29q8-11 23-5 M57 23q8-9 21-4 M58 28q8-8 16-6 M10 68q10-14 25-8 M18 69q7-7 14-6 M49 70q12-21 32-10 M57 71q6-10 18-8',
  ruins: 'M6 28h28M8 23h21v5M12 19h8v4M11 14h21v5 M55 20h8v7h-8z M63 16h12v4H63z M12 63h17v6H12z M20 69v5 M61 65l5-6 6 6-6 6z M54 65h4M74 65h4',
  sky: 'M21 11q0 10 8 10-8 0-8 10 0-10-8-10 8 0 8-10z M59 26h6M62 23v6 M74 15h.5 M14 60h.5 M26 70h5M28.5 67.5v5 M67 58q0 7 5 7-5 0-5 7 0-7-5-7 5 0 5-7z',
};

// Define once, for all visits. Only fixed IDs and paths from this file enter the SVG.
export function defineScenery(make, defs, cell) {
  for (const [scene, d] of Object.entries(tiles)) {
    const pattern = make('pattern', {
      id: 'tile-' + scene, patternUnits: 'userSpaceOnUse', width: 2 * cell, height: 2 * cell,
      viewBox: '0 0 88 88', 'data-scene': scene,
    }, defs);
    make('path', { d, class: 'texture' }, pattern);
  }
  for (const [kind, , d] of landmarks) make('path', { id: 'mark-' + kind, d }, defs);
}

// A motif lives at the meeting of four grid cells. Give it to the first
// room placed there, so adding a neighbour doesn't change it or overprint it.
export function* corners(rooms) {
  const taken = new Set();
  for (const room of rooms) {
    const scene = landscape(room);
    if (scene === 'plain') continue;
    for (let x = room.x - 1; x <= room.x; x++) {
      for (let y = room.y - 1; y <= room.y; y++) {
        const key = `${x},${y}`;
        if (taken.has(key)) continue;
        taken.add(key);
        yield { x, y, scene };
      }
    }
  }
}

// Even a full atlas needs at most one background path per landscape.
export function paintTiles(make, parent, rooms, cell) {
  const paths = new Map();
  for (const { x, y, scene } of corners(rooms)) {
    const square = `M${x * cell} ${y * cell}h${cell}v${cell}h-${cell}Z`;
    paths.set(scene, (paths.get(scene) ?? '') + square);
  }
  for (const [scene, d] of paths) make('path', { d, fill: `url(#tile-${scene})` }, parent);
}
