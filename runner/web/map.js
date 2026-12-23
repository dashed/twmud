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
// shown at a time, with the one above and the one below behind it if the player wants. An
// exit is drawn straight when its two rooms sit one step apart in its direction, and bent
// and dashed when they do not, so a twisted exit shows.
//
// Zones. The map is read from the character's zone: rooms of other zones have another colour,
// and a sign says where a way leads into one.
//
// The server gives no number for a room that cannot be told from another (mazes), and no
// room at all where the character cannot see. Neither is placed: the map says so instead.
// Nor does it say where a closed door leads, or an exit into the dark. The map keeps what it
// was told of the same exit before.
//
// Ways. Some rooms are left by no exit: a coach rides on by itself, a word opens a portal. A
// room keeps such ways, each with the line that the player typed, or none where the room
// carries them on. walk.js finds them out and walks them.
//
// Marks. The player can write a note on a room, and mark it as dangerous: no path goes
// through it.
//
// Memory. Each character's map is kept in this browser's localStorage, at most ROOMS_MAX
// rooms each (the oldest seen go first, and those that the player marked last) and
// CHARACTERS_MAX characters (the longest unplayed goes). What is read back is checked like
// anything else from outside.

export const ROOMS_MAX = 3000;
export const CHARACTERS_MAX = 6;
export const NOTE_MAX = 200;
export const WAYS_MAX = 8;
const LINE_MAX = 80;
const NAME_MAX = 160;
const ZONE_MAX = 60;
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

// What a step costs, in steps. A room that carries the player on takes a while. A door that
// did not open is tried again only when there is no other way.
const DOOR_COST = 3;
const STUCK_COST = 1000;
const LINE_COST = 3;
const WAIT_COST = 30;

// The word that opens a closed exit's door, or null: it goes into a command.
export const doorWord = (exit) => (/^[A-Za-z]{1,40}$/.test(exit.door ?? '') ? exit.door : null);

// A command that the map may type again: one line of what can be typed. Else null.
export function readLine(line) {
  if (typeof line !== 'string') return null;
  const clean = line.trim();
  return clean !== '' && clean.length <= LINE_MAX && !/\p{Cc}/u.test(clean) ? clean : null;
}

// The line of a way: one that may be typed, or '' where the room carries the player on.
const isLine = (line) => line === '' || (typeof line === 'string' && readLine(line) === line);

// A room's ways, as [{line, to}].
function readWays(ways) {
  if (!Array.isArray(ways)) return [];
  return ways
    .filter((way) => way && isRoomNumber(way.to) && isLine(way.line))
    .slice(0, WAYS_MAX)
    .map(({ line, to }) => ({ line, to }));
}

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
    // number -> {num, name, zone, part, x, y, z, exits, seen, note, danger, ways}
    this.rooms = new Map();
    this.parts = 0; // parts of the map so far
    this.cells = new Map(); // cell -> number
    this.clock = 0;
    // The line that takes the character to one room from anywhere, {line, to}, if the player
    // allowed the map to type it.
    this.recall = null;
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
    const zone = text(info.zone?.name, ZONE_MAX).trim();
    let room = this.rooms.get(info.num);
    if (room) {
      for (const dir of DIRECTIONS) {
        if (exits[dir] && exits[dir].to === undefined && room.exits[dir]?.to !== undefined) {
          exits[dir].to = room.exits[dir].to;
        }
      }
      room.name = name;
      room.zone = zone;
      room.exits = exits;
      room.seen = ++this.clock;
      return room;
    }
    room = {
      num: info.num, name, zone, part: 0, x: 0, y: 0, z: 0, exits, seen: ++this.clock, note: '', danger: false, ways: [],
    };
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

  // Keep at most ROOMS_MAX rooms: forget the longest unseen, never `keep`, and those with a
  // mark of the player's only when there are no others.
  bound(keep) {
    if (this.rooms.size <= ROOMS_MAX) return;
    const marked = (room) => Number(room.note !== '' || room.danger || room.ways.length > 0);
    const oldest = [...this.rooms.values()].sort((a, b) => marked(a) - marked(b) || a.seen - b.seen);
    for (const room of oldest.slice(0, this.rooms.size - ROOMS_MAX + Math.floor(ROOMS_MAX / 20))) {
      if (room !== keep) this.forget(room);
    }
  }

  // Remember that `line`, or no line at all, leads from one room to another. The same line
  // leads to one room only: the last it was seen to.
  addWay(from, line, to) {
    const room = this.rooms.get(from);
    if (!room || !isRoomNumber(to) || !isLine(line)) return false;
    this.dropWay(from, line);
    room.ways = [...room.ways, { line, to }].slice(-WAYS_MAX);
    return true;
  }

  dropWay(from, line) {
    const room = this.rooms.get(from);
    if (room) room.ways = room.ways.filter((way) => way.line !== line);
  }

  setRecall(line, to) {
    if (!isRoomNumber(to) || readLine(line) === null) return false;
    this.recall = { line, to };
    return true;
  }

  dropRecall() {
    this.recall = null;
  }

  // The game said that the character died in room `num`. Returns the room if that is news.
  died(num) {
    const room = this.rooms.get(num);
    if (!room || room.danger) return null;
    room.danger = true;
    if (room.note === '') room.note = 'You died here.';
    return room;
  }

  // The steps that can be taken from a room, each to a room on the map: {from, to, cost} and
  // the exit's `dir` or a way's `line`.
  steps(room, stuck) {
    const steps = [];
    for (const dir of DIRECTIONS) {
      const exit = room.exits[dir];
      if (!exit || (exit.closed && doorWord(exit) === null)) continue;
      const cost = !exit.closed ? 1 : stuck.has(`${room.num}${dir}`) ? STUCK_COST : DOOR_COST;
      steps.push({ from: room.num, to: exit.to, cost, dir });
    }
    for (const { line, to } of room.ways) {
      steps.push({ from: room.num, to, cost: line === '' ? WAIT_COST : LINE_COST, line });
    }
    return steps.filter((step) => this.rooms.has(step.to));
  }

  // The best way from room `from` to room `to`, as steps, or null when there is none. It
  // goes through no dangerous room, unless `dangers` is set. `stuck` has the doors that did
  // not open, each as the room's number and the direction.
  path(from, to, options) {
    if (from === to || !this.rooms.has(from) || !this.rooms.has(to)) return null;
    return this.search(from, to, options) ?? this.byRecall(from, to, options);
  }

  // By the recall. It costs the player something, so it is for what no other way leads to.
  byRecall(from, to, options = {}) {
    const home = this.rooms.get(this.recall?.to);
    if (!home || (home.danger && !options.dangers)) return null;
    const rest = home.num === to ? [] : this.search(home.num, to, options);
    return rest && [{ from, to: home.num, cost: LINE_COST, line: this.recall.line }, ...rest];
  }

  search(from, to, { stuck = new Set(), dangers = false } = {}) {
    const best = new Map([[from, { cost: 0, step: null }]]); // the best way found to each
    const open = new Set([from]);
    while (open.size > 0) {
      let at = null;
      for (const num of open) if (at === null || best.get(num).cost < best.get(at).cost) at = num;
      if (at === to) {
        const steps = [];
        for (let step = best.get(to).step; step; step = best.get(step.from).step) steps.push(step);
        return steps.reverse();
      }
      open.delete(at);
      for (const step of this.steps(this.rooms.get(at), stuck)) {
        if (this.rooms.get(step.to).danger && !dangers) continue;
        const cost = best.get(at).cost + step.cost;
        if (best.has(step.to) && best.get(step.to).cost <= cost) continue;
        best.set(step.to, { cost, step });
        open.add(step.to);
      }
    }
    return null;
  }

  // The rooms that a walk from room `from` can get to: those that `path` finds a way to.
  reach(from) {
    const found = new Set();
    const spread = (start) => {
      const open = [start];
      while (open.length > 0) {
        for (const { to } of this.steps(this.rooms.get(open.pop()), new Set())) {
          if (found.has(to) || this.rooms.get(to).danger) continue;
          found.add(to);
          open.push(to);
        }
      }
    };
    if (this.rooms.has(from)) spread(from);
    const home = this.rooms.get(this.recall?.to);
    if (home && !home.danger && !found.has(home.num)) {
      found.add(home.num);
      spread(home.num);
    }
    found.delete(from);
    return found;
  }

  // Whether any room on the map leads into room `num`.
  entered(num) {
    return [...this.rooms.values()].some((room) => room.num !== num && this.steps(room, new Set()).some(({ to }) => to === num));
  }

  // The levels of a part that have rooms, from the lowest.
  levels(part) {
    const levels = new Set();
    for (const room of this.rooms.values()) if (room.part === part) levels.add(room.z);
    return [...levels].sort((a, b) => a - b);
  }

  // The parts of the map, the last visited first: {part, rooms, name, seen}, with the name of
  // the room that it began with.
  places() {
    const places = new Map();
    for (const room of this.rooms.values()) {
      const place = places.get(room.part) ?? { part: room.part, rooms: 0, name: room.name, seen: 0 };
      places.set(room.part, place);
      place.rooms++;
      place.seen = Math.max(place.seen, room.seen);
      if (room.x === 0 && room.y === 0 && room.z === 0) place.name = room.name;
    }
    return [...places.values()].sort((a, b) => b.seen - a.seen);
  }

  toJSON() {
    return {
      v: 1,
      clock: this.clock,
      ...(this.recall && { recall: this.recall }),
      rooms: [...this.rooms.values()].map((r) => {
        const more = {};
        if (r.zone !== '') more.zone = r.zone;
        if (r.note !== '') more.note = r.note;
        if (r.danger) more.danger = true;
        if (r.ways.length > 0) more.ways = r.ways;
        const room = [r.num, r.name, r.part, r.x, r.y, r.z, r.exits, r.seen];
        return Object.keys(more).length > 0 ? [...room, more] : room;
      }),
    };
  }

  static fromJSON(data) {
    const atlas = new Atlas();
    if (!data || data.v !== 1 || !Array.isArray(data.rooms)) return atlas;
    for (const entry of data.rooms.slice(0, ROOMS_MAX)) {
      if (!Array.isArray(entry)) continue;
      const [num, name, part, x, y, z, exits, seen, more] = entry;
      if (!isRoomNumber(num) || atlas.rooms.has(num) || !isRoomNumber(part)) continue;
      if (!isCoord(x) || !isCoord(y) || !isCoord(z) || !atlas.free(part, x, y, z)) continue;
      const room = {
        num, name: text(name, NAME_MAX), part, x, y, z, exits: readExits(exits),
        zone: text(more?.zone, ZONE_MAX), // a map from before zones has none
        seen: Number.isSafeInteger(seen) ? seen : 0,
        note: text(more?.note, NOTE_MAX),
        danger: more?.danger === true,
        ways: readWays(more?.ways),
      };
      atlas.place(room);
    }
    atlas.setRecall(data.recall?.line, data.recall?.to);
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
const CLICK_MOVES = 6; // a pointer that moves less than this many pixels clicks
const HOLD = 500; // a finger held this long asks for a room's details, in milliseconds
const FLOOR_BOX = 18;
const FLOOR_SHIFT = 13; // the level above sits this far up and right of this one, the one below down and left
const CUT_WORDS = 'No way there from here that you know of';
const SIGN_HEIGHT = 12;
const SIGN_LETTER = 5.5; // about as wide as a letter of a sign is
const SIGN_APART = 6; // cells between two signs to the same zone, at least

// The signs at the ways out of `zone`: {text, x, y, anchor}, for the rooms of one level. They
// stand in the gaps between the rows of rooms, off what is in `taken` and off each other;
// where there is no space there is no sign. Boxes are [left, top, right, bottom].
export function signs(atlas, rooms, zone, taken = []) {
  const placed = [];
  if (zone === '') return placed;
  const boxes = [...taken];
  for (const room of rooms) {
    if (room.zone !== zone) continue;
    for (const dir of DIRECTIONS) {
      const other = atlas.rooms.get(room.exits[dir]?.to);
      if (!other || other.zone === '' || other.zone === zone) continue;
      const near = (sign) => sign.zone === other.zone
        && Math.max(Math.abs(sign.room.x - room.x), Math.abs(sign.room.y - room.y)) < SIGN_APART;
      if (placed.some(near)) continue;
      const [cx, cy] = [room.x * CELL, room.y * CELL];
      const [dx, dy, dz] = STEP[dir];
      const words = `${dz > 0 ? 'up ' : dz < 0 ? 'down ' : ''}to ${other.zone}`;
      const width = words.length * SIGN_LETTER;
      const gap = CELL / 2;
      // Beside a way north or south; over or under any other.
      const spots = dy !== 0
        ? [['start', cx + 5, cy + dy * gap], ['end', cx - 5, cy + dy * gap]]
        : [dz < 0 ? gap : -gap, dz < 0 ? -gap : gap].map((y) => ['middle', cx + dx * gap, cy + y]);
      for (const [anchor, x, y] of spots) {
        const left = anchor === 'start' ? x : anchor === 'end' ? x - width : x - width / 2;
        const box = [left, y - SIGN_HEIGHT / 2, left + width, y + SIGN_HEIGHT / 2];
        if (boxes.some((b) => box[0] < b[2] && b[0] < box[2] && box[1] < b[3] && b[1] < box[3])) continue;
        boxes.push(box);
        placed.push({ text: words, x, y, anchor, zone: other.zone, room });
        break;
      }
    }
  }
  return placed;
}

function make(name, attributes = {}, parent = null) {
  const element = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, String(value));
  if (parent) parent.append(element);
  return element;
}

export class MapView {
  // `onPick` is told the number of a room that was clicked, `onDetails` that of one that was
  // clicked with the right button or held, and `onView` that something else is shown.
  constructor(container, svg, { onPick = () => {}, onDetails = () => {}, onView = () => {} } = {}) {
    this.container = container;
    this.svg = svg;
    this.onPick = onPick;
    this.onDetails = onDetails;
    this.onView = onView;
    this.scale = 1;
    this.x = 0; // the screen position of the grid's origin
    this.y = 0;
    this.atlas = null;
    this.here = null;
    this.level = null;
    this.part = null;
    this.following = true; // the map keeps to the character, until the player moves it
    this.picked = null; // the room whose details are shown
    this.floors = true; // whether the levels above and below show through
    const defs = make('defs', {}, svg);
    const arrow = make('marker', {
      id: 'arrow', viewBox: '0 0 8 8', refX: 7, refY: 4, markerWidth: 7, markerHeight: 7, orient: 'auto-start-reverse',
    }, defs);
    make('path', { d: 'M0 0L8 4L0 8z', class: 'arrow' }, arrow);
    for (const id of ['above', 'below']) {
      const small = make('marker', { id: `${id}-arrow`, viewBox: '0 0 8 8', refX: 4, refY: 4, markerWidth: 6, markerHeight: 6, orient: 'auto', class: id }, defs);
      make('path', { d: 'M0 0L8 4L0 8z', class: 'floor-mark' }, small);
    }
    const grid = make('pattern', { id: 'grid', width: CELL, height: CELL, patternUnits: 'userSpaceOnUse', x: -CELL / 2, y: -CELL / 2 }, defs);
    make('circle', { cx: CELL / 2, cy: CELL / 2, r: 1, class: 'grid-dot' }, grid);
    this.view = make('g', { class: 'view' }, svg);
    make('rect', { x: -COORD_MAX, y: -COORD_MAX, width: 2 * COORD_MAX, height: 2 * COORD_MAX, fill: 'url(#grid)' }, this.view);
    this.layer = make('g', {}, this.view);
    this.listen();
  }

  // Draw the map with the character in `here`, or, with null, where the map cannot tell. It
  // goes to them when they have moved; otherwise it stays with what the player looks at.
  show(atlas, here) {
    const moved = here !== null && here.num !== this.here?.num;
    this.atlas = atlas;
    this.here = here;
    if (moved) this.follow();
    else this.draw();
  }

  // Back to the character.
  follow() {
    if (this.here) {
      this.part = this.here.part;
      this.level = this.here.z;
    }
    this.draw();
    this.centre(true);
  }

  // Look at another part or level: at the same place if it has a room in view, else at the
  // room seen last there.
  look(part, level = null) {
    const seen = [...this.atlas.rooms.values()]
      .filter((room) => room.part === part && (level === null || room.z === level))
      .sort((a, b) => b.seen - a.seen);
    if (seen.length === 0) return;
    const stay = part === this.part;
    this.part = part;
    this.level = seen[0].z;
    this.following = false;
    this.draw();
    const [w, h] = this.size();
    const inView = ({ x, y }) => {
      const [px, py] = [this.x + x * CELL * this.scale, this.y + y * CELL * this.scale];
      return px >= 0 && px <= w && py >= 0 && py <= h;
    };
    if (!stay || !seen.some((room) => room.z === this.level && inView(room))) this.goTo(seen[0]);
    this.onView(this);
  }

  // The next level up (1) or down (-1) that has rooms, or null.
  next(by) {
    if (!this.atlas || this.part === null) return null;
    const levels = this.atlas.levels(this.part).filter((z) => (z - this.level) * by > 0);
    return levels.length === 0 ? null : by > 0 ? levels[0] : levels[levels.length - 1];
  }

  pick(num) {
    this.picked = num;
    this.draw();
  }

  // Whether to show the levels above and below behind this one.
  showFloors(shown) {
    this.floors = shown;
    this.draw();
  }

  // The zone that the map is read from: the character's, or in another part that of the room
  // seen last.
  zone(rooms) {
    if (this.here && this.here.part === this.part) return this.here.zone;
    return rooms.reduce((last, room) => (last && last.seen > room.seen ? last : room), null)?.zone ?? '';
  }

  // Show nothing, as before any room.
  clear() {
    this.atlas = null;
    this.here = null;
    this.part = null;
    this.level = null;
    this.following = true;
    this.picked = null;
    this.draw();
  }

  draw() {
    this.layer.replaceChildren();
    const atlas = this.atlas;
    if (!atlas || this.part === null) return;
    const floors = make('g', {}, this.layer);
    const links = make('g', { class: 'links' }, this.layer);
    const rooms = make('g', { class: 'rooms' }, this.layer);
    const drawn = new Set();
    const on = (room) => room && room.part === this.part && room.z === this.level;
    const centre = (room) => [room.x * CELL, room.y * CELL];
    const shown = [...atlas.rooms.values()].filter(on);
    const zone = this.zone(shown);
    const reach = this.reach();
    // What a sign must not hide, as boxes: doors, and the rooms behind.
    const taken = [];
    if (this.floors) for (const by of [-1, 1]) taken.push(...this.floor(floors, by, reach));
    const door = (x, y, dir, exit) => {
      this.door(links, x, y, dir, exit);
      taken.push([x - 6, y - 6, x + 6, y + 6]);
    };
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
          const both = {
            door: exit.door ?? otherSide.door,
            closed: Boolean(exit.closed || otherSide.closed),
          };
          const at = straight ? CELL / 2 : BOX * 0.75;
          if (both.door !== undefined || both.closed) door(cx + dx * at, cy + dy * at, dir, both);
        } else {
          // An exit to a room not drawn here: unknown, in another part, on another level.
          const away = other ? (other.part !== this.part ? 'away' : 'level') : 'unknown';
          const ex = cx + dx * CELL * 0.45;
          const ey = cy + dy * CELL * 0.45;
          make('path', { d: `M${cx} ${cy}L${ex} ${ey}`, class: `stub ${away}` }, links);
          const end = make('circle', { cx: ex, cy: ey, r: 2.5, class: `stub-end ${away}` }, links);
          if (other) make('title', {}, end).textContent = other.name;
          if (exit.door !== undefined || exit.closed) door(cx + dx * BOX * 0.75, cy + dy * BOX * 0.75, dir, exit);
        }
      }
    }
    for (const room of atlas.rooms.values()) {
      if (!on(room)) continue;
      const [cx, cy] = centre(room);
      for (const { to } of room.ways) {
        const other = atlas.rooms.get(to);
        if (!on(other)) continue;
        const [ox, oy] = centre(other);
        make('path', { d: `M${cx} ${cy}Q${(cx + ox) / 2 + (oy - cy) / 4} ${(cy + oy) / 2 - (ox - cx) / 4} ${ox} ${oy}`, class: 'link way', 'marker-end': 'url(#arrow)' }, links);
      }
    }
    for (const room of atlas.rooms.values()) {
      if (!on(room)) continue;
      const [cx, cy] = centre(room);
      const here = this.here && room.num === this.here.num;
      const abroad = zone !== '' && room.zone !== '' && room.zone !== zone;
      const kinds = ['room', here ? 'here' : '', abroad ? 'abroad' : '', room.danger ? 'danger' : '', reach(room) ? '' : 'cut', room.num === this.picked ? 'picked' : ''];
      const group = make('g', { class: kinds.filter(Boolean).join(' '), 'data-num': room.num }, rooms);
      const ways = room.ways.map(({ line, to }) => `${line || 'carried on'} → ${atlas.rooms.get(to)?.name ?? 'a room not on the map'}`);
      make('title', {}, group).textContent = [room.name, abroad ? room.zone : '', room.danger ? 'Dangerous' : '', reach(room) ? '' : CUT_WORDS, room.note, ...ways].filter(Boolean).join('\n');
      if (here || room.num === this.picked) make('circle', { cx, cy, r: BOX * 0.95, class: 'ring' }, group);
      make('rect', { x: cx - BOX / 2, y: cy - BOX / 2, width: BOX, height: BOX, rx: 4, class: 'box' }, group);
      if (room.danger) make('path', { d: `M${cx} ${cy - 5}V${cy + 1}M${cx} ${cy + 5}V${cy + 5}`, class: 'danger-mark' }, group);
      if (room.note !== '') make('circle', { cx: cx - BOX / 2 + 5, cy: cy - BOX / 2 + 5, r: 2.5, class: 'note-mark' }, group);
      if (room.ways.length > 0) {
        const [x, y] = [cx + BOX / 2 - 5, cy + BOX / 2 - 5];
        make('path', { d: `M${x} ${y - 3.5}L${x + 3.5} ${y}L${x} ${y + 3.5}L${x - 3.5} ${y}z`, class: 'way-mark' }, group);
      }
      if (room.exits.u) this.updown(group, cx, cy, 'u', room.exits.u);
      if (room.exits.d) this.updown(group, cx, cy, 'd', room.exits.d);
    }
    for (const { text: words, x, y, anchor } of signs(atlas, shown, zone, taken)) {
      make('text', { x, y, 'text-anchor': anchor, class: 'sign' }, this.layer).textContent = words;
    }
  }

  // Tells of a room whether the map would walk there. A dangerous one has its own mark.
  reach() {
    const { atlas, here } = this;
    if (!here) return () => true;
    const open = atlas.reach(here.num);
    return (room) => room.num === here.num || room.danger || open.has(room.num);
  }

  // Draw the level above (1) or below (-1) behind this one, in its own colour: its rooms, a
  // little to the side so that they do not hide, with an arrow in the corner that shows, the
  // ways between them, and the stairs between them and this level. Returns the rooms' boxes.
  floor(floors, by, reach) {
    const layer = make('g', { class: `floor ${by > 0 ? 'above' : 'below'}` }, floors);
    const { atlas, part, level } = this;
    const on = (room, z) => room && room.part === part && room.z === z;
    const at = (room) => (room.z === level
      ? [room.x * CELL, room.y * CELL]
      : [room.x * CELL + by * FLOOR_SHIFT, room.y * CELL - by * FLOOR_SHIFT]);
    const rooms = [];
    // Under the rooms, so what shows of short stairs is little; the arrow is half-way.
    const link = (room, dir, kind) => {
      const other = atlas.rooms.get(room.exits[dir].to);
      const [[ax, ay], [bx, bend]] = [at(room), at(other)];
      const path = make('path', { d: `M${ax} ${ay}L${(ax + bx) / 2} ${(ay + bend) / 2}L${bx} ${bend}`, class: `link ${kind}` }, layer);
      if (other.exits[BACK[dir]]?.to !== room.num) path.setAttribute('marker-mid', `url(#${by > 0 ? 'above' : 'below'}-arrow)`);
    };
    for (const room of atlas.rooms.values()) {
      const there = on(room, level + by);
      if (there) rooms.push(room);
      if (!there && !on(room, level)) continue;
      for (const dir of DIRECTIONS) {
        const other = atlas.rooms.get(room.exits[dir]?.to);
        const stairs = dir === 'u' || dir === 'd';
        if (there ? on(other, stairs ? level : level + by) : stairs && on(other, level + by)) link(room, dir, stairs ? 'stairs' : '');
      }
    }
    for (const room of rooms) {
      const [cx, cy] = at(room);
      const kinds = ['room', room.num === this.here?.num ? 'here' : '', room.danger ? 'danger' : '', reach(room) ? '' : 'cut', room.num === this.picked ? 'picked' : ''];
      const group = make('g', { class: kinds.filter(Boolean).join(' '), 'data-num': room.num }, layer);
      make('title', {}, group).textContent = [room.name, by > 0 ? 'One level up' : 'One level down', room.danger ? 'Dangerous' : '', reach(room) ? '' : CUT_WORDS, room.note].filter(Boolean).join('\n');
      make('rect', { x: cx - FLOOR_BOX / 2, y: cy - FLOOR_BOX / 2, width: FLOOR_BOX, height: FLOOR_BOX, rx: 3, class: 'box' }, group);
      const [x, y] = [cx + by * 3.5, cy - by * 3.5];
      make('path', { d: `M${x - 3.5} ${y + by * 2.2}L${x} ${y - by * 2.2}L${x + 3.5} ${y + by * 2.2}z`, class: 'floor-mark' }, group);
    }
    return rooms.map(at).map(([x, y]) => [x - FLOOR_BOX / 2, y - FLOOR_BOX / 2, x + FLOOR_BOX / 2, y + FLOOR_BOX / 2]);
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
    if (!this.here) return;
    this.goTo(this.here, smooth);
    this.following = true;
  }

  // Put a room in the middle.
  goTo(room, smooth = false) {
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
    this.following = false;
    this.x += dx;
    this.y += dy;
    this.apply(false);
  }

  listen() {
    const pointers = new Map();
    let moved = 0;
    let pinch = null;
    let held = null;
    const svg = this.svg;
    const roomAt = (event) => {
      const room = document.elementFromPoint(event.clientX, event.clientY)?.closest('.room');
      return room && svg.contains(room) ? Number(room.getAttribute('data-num')) : null;
    };
    // A click with the right button, or a finger held still: not a click any more.
    const details = (event) => {
      clearTimeout(held);
      const num = roomAt(event);
      if (num === null) return false;
      moved = Infinity;
      this.onDetails(num);
      return true;
    };
    svg.addEventListener('contextmenu', (event) => {
      if (details(event)) event.preventDefault();
    });
    // The details can open under the finger: lifting it must press nothing there. The end of
    // a touch goes to what it began on, which a redrawn map does not have any more.
    svg.addEventListener('touchstart', ({ target }) => {
      target.addEventListener('touchend', (event) => {
        if (moved === Infinity) event.preventDefault();
      }, { once: true, passive: false });
    }, { passive: true });
    svg.addEventListener('pointerdown', (event) => {
      if (event.button !== 0) return;
      svg.setPointerCapture(event.pointerId);
      pointers.set(event.pointerId, [event.clientX, event.clientY]);
      clearTimeout(held);
      if (pointers.size === 1) {
        moved = 0;
        if (event.pointerType !== 'mouse') held = setTimeout(() => details(event), HOLD);
      }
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
      if (moved >= CLICK_MOVES) clearTimeout(held);
      if (pointers.size === 1) {
        // A hand is never quite still: a click moves nothing.
        if (moved >= CLICK_MOVES) this.pan(dx, dy);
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
      clearTimeout(held);
      if (pointers.size < 2) pinch = null;
      if (event.type === 'pointerup' && pointers.size === 0 && moved < CLICK_MOVES) {
        const num = roomAt(event);
        if (num !== null) this.onPick(num);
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
        c: () => this.follow(),
        C: () => this.follow(),
        PageUp: () => this.next(1) !== null && this.look(this.part, this.next(1)),
        PageDown: () => this.next(-1) !== null && this.look(this.part, this.next(-1)),
      };
      if (keys[event.key]) {
        event.preventDefault();
        keys[event.key]();
      }
    });
    let size = this.size();
    new ResizeObserver(() => {
      const [w, h] = this.size();
      const [w0, h0] = size;
      size = [w, h];
      if (this.following) this.centre(false);
      else if (w > 0 && w0 > 0) {
        this.x += (w - w0) / 2;
        this.y += (h - h0) / 2;
        this.apply(false);
      }
    }).observe(svg);
  }
}
