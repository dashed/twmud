// The chart stays in the atlas. This view bends its two axes into a pair
// of meanders, so that trails can wind without changing where they go.
// Each shear has an exact inverse. Panning, changing styles and returning
// to the same spot do not have to search the atlas or move any room.
import { landscape } from './scenery.js';

const step = 68;
const across = y => 0.53 * Math.sin(y * 0.81) + 0.12 * Math.sin(y * 1.63);
const along = x => 0.54 * Math.sin(x * 0.73) - 0.11 * Math.sin(x * 1.78);

export const board = {
  step,
  at({ x, y }) {
    const u = x + across(y);
    return [step * u, step * (y + along(u))];
  },
  cell(px, py) {
    const u = px / step;
    const y = py / step - along(u);
    return { x: u - across(y), y };
  },
};

// Start and end a trail in the stated compass direction. Its halfway
// point is also the midpoint of the chord, where the door belongs.
export function trail(cx, cy, ox, oy, dx, dy) {
  const x = step * 0.39 * dx;
  const y = step * 0.39 * dy;
  return `M${cx} ${cy}C${cx + x} ${cy + y} ${ox - x} ${oy - y} ${ox} ${oy}`;
}

// A long displaced exit runs between rows. Follow the curve of those
// rows even when its endpoints are far offscreen. Only subdivide the
// visible stretch, including a cell beyond either end of the viewport.
export function bendTrail(bends, bounds) {
  const points = [];
  for (let i = 0; i < bends.length; i++) {
    const [x, y] = bends[i];
    if (i) {
      const [u, v] = bends[i - 1];
      const vertical = x === u;
      const [a, b, low, high] = vertical
        ? [v, y, bounds.top, bounds.bottom] : [u, x, bounds.left, bounds.right];
      const from = Math.max(Math.min(a, b) + 1, Math.floor(low) - 1);
      const to = Math.min(Math.max(a, b) - 1, Math.ceil(high) + 1);
      for (let k = from; k <= to; k++) {
        const p = a < b ? k : to - (k - from);
        points.push(board.at(vertical ? { x, y: p } : { x: p, y }));
      }
    }
    points.push(board.at({ x, y }));
  }
  return points;
}

// Hand-drawn patches of ground. Indoors, cut the corners of a stone
// chamber. Outside, give the edges a little irregularity. The rings and
// foliage are ink on the board, never exits or additional hit targets.
const masonry = new Set(['inside', 'city', 'ruins']);
const point = (x, y) => Math.round(x) + ' ' + Math.round(y);
function contour(x, y, radius, seed) {
  const rim = [];
  for (let i = 0; i < 10; i++) {
    const angle = i * Math.PI / 5;
    const r = radius * (1 + 0.16 * Math.sin(seed + 20 * i) + 0.14 * Math.cos(seed + 8 * i));
    rim.push([x + r * Math.cos(angle), y + r * Math.sin(angle)]);
  }
  const between = (i) => {
    const [a, b] = rim[i], [c, d] = rim[(i + 1) % rim.length];
    return point((a + c) / 2, (b + d) / 2);
  };
  return 'M' + between(rim.length - 1) + rim.map(([x, y], i) => 'Q' + point(x, y) + ' ' + between(i)).join('') + 'Z';
}

function chamber(x, y, r) {
  const edge = (r - 5) * 2;
  return `M${point(x - r + 5, y - r)}h${edge}l5 5v${edge}l-5 5h-${edge}l-5 -5v-${edge}Z`;
}

function rotunda(x, y, r) {
  const arc = `a${r} ${r} 0 1 1 `;
  return `M${point(x, y - r)}${arc}0 ${2 * r}${arc}0 ${-2 * r}Z`;
}

const strokes = {
  forest: 'm-4 4 4-10 4 10zh-4v3m5-4 3-7 3 7z',
  field: 'm-5 -1 3 4m2 0v-8m3 7 3-5m3 4 1-3',
  hills: 'm-8 2q6-10 11 0m-1-3q4-6 8 2m-14 3h6',
  mountain: 'm-10 5 7-13 8 13m-11-8 4 2 2-2m2 2 3-5 5 10',
  water: 'm-8-2q3 3 6 0t6 0t6 0m-15 5q3 3 6 0t6 0',
  river: 'm-9 3c8 2 9-7 18-5m-12 9c5-1 5-6 13-5',
  underwater: 'm-6 3a2 2 0 1 0 0-4 2 2 0 1 0 0 4m6-4a3 3 0 1 0 0-6 3 3 0 1 0 0 6',
  air: 'm-8 0h12a3 3 0 1 0-3-3m-6 6h12',
  desert: 'm-7 3q5-10 16-5m-8 6q4-5 10-3',
  cave: 'm-6 1 4-5 6 1 2 6-9 1zm1-1 6 1 3-4m-3 4v3',
  sky: 'm0-5q0 5 5 5-5 0-5 5 0-5-5-5 5 0 5-5zm8 1h3m-1-2v4',
  inside: 'm-5-2h10v4h-10zm3 4v3h6',
};

export function paintBoard(make, parent, rooms) {
  // At most three paths per kind of terrain. Offscreen rooms cost no ink.
  const groups = new Map();
  for (const room of rooms) {
    const scene = landscape(room);
    const [x, y] = board.at(room);
    const seed = room.num * 11;
    const indoor = masonry.has(scene);
    const ground = groups.get(scene) ?? { ground: '', rim: '', brush: '' };
    groups.set(scene, ground);
    const shape = !indoor ? contour : room.num % 5 === 0 ? rotunda : chamber;
    const r = indoor ? 22 + room.num % 5 : 47;
    ground.ground += shape(x, y, r, seed);
    if (indoor) ground.rim += shape(x, y, r - 3, seed);
    const motif = strokes[scene] ?? (indoor ? strokes.inside : null);
    if (!motif) continue;
    const offset = indoor ? (shape === rotunda ? 11 : 14) : 20 + room.num % 7;
    const side = room.num % 2 ? 1 : -1;
    const top = room.num % 3 ? -1 : 1;
    ground.brush += 'M' + point(x + side * offset, y + top * offset) + motif;
    if (!indoor) ground.brush += 'M' + point(x - side * offset, y - top * (offset - 4)) + motif;
  }
  // Lay down country before buildings. Viewport culling must not
  // restack neighbouring patches as they enter and leave the view.
  const buildingsLast = (a, b) => Number(masonry.has(a)) - Number(masonry.has(b));
  for (const scene of [...groups.keys()].sort().sort(buildingsLast)) {
    const paths = groups.get(scene);
    const group = make('g', { 'data-scene': scene, class: masonry.has(scene) ? 'masonry' : 'country' }, parent);
    for (const [kind, d] of Object.entries(paths)) {
      if (d) make('path', { class: kind, d }, group);
    }
  }
}
