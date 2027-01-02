// A drawing style combines one projection, a ground painter and a set
// of pieces. Only the atlas decides which places, routes and warnings
// there are. No style has access to a walker, storage or UI events.
import { landmark, paintTiles, relief } from './scenery.js';
import { board, bendTrail, paintBoard, trail } from './tabletop.js';

const CELL = 44;
const BOX = 22;

function rounded(cx, cy, bends, ox, oy) {
  let d = `M${cx} ${cy}`;
  if (bends.length) {
    const points = [[cx, cy], ...bends, [ox, oy]];
    for (let i = 1; i < points.length - 1; i++) {
      const [x, y] = points[i];
      // Round the corner, keeping a straight stretch for the door and arrow.
      const half = (n) => Math.min(CELL / 2, Math.max(-CELL / 2, n / 2));
      const near = ([u, v]) => `${x + half(u - x)} ${y + half(v - y)}`;
      d += `L${near(points[i - 1])}Q${x} ${y} ${near(points[i + 1])}`;
    }
  }
  return d + `L${ox} ${oy}`;
}

// Keep each projection's inverse, culling margin and roads together.
// Only a direct connection may wind. Longer ones must follow the
// between-cell bends that keep them clear of unrelated rooms.
function projection({ at, cell, step }, { padding = 0, reserve = 0, stubDoor = BOX * 0.6,
  direct, project = bends => bends.map(([x, y]) => at({ x, y })) } = {}) {
  return Object.freeze({
    at, cell, step, padding, stubDoor, bendDoor: BOX * 0.75,
    reserve(rooms) {
      if (!reserve) return [];
      return rooms.map(room => {
        const [x, y] = at(room);
        return [x - reserve, y - reserve, x + reserve, y + reserve];
      });
    },
    road(cx, cy, ox, oy, dx, dy, bends, bounds) {
      if (direct && !bends.length) return direct(cx, cy, ox, oy, dx, dy);
      return { d: rounded(cx, cy, project(bends, bounds), ox, oy) };
    },
  });
}

export const grid = projection({
  step: CELL,
  at: ({ x, y }) => [x * CELL, y * CELL],
  cell: (x, y) => ({ x: x / CELL, y: y / CELL }),
});

const winding = projection(board, {
  padding: 1, reserve: 14, stubDoor: 19,
  direct: (...ends) => ({ d: trail(...ends), underlay: 'track' }),
  project: bendTrail,
});

function ink(room) {
  const mark = landmark(room.name);
  return mark && { href: '#mark-' + mark, size: 16, lift: 0, kind: 'landmark' };
}

function miniature(room) {
  const tile = relief(room, landmark(room.name));
  return tile && { href: '#model-' + tile.model, size: 24, lift: 2, kind: 'miniature', scene: tile.scene };
}

const traveler = { href: '#traveler', size: 28, lift: 5, kind: 'miniature' };

// The same precedence in every style. Danger always has a clear face.
// The hit area, note, way, stairs and warnings belong to MapView.
function pieces(symbol, { round = false, base = false, player = null } = {}) {
  return (make, group, room, x, y, here) => {
    const art = room.danger ? null : here ? player : symbol?.(room);
    const side = here || art || room.danger ? BOX : 16;
    const box = { x: x - side / 2, y: y - side / 2, width: side, height: side, rx: here || round ? side / 2 : 5 };
    if (art?.scene) {
      group.dataset.scene = art.scene;
      if (base) make('rect', { ...box, y: box.y + 2, class: 'base' }, group);
    }
    make('rect', { ...box, class: 'box' }, group);
    if (here && !room.danger) make('circle', { cx: x, cy: y, r: 4, class: 'location' }, group);
    if (!art) return;
    const { href, size, lift, kind } = art;
    make('use', { x: x - size / 2, y: y - size / 2 - lift, width: size, height: size, href, class: kind }, group);
  };
}

function style(id, label, token, ground = () => {}, plane = grid) {
  return Object.freeze({ id, label, token, plane, ground: (make, group, rooms) => ground(make, group, rooms, plane.step) });
}

const illustrated = style('illustrated', 'Illustrated', pieces(ink), paintTiles);
export const mapStyles = Object.freeze([
  style('plain', 'Plain', pieces()),
  illustrated,
  style('relief', 'Relief', pieces(miniature, { base: true })),
  style('tabletop', 'Tabletop', pieces(miniature, { round: true, player: traveler }), paintBoard, winding),
]);

export function mapStyle(id, legacyScenery) {
  if (id == null && legacyScenery === '0') id = 'plain';
  return mapStyles.find(item => item.id === id) ?? illustrated;
}
