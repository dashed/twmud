// Only the terrain command's words can come from the game or a saved map.
// The indoor flag is independent of the sector, even for "inside".
const terrainTypes = new Set([
  'inside', 'city', 'field', 'forest', 'hills', 'mountain',
  'water', 'river', 'air', 'underwater', 'desert', 'sky',
]);

export function readTerrain(value) {
  if (!terrainTypes.has(value?.type) || typeof value.outdoors !== 'boolean') return null;
  return { type: value.type, outdoors: value.outdoors };
}

// Unlike the ground, the sky belongs to this visit. A change can arrive
// without a step, and an older server may omit it altogether.
const light = new Set(['dawn', 'day', 'dusk', 'night']);
const weather = new Set(['clear', 'cloudy', 'rain', 'snow', 'storm', 'blizzard']);

export function readSky(value, terrain) {
  if (!terrain?.outdoors || !light.has(value?.light) || !weather.has(value.weather)) return null;
  return { light: value.light, weather: value.weather };
}

export function describeSky(sky) {
  const title = word => word[0].toUpperCase() + word.slice(1);
  return sky ? title(sky.light) + ' · ' + title(sky.weather) : '';
}

export function showSky(container, sky) {
  if (sky) {
    container.dataset.light = sky.light;
    container.dataset.weather = sky.weather;
  } else {
    delete container.dataset.light;
    delete container.dataset.weather;
  }
}

// Only observed ground gets a label. Older maps can still have scenery.
export function describeTerrain(terrain) {
  if (!terrain) return '';
  const { type, outdoors } = terrain;
  // Many rooms use the sector called "inside" even out in the open.
  if (type === 'inside') return outdoors ? '“Inside” terrain · Outdoors' : 'Indoors';
  return type[0].toUpperCase() + type.slice(1) + (outdoors ? ' · Outdoors' : ' · Indoors');
}

// Illustration hints for old maps and servers. No lookup by room number.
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

export function landscape({ name, zone, terrain }) {
  if (terrain && terrain.type !== 'inside') return terrain.type;
  const match = (words) => scenes.find(([, pattern]) => pattern.test(words))?.[0];
  const room = match(name);
  if (!terrain) return room ?? match(zone) ?? 'plain';
  // "Inside" covers everything from the Portal of Creation to a cellar.
  // A forest zone shouldn't put trees inside a tavern, but can still
  // illustrate its outdoor approach.
  if (room === 'cave' || room === 'ruins' || room === 'sky') return room;
  return terrain.outdoors ? room ?? match(zone) ?? 'inside' : 'inside';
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

// Relief uses the same ground and landmarks. Pick a stable silhouette
// for each cell so rows of like terrain still have points of reference.
const variants = new Map([
  ['inside', 'hall'], ['city', 'street'], ['forest', 'oak'], ['hills', 'knoll'],
]);

export function relief(room, mark) {
  const scene = landscape(room);
  if (mark) return { scene, model: mark };
  if (scene === 'plain') return null;
  const other = variants.get(scene);
  const alternate = (room.x + room.y * 2) % 3 !== 0;
  return { scene, model: other && alternate ? other : scene };
}

// Each repeating tile spans four rooms. Marks sit mainly between the roads.
// A shared pattern keeps the grain fixed to the grid when panning or zooming.
const tiles = {
  inside: 'M12 17l7-4 7 4v7l-7 4-7-4z M12 17l7 4 7-4 M19 21v7 M58 25h10l4-4 M17 68l6-3 6 3-6 3z M57 61l7-4 7 4v7l-7 4-7-4z M57 61l7 4 7-4 M64 65v7',
  field: 'M11 21l3 5 M16 26v-8 M18 26l4-6 M26 17l2 3 M30 20l1-5 M59 24l4 4 M65 28v-8 M67 28l4-6 M17 67l3 5 M22 72l1-8 M25 72l3-5 M54 60l3 5 M59 65v-7 M61 65l3-4 M68 68l2 3 M72 71l2-6',
  hills: 'M7 25q9-17 20 0 M22 19q8-10 15 5 M11 28h6 M56 24q10-14 20 0 M11 68q10-14 21 0 M53 70q9-13 18 0 M61 63q10-10 17 6 M65 73h8',
  river: 'M7 26c11 1 11-11 27-9 M12 30c12 0 12-10 20-9 M56 14q8 11 19 9 M55 19q5 8 16 8 M10 62q12 11 20 8 M13 60q9 7 19 7 M55 71c9 1 12-12 23-10 M59 74c10-1 10-10 21-9',
  underwater: 'M14 30q4-5 0-11 M18 29q-3-7 2-15 M22 28q-2-4 3-9 M26 15a2 2 0 1 0 0-4 2 2 0 0 0 0 4 M60 19a3 3 0 1 0 6 0 3 3 0 0 0-6 0 M69 25h.2 M14 64a2 2 0 1 0 4 0 2 2 0 0 0-4 0 M24 71h.2 M60 72q2-6-2-12 M64 72q-2-7 2-16 M68 72q-1-6 4-11 M71 55h.2',
  air: 'M8 21h16a4 4 0 1 0-4-4 M13 25h14 M54 26h12a3 3 0 1 0-3-3 M62 15h11 M13 69h16 M12 65h10 M53 63h15a4 4 0 1 0-4-4 M61 67h12a3 3 0 1 1-3 3',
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
