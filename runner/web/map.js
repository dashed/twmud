// The map: the rooms this character has been in, and the exits seen from them.
//
// Layout. The world is not a grid: some exits do not lead back, and some lead elsewhere
// than their direction says. Zones are no guide either: the streets of Sanctuary belong
// to two zones in turn. So rooms are laid out by how they were reached. A room is placed
// once, the first time it is seen, and keeps its place: one step from a room already
// placed that leads to it (north is up, east is right), or from which it leads, the room
// just left first. If that cell is taken, it goes one or two cells further the same way,
// else to the nearest free cell. A room reached with no known way from a placed room (a
// teleport, a death) starts a new part of the map with a grid of its own, and the map
// shows the part the character is in. Up and down change the level, and one level is
// shown at a time. An exit is drawn straight when its two rooms sit one step apart in its
// direction, and bent and dashed when they do not, so a twisted exit shows.
//
// The server gives no number for a room that cannot be told from another (mazes), and no
// room at all where the character cannot see. Neither is placed: the map says so instead.
//
// Memory. Each character's map is kept in this browser's localStorage, at most ROOMS_MAX
// rooms each (the oldest seen go first) and CHARACTERS_MAX characters (the longest unplayed
// goes). What is read back is checked like anything else from outside.

export const ROOMS_MAX = 3000;
export const CHARACTERS_MAX = 6;
const NAME_MAX = 160;
const DOOR_MAX = 40;
const COORD_MAX = 100000;
const STORE = 'tw.map.1.';
const INDEX = 'tw.maps.1';

export const DIRECTIONS = ['n', 'e', 's', 'w', 'u', 'd'];
export const WORDS = { n: 'north', e: 'east', s: 'south', w: 'west', u: 'up', d: 'down' };
const STEP = { n: [0, -1, 0], e: [1, 0, 0], s: [0, 1, 0], w: [-1, 0, 0], u: [0, 0, 1], d: [0, 0, -1] };
const BACK = { n: 's', e: 'w', s: 'n', w: 'e', u: 'd', d: 'u' };

const isRoomNumber = (n) => Number.isInteger(n) && n >= 0 && n < 1e7;
const isCoord = (n) => Number.isInteger(n) && Math.abs(n) <= COORD_MAX;
const text = (s, max) => (typeof s === 'string' ? s.slice(0, max) : '');

// The exits of a Room.Info message, or of a stored room, as {dir: {to, door, closed}}.
export function readExits(exits) {
  const out = {};
  if (!exits || typeof exits !== 'object') return out;
  for (const dir of DIRECTIONS) {
    const exit = exits[dir];
    if (!exit || typeof exit !== 'object') continue;
    const clean = {};
    if (isRoomNumber(exit.to)) clean.to = exit.to;
    if (typeof exit.door === 'string') clean.door = text(exit.door, DOOR_MAX);
    if (exit.closed === true) clean.closed = true;
    out[dir] = clean;
  }
  return out;
}

const cell = (part, x, y, z) => `${part}:${x},${y},${z}`;

export class Atlas {
  constructor() {
    this.rooms = new Map(); // number -> {num, name, part, x, y, z, exits, seen}
    this.parts = 0; // parts of the map so far
    this.cells = new Map(); // cell -> number
    this.clock = 0;
  }

  place(room) {
    this.rooms.set(room.num, room);
    this.cells.set(cell(room.part, room.x, room.y, room.z), room.num);
    this.parts = Math.max(this.parts, room.part + 1);
  }

  forget(room) {
    this.rooms.delete(room.num);
    const key = cell(room.part, room.x, room.y, room.z);
    if (this.cells.get(key) === room.num) this.cells.delete(key);
  }

  free(part, x, y, z) {
    return !this.cells.has(cell(part, x, y, z));
  }

  // Record the room a Room.Info message describes, having come from room `from`. Returns
  // the room, or null when it has no number.
  enter(info, from) {
    if (!info || !isRoomNumber(info.num)) return null;
    const exits = readExits(info.exits);
    const name = text(info.name, NAME_MAX);
    let room = this.rooms.get(info.num);
    if (room) {
      room.name = name;
      room.exits = exits;
      room.seen = ++this.clock;
      return room;
    }
    room = { num: info.num, name, part: 0, x: 0, y: 0, z: 0, exits, seen: ++this.clock };
    const [part, x, y, z, dir] = this.spot(room, this.rooms.get(from));
    room.part = part;
    Object.assign(room, this.nearestFree(part, x, y, z, dir));
    this.place(room);
    this.bound(room);
    return room;
  }

  // Where a new room belongs: next to a placed room it is joined to, or in a new part.
  spot(room, from) {
    const near = (other, dir) => {
      const [dx, dy, dz] = STEP[dir];
      return [other.part, other.x + dx, other.y + dy, other.z + dz, dir];
    };
    const joined = (other) => {
      for (const dir of DIRECTIONS) if (other.exits[dir]?.to === room.num) return near(other, dir);
      for (const dir of DIRECTIONS) if (room.exits[dir]?.to === other.num) return near(other, BACK[dir]);
      return null;
    };
    if (from) {
      const spot = joined(from);
      if (spot) return spot;
    }
    for (const other of this.rooms.values()) {
      const spot = joined(other);
      if (spot) return spot;
    }
    return [this.parts, 0, 0, 0, null];
  }

  nearestFree(part, x, y, z, dir) {
    if (this.free(part, x, y, z)) return { x, y, z };
    if (dir && dir !== 'u' && dir !== 'd') {
      const [dx, dy] = STEP[dir];
      for (let k = 1; k <= 2; k++) {
        if (this.free(part, x + dx * k, y + dy * k, z)) return { x: x + dx * k, y: y + dy * k, z };
      }
    }
    for (let r = 1; r <= 64; r++) {
      let best = null;
      for (let i = -r; i <= r; i++) {
        for (const [cx, cy] of [[x + i, y - r], [x + i, y + r], [x - r, y + i], [x + r, y + i]]) {
          if (!this.free(part, cx, cy, z)) continue;
          const d = (cx - x) ** 2 + (cy - y) ** 2;
          if (!best || d < best.d) best = { x: cx, y: cy, d };
        }
      }
      if (best) return { x: best.x, y: best.y, z };
    }
    return { x: x + 200, y, z };
  }

  // Keep at most ROOMS_MAX rooms: forget the longest unseen, never `keep`.
  bound(keep) {
    if (this.rooms.size <= ROOMS_MAX) return;
    const oldest = [...this.rooms.values()].sort((a, b) => a.seen - b.seen);
    for (const room of oldest.slice(0, this.rooms.size - ROOMS_MAX + Math.floor(ROOMS_MAX / 20))) {
      if (room !== keep) this.forget(room);
    }
  }

  // The directions that lead from room `from` to room `to` through known open exits, or null.
  path(from, to, limit = 200) {
    if (from === to || !this.rooms.has(from) || !this.rooms.has(to)) return null;
    const came = new Map([[from, null]]);
    let frontier = [from];
    for (let depth = 0; frontier.length > 0 && depth < limit; depth++) {
      const next = [];
      for (const num of frontier) {
        const room = this.rooms.get(num);
        for (const dir of DIRECTIONS) {
          const exit = room.exits[dir];
          if (!exit || exit.closed || exit.to === undefined || came.has(exit.to)) continue;
          if (!this.rooms.has(exit.to)) continue;
          came.set(exit.to, [num, dir]);
          if (exit.to === to) {
            const steps = [];
            for (let at = to; at !== from; at = came.get(at)[0]) steps.push(came.get(at)[1]);
            return steps.reverse();
          }
          next.push(exit.to);
        }
      }
      frontier = next;
    }
    return null;
  }

  toJSON() {
    return {
      v: 1,
      clock: this.clock,
      rooms: [...this.rooms.values()].map((r) => [r.num, r.name, r.part, r.x, r.y, r.z, r.exits, r.seen]),
    };
  }

  static fromJSON(data) {
    const atlas = new Atlas();
    if (!data || data.v !== 1 || !Array.isArray(data.rooms)) return atlas;
    for (const entry of data.rooms.slice(0, ROOMS_MAX)) {
      if (!Array.isArray(entry)) continue;
      const [num, name, part, x, y, z, exits, seen] = entry;
      if (!isRoomNumber(num) || atlas.rooms.has(num) || !isRoomNumber(part)) continue;
      if (!isCoord(x) || !isCoord(y) || !isCoord(z) || !atlas.free(part, x, y, z)) continue;
      const room = { num, name: text(name, NAME_MAX), part, x, y, z, exits: readExits(exits), seen: 0 };
      room.seen = Number.isSafeInteger(seen) ? seen : 0;
      atlas.place(room);
    }
    atlas.clock = Math.max(0, ...[...atlas.rooms.values()].map((r) => r.seen));
    return atlas;
  }
}

// Each character's atlas in localStorage, a few characters at most.
export class Memory {
  constructor(storage) {
    this.storage = storage;
    this.saved = true;
  }

  key(character) {
    return STORE + encodeURIComponent(character.toLowerCase().slice(0, 40));
  }

  index() {
    try {
      const index = JSON.parse(this.storage.getItem(INDEX) || '{}');
      return index && typeof index === 'object' && !Array.isArray(index) ? index : {};
    } catch {
      return {};
    }
  }

  load(character) {
    try {
      return Atlas.fromJSON(JSON.parse(this.storage.getItem(this.key(character)) || 'null'));
    } catch {
      return new Atlas();
    }
  }

  save(character, atlas) {
    const index = this.index();
    index[this.key(character)] = Date.now();
    const keys = Object.keys(index).sort((a, b) => index[b] - index[a]);
    for (const old of keys.slice(CHARACTERS_MAX)) {
      this.storage.removeItem(old);
      delete index[old];
    }
    const text = JSON.stringify(atlas);
    for (;;) {
      try {
        this.storage.setItem(INDEX, JSON.stringify(index));
        this.storage.setItem(this.key(character), text);
        this.saved = true;
        return true;
      } catch {
        // Full: give up the longest unplayed other character's map, if there is one.
        const others = Object.keys(index)
          .filter((k) => k !== this.key(character))
          .sort((a, b) => index[a] - index[b]);
        if (others.length === 0) {
          this.saved = false;
          return false;
        }
        this.storage.removeItem(others[0]);
        delete index[others[0]];
      }
    }
  }
}

// Drawing. One grid cell is CELL units; the view is moved and zoomed as a whole.
const SVG = 'http://www.w3.org/2000/svg';
const CELL = 44;
const BOX = 22;
const ZOOM_MIN = 0.35;
const ZOOM_MAX = 3;

function make(name, attributes = {}, parent = null) {
  const element = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, String(value));
  if (parent) parent.append(element);
  return element;
}

export class MapView {
  // `onPick` is told the number of a room that was clicked.
  constructor(container, svg, { onPick = () => {}, onView = () => {} } = {}) {
    this.container = container;
    this.svg = svg;
    this.onPick = onPick;
    this.onView = onView;
    this.scale = 1;
    this.x = 0; // the screen position of the grid's origin
    this.y = 0;
    this.atlas = null;
    this.here = null;
    this.level = null;
    this.part = null;
    const defs = make('defs', {}, svg);
    const arrow = make('marker', {
      id: 'arrow', viewBox: '0 0 8 8', refX: 7, refY: 4, markerWidth: 7, markerHeight: 7, orient: 'auto-start-reverse',
    }, defs);
    make('path', { d: 'M0 0L8 4L0 8z', class: 'arrow' }, arrow);
    const grid = make('pattern', { id: 'grid', width: CELL, height: CELL, patternUnits: 'userSpaceOnUse', x: -CELL / 2, y: -CELL / 2 }, defs);
    make('circle', { cx: CELL / 2, cy: CELL / 2, r: 1, class: 'grid-dot' }, grid);
    this.view = make('g', { class: 'view' }, svg);
    make('rect', { x: -COORD_MAX, y: -COORD_MAX, width: 2 * COORD_MAX, height: 2 * COORD_MAX, fill: 'url(#grid)' }, this.view);
    this.layer = make('g', {}, this.view);
    this.listen();
  }

  // Draw the rooms of `here`'s part and level; with `here` null, keep the last place.
  show(atlas, here) {
    this.atlas = atlas;
    this.here = here;
    if (here) {
      this.part = here.part;
      this.level = here.z;
    }
    this.draw();
    if (here) this.centre(true);
  }

  // Show nothing, as before any room.
  clear() {
    this.atlas = null;
    this.here = null;
    this.part = null;
    this.level = null;
    this.draw();
  }

  draw() {
    this.layer.replaceChildren();
    const atlas = this.atlas;
    if (!atlas || this.part === null) return;
    const links = make('g', { class: 'links' }, this.layer);
    const rooms = make('g', { class: 'rooms' }, this.layer);
    const drawn = new Set();
    const on = (room) => room && room.part === this.part && room.z === this.level;
    const centre = (room) => [room.x * CELL, room.y * CELL];
    for (const room of atlas.rooms.values()) {
      if (!on(room)) continue;
      const [cx, cy] = centre(room);
      for (const dir of ['n', 'e', 's', 'w']) {
        const exit = room.exits[dir];
        if (!exit) continue;
        const [dx, dy] = STEP[dir];
        const other = exit.to === undefined ? null : atlas.rooms.get(exit.to);
        if (on(other)) {
          const back = other.exits[BACK[dir]]?.to === room.num;
          const key = back ? [Math.min(room.num, other.num), Math.max(room.num, other.num)].join('-') : `${room.num}>${other.num}`;
          if (drawn.has(key)) continue;
          drawn.add(key);
          const [ox, oy] = centre(other);
          const straight = other.x === room.x + dx && other.y === room.y + dy;
          const kind = ['link', straight ? '' : 'bent', back ? '' : 'oneway'].join(' ').trim();
          let d;
          if (straight) {
            d = `M${cx} ${cy}L${ox} ${oy}`;
          } else {
            // Leave in the exit's direction, then bend to the other room.
            const sx = cx + dx * BOX;
            const sy = cy + dy * BOX;
            d = `M${cx} ${cy}L${sx} ${sy}Q${sx + dx * CELL * 0.6} ${sy + dy * CELL * 0.6} ${ox} ${oy}`;
          }
          const path = make('path', { d, class: kind }, links);
          if (!back) path.setAttribute('marker-end', 'url(#arrow)');
          const otherSide = back ? other.exits[BACK[dir]] : {};
          const door = {
            door: exit.door ?? otherSide.door,
            closed: Boolean(exit.closed || otherSide.closed),
          };
          const at = straight ? CELL / 2 : BOX * 0.75;
          if (door.door !== undefined || door.closed) this.door(links, cx + dx * at, cy + dy * at, dir, door);
        } else {
          // An exit to a room not drawn here: unknown, in another part, on another level.
          const away = other ? (other.part !== this.part ? 'away' : 'level') : 'unknown';
          const ex = cx + dx * CELL * 0.45;
          const ey = cy + dy * CELL * 0.45;
          make('path', { d: `M${cx} ${cy}L${ex} ${ey}`, class: `stub ${away}` }, links);
          const end = make('circle', { cx: ex, cy: ey, r: 2.5, class: `stub-end ${away}` }, links);
          if (other) make('title', {}, end).textContent = other.name;
          if (exit.door !== undefined || exit.closed) this.door(links, cx + dx * BOX * 0.75, cy + dy * BOX * 0.75, dir, exit);
        }
      }
    }
    for (const room of atlas.rooms.values()) {
      if (!on(room)) continue;
      const [cx, cy] = centre(room);
      const here = this.here && room.num === this.here.num;
      const group = make('g', { class: here ? 'room here' : 'room', 'data-num': room.num }, rooms);
      make('title', {}, group).textContent = room.name;
      if (here) make('circle', { cx, cy, r: BOX * 0.95, class: 'here-ring' }, group);
      make('rect', { x: cx - BOX / 2, y: cy - BOX / 2, width: BOX, height: BOX, rx: 4, class: 'box' }, group);
      if (room.exits.u) this.updown(group, cx, cy, 'u', room.exits.u);
      if (room.exits.d) this.updown(group, cx, cy, 'd', room.exits.d);
    }
  }

  door(parent, x, y, dir, exit) {
    const across = dir === 'n' || dir === 's';
    const h = 5;
    const d = across ? `M${x - h} ${y}L${x + h} ${y}` : `M${x} ${y - h}L${x} ${y + h}`;
    make('path', { d, class: exit.closed ? 'door closed' : 'door' }, parent);
  }

  updown(group, cx, cy, dir, exit) {
    const s = 4;
    const x = dir === 'u' ? cx + BOX / 2 - 6 : cx - BOX / 2 + 6;
    const y = dir === 'u' ? cy - BOX / 2 + 6 : cy + BOX / 2 - 6;
    const d = dir === 'u'
      ? `M${x - s} ${y + s * 0.6}L${x} ${y - s * 0.6}L${x + s} ${y + s * 0.6}z`
      : `M${x - s} ${y - s * 0.6}L${x} ${y + s * 0.6}L${x + s} ${y - s * 0.6}z`;
    make('path', { d, class: exit.closed ? 'updown closed' : 'updown' }, group);
  }

  apply(smooth) {
    this.view.classList.toggle('smooth', smooth);
    this.view.style.transform = `translate(${this.x}px, ${this.y}px) scale(${this.scale})`;
    this.onView(this);
  }

  size() {
    const box = this.svg.getBoundingClientRect();
    return [box.width, box.height];
  }

  centre(smooth = false) {
    const room = this.here;
    if (!room) return;
    const [w, h] = this.size();
    this.x = w / 2 - room.x * CELL * this.scale;
    this.y = h / 2 - room.y * CELL * this.scale;
    this.apply(smooth);
  }

  zoom(factor, at = null) {
    const [w, h] = this.size();
    const [px, py] = at || [w / 2, h / 2];
    const scale = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, this.scale * factor));
    const k = scale / this.scale;
    this.x = px - (px - this.x) * k;
    this.y = py - (py - this.y) * k;
    this.scale = scale;
    this.apply(false);
  }

  pan(dx, dy) {
    this.x += dx;
    this.y += dy;
    this.apply(false);
  }

  listen() {
    const pointers = new Map();
    let moved = 0;
    let pinch = null;
    const svg = this.svg;
    svg.addEventListener('pointerdown', (event) => {
      if (event.button !== 0) return;
      svg.setPointerCapture(event.pointerId);
      pointers.set(event.pointerId, [event.clientX, event.clientY]);
      if (pointers.size === 1) moved = 0;
      if (pointers.size === 2) {
        const [a, b] = [...pointers.values()];
        pinch = Math.hypot(a[0] - b[0], a[1] - b[1]);
      }
    });
    svg.addEventListener('pointermove', (event) => {
      const last = pointers.get(event.pointerId);
      if (!last) return;
      const dx = event.clientX - last[0];
      const dy = event.clientY - last[1];
      pointers.set(event.pointerId, [event.clientX, event.clientY]);
      moved += Math.abs(dx) + Math.abs(dy);
      if (pointers.size === 1) {
        this.pan(dx, dy);
      } else if (pointers.size === 2 && pinch) {
        const [a, b] = [...pointers.values()];
        const distance = Math.hypot(a[0] - b[0], a[1] - b[1]);
        const box = svg.getBoundingClientRect();
        this.zoom(distance / pinch, [(a[0] + b[0]) / 2 - box.left, (a[1] + b[1]) / 2 - box.top]);
        pinch = distance;
      }
    });
    const up = (event) => {
      if (!pointers.has(event.pointerId)) return;
      pointers.delete(event.pointerId);
      if (pointers.size < 2) pinch = null;
      if (event.type === 'pointerup' && pointers.size === 0 && moved < 6) {
        const room = document.elementFromPoint(event.clientX, event.clientY)?.closest('.room');
        if (room && svg.contains(room)) this.onPick(Number(room.getAttribute('data-num')));
      }
    };
    svg.addEventListener('pointerup', up);
    svg.addEventListener('pointercancel', up);
    svg.addEventListener('wheel', (event) => {
      event.preventDefault();
      const box = svg.getBoundingClientRect();
      const lines = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? 400 : 1;
      this.zoom(Math.exp(-event.deltaY * lines * 0.0015), [event.clientX - box.left, event.clientY - box.top]);
    }, { passive: false });
    this.container.addEventListener('keydown', (event) => {
      if (event.target !== this.container || event.altKey || event.ctrlKey || event.metaKey) return;
      const step = 48;
      const keys = {
        ArrowLeft: () => this.pan(step, 0),
        ArrowRight: () => this.pan(-step, 0),
        ArrowUp: () => this.pan(0, step),
        ArrowDown: () => this.pan(0, -step),
        '+': () => this.zoom(1.25),
        '=': () => this.zoom(1.25),
        '-': () => this.zoom(0.8),
        c: () => this.centre(true),
        C: () => this.centre(true),
      };
      if (keys[event.key]) {
        event.preventDefault();
        keys[event.key]();
      }
    });
    new ResizeObserver(() => this.centre(false)).observe(svg);
  }
}
