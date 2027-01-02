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

import { defineScenery, describeTerrain, landscape, landmark, paintTiles, readSky, readTerrain, relief } from './scenery.js';
import { board, bendTrail, paintBoard, trail } from './tabletop.js';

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
    // number -> {num, name, zone, terrain, part, x, y, z, exits, seen, note, danger, ways}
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
    const terrain = readTerrain(info.terrain);
    let room = this.rooms.get(info.num);
    if (room) {
      for (const dir of DIRECTIONS) {
        if (exits[dir] && exits[dir].to === undefined && room.exits[dir]?.to !== undefined) {
          exits[dir].to = room.exits[dir].to;
        }
      }
      room.name = name;
      room.zone = zone;
      room.terrain = terrain;
      room.exits = exits;
      room.seen = ++this.clock;
      return room;
    }
    room = {
      num: info.num, name, zone, terrain, part: 0, x: 0, y: 0, z: 0, exits, seen: ++this.clock, note: '', danger: false, ways: [],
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

  // Visited rooms of an area or level, most recently seen first.
  recent(part, level = null) {
    return [...this.rooms.values()]
      .filter((room) => room.part === part && (level === null || room.z === level))
      .sort((a, b) => b.seen - a.seen);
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
        if (r.terrain) more.terrain = r.terrain;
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
        terrain: readTerrain(more?.terrain),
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
const grid = {
  step: CELL,
  at: ({ x, y }) => [x * CELL, y * CELL],
  cell: (x, y) => ({ x: x / CELL, y: y / CELL }),
};
const BOX = 22;
const SCALE = 1.25; // a room has a 45px touch target at the initial scale
const ZOOM_MIN = 0.35;
const ZOOM_MAX = 3;
const MARGIN = 5; // grid cells beyond the view, including one for partial rooms and bends
const CLICK_MOVES = 6; // a pointer that moves less than this many pixels clicks
const HOLD = 500; // a finger held this long asks for a room's details, in milliseconds
const FLOOR_BOX = 13;
const FLOOR_SHIFT = 15; // small enough to leave the opposite level in the next cell clear
const CUT_WORDS = 'No way there from here that you know of';
const SIGN_HEIGHT = 12;
const SIGN_LETTER = 5.5; // about as wide as a letter of a sign is
const SIGN_APART = 6; // cells between two signs to the same zone, at least

function roomTitle(room, where, reachable, ways = []) {
  return [room.name, where, describeTerrain(room.terrain), room.danger ? 'Dangerous' : '',
    reachable ? '' : CUT_WORDS, room.note, ...ways].filter(Boolean).join('\n');
}

// Keep a few rows outside the viewport so most pans only move one SVG group.
// Check both ends of a road. A long exit can cross the view even when both
// rooms lie outside it.
function intersects(bounds, from, to = from, bend = from) {
  const { left, top, right, bottom } = bounds;
  return Math.max(from.x, to.x, bend.x) >= left && Math.min(from.x, to.x, bend.x) <= right
    && Math.max(from.y, to.y, bend.y) >= top && Math.min(from.y, to.y, bend.y) <= bottom;
}

// Where a road turns, in grid cells. An exit may skip rooms in the same
// row or column. Travel along cell edges between the two doorways so the
// line never appears to connect the rooms in between. Read the same road
// from either end, even when two edges are equally near the middle.
export function turns(from, to, dir) {
  const [dx, dy] = STEP[dir];
  const a = [from.x + dx / 2, from.y + dy / 2];
  const b = [to.x - dx / 2, to.y - dy / 2];
  if (a[0] === b[0] && a[1] === b[1]) return [];
  // Stagger parallel exits from consecutive rooms so they don't lie on
  // top of one another when both skip a room.
  const edge = (u, v, start) => u === v && start % 2 ? u + 0.5 : Math.ceil((u + v) / 2) - 0.5;
  if (dx && a[0] !== b[0]) {
    const y = edge(from.y, to.y, Math.min(from.x, to.x));
    return [a, [a[0], y], [b[0], y], b];
  }
  if (dy && a[1] !== b[1]) {
    const x = edge(from.x, to.x, Math.min(from.y, to.y));
    return [a, [x, a[1]], [x, b[1]], b];
  }
  return [a, b];
}

function road(cx, cy, bends, ox, oy) {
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

// The signs at the ways out of `zone`: {text, x, y, anchor}, for the rooms of one level. They
// stand in the gaps between the rows of rooms, off what is in `taken` and off each other;
// where there is no space there is no sign. Boxes are [left, top, right, bottom].
export function signs(atlas, rooms, zone, taken = [], plane = grid) {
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
      const [cx, cy] = plane.at(room);
      const [dx, dy, dz] = STEP[dir];
      const words = `${dz > 0 ? 'up ' : dz < 0 ? 'down ' : ''}to ${other.zone}`;
      const width = words.length * SIGN_LETTER;
      const gap = plane.step / 2;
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
  // Mouse clicks walk. A tap, hold or right click inspects the room first.
  constructor(container, svg, { onPick = () => {}, onDetails = () => {}, onView = () => {} } = {}) {
    this.container = container;
    this.svg = svg;
    this.onPick = onPick;
    this.onDetails = onDetails;
    this.onView = onView;
    this.scale = SCALE;
    this.x = 0; // the screen position of the grid's origin
    this.y = 0;
    this.atlas = null;
    this.here = null;
    this.sky = null;
    this.level = null;
    this.part = null;
    this.following = true; // the map keeps to the character, until the player moves it
    this.bounds = null;
    this.picked = null; // the room whose details are shown
    this.floors = false; // whether the levels above and below show through
    this.style = 'illustrated';
    this.plane = grid;
    const defs = make('defs', {}, svg);
    defineScenery(make, defs, CELL);
    // Keep the tip outside the destination, which is painted over the end of the line.
    const arrow = make('marker', {
      id: 'arrow', viewBox: '0 0 8 8', refX: 24, refY: 4, markerUnits: 'userSpaceOnUse',
      markerWidth: 7, markerHeight: 7, orient: 'auto',
    }, defs);
    make('path', { d: 'M0 0L8 4L0 8z', class: 'arrow' }, arrow);
    for (const id of ['above', 'below']) {
      const small = make('marker', { id: `${id}-arrow`, viewBox: '0 0 8 8', refX: 4, refY: 4, markerWidth: 6, markerHeight: 6, orient: 'auto', class: id }, defs);
      make('path', { d: 'M0 0L8 4L0 8z', class: 'floor-mark' }, small);
    }
    this.view = make('g', { class: 'view' }, svg);
    this.layer = make('g', {}, this.view);
    this.listen();
  }

  // Draw the map with the character in `here`, or, with null, where the map cannot tell. It
  // goes to them when they have moved; otherwise it stays with what the player looks at.
  show(atlas, here, sky = null) {
    const moved = here !== null && here.num !== this.here?.num;
    this.atlas = atlas;
    this.here = here;
    this.sky = readSky(sky, here?.terrain);
    if (moved) {
      this.follow();
      this.layer.querySelector('.here')?.classList.add('arrived');
    } else {
      this.draw();
      this.onView(this);
    }
  }

  // Back to the character.
  follow() {
    if (!this.here) return;
    this.part = this.here.part;
    this.level = this.here.z;
    this.following = true;
    this.bounds = null;
    this.goTo(this.here, true);
    this.draw();
    this.onView(this);
  }

  // Look at another part or level: at the same place if it has a room in view, else at the
  // room seen last there.
  look(part, level = null) {
    const seen = this.atlas.recent(part, level);
    if (seen.length === 0) return;
    const stay = part === this.part;
    this.part = part;
    this.level = seen[0].z;
    this.following = false;
    this.bounds = null;
    const view = this.viewport(0);
    if (stay && seen.some((room) => room.z === this.level && intersects(view, room))) this.apply(false);
    else this.goTo(seen[0]);
    this.draw();
    this.onView(this);
  }

  // The next level up (1) or down (-1) that has rooms, or null.
  next(by) {
    if (!this.atlas || this.part === null) return null;
    const levels = this.atlas.levels(this.part).filter((z) => (z - this.level) * by > 0);
    return levels.length === 0 ? null : by > 0 ? levels[0] : levels[levels.length - 1];
  }

  changeLevel(by) {
    const level = this.next(by);
    if (level !== null) this.look(this.part, level);
  }

  pick(num) {
    this.view.style.translate = '';
    this.layer.querySelector('.picked')?.classList.remove('picked');
    this.picked = num;
    if (num !== null) this.layer.querySelector(`[data-num="${num}"]`)?.classList.add('picked');
  }

  // Lift a selected room clear of the details sheet where space permits.
  // This offset lasts only while inspecting, leaving the pan and zoom alone.
  keepSelectionVisible(sheet) {
    this.view.style.translate = '';
    const box = this.layer.querySelector('.picked .box')?.getBoundingClientRect();
    const gap = 16;
    if (!box || box.bottom + gap < sheet.top || box.right + gap < sheet.left || box.left - gap > sheet.right) return;
    const map = this.svg.getBoundingClientRect();
    if (sheet.top - map.top > box.height + gap * 2) {
      this.view.style.translate = `0 ${sheet.top - box.bottom - gap}px`;
    } else if (map.right - sheet.right > box.width + gap * 2) {
      this.view.style.translate = `${sheet.right - box.left + gap}px 0`;
    }
  }

  // Inspect a room chosen from the list for this level, even when it is offscreen.
  locate(room) {
    if (room.part !== this.part || room.z !== this.level) return;
    this.following = room === this.here;
    this.goTo(room);
  }

  // Whether to show the levels above and below behind this one.
  showFloors(shown) {
    this.floors = shown;
    this.draw();
  }

  // Change only the drawing. The character, selected floor, pan and zoom
  // belong to the same map in every style.
  setStyle(style) {
    if (this.style === style) return;
    this.style = style;
    this.container.classList.toggle('plain', style === 'plain');
    const plane = style === 'tabletop' ? board : grid;
    this.container.classList.toggle('tabletop', plane === board);
    if (plane !== this.plane) {
      const [w, h] = this.size();
      const focus = this.plane.cell((w / 2 - this.x) / this.scale, (h / 2 - this.y) / this.scale);
      this.plane = plane;
      this.bounds = null;
      this.goTo(focus);
    }
    this.draw();
  }

  // Coordinates on the grid, with a margin of `pad` cells.
  viewport(pad) {
    const [w, h] = this.size();
    const step = this.plane.step * this.scale;
    // Neither axis of the tabletop moves a room more than one cell.
    if (this.plane === board) pad++;
    return {
      left: -this.x / step - pad, top: -this.y / step - pad,
      right: (w - this.x) / step + pad, bottom: (h - this.y) / step + pad,
    };
  }

  // Show nothing, as before any room.
  clear() {
    this.atlas = null;
    this.here = null;
    this.sky = null;
    this.part = null;
    this.level = null;
    this.following = true;
    this.pick(null);
    this.draw();
  }

  draw() {
    this.layer.replaceChildren();
    this.bounds = null;
    const atlas = this.atlas;
    const on = (room) => room && room.part === this.part && room.z === this.level;
    if (this.sky && on(this.here)) {
      this.container.dataset.light = this.sky.light;
      this.container.dataset.weather = this.sky.weather;
    } else {
      delete this.container.dataset.light;
      delete this.container.dataset.weather;
    }
    if (!atlas || this.part === null) {
      delete this.container.dataset.scene;
      return;
    }
    const terrain = make('g', { class: 'tiles' }, this.layer);
    const floors = make('g', {}, this.layer);
    const links = make('g', { class: 'links' }, this.layer);
    const rooms = make('g', { class: 'rooms' }, this.layer);
    const drawn = new Set();
    const centre = this.plane.at;
    const tabletop = this.plane === board;
    const level = [...atlas.rooms.values()].filter(on);
    const bounds = this.viewport(MARGIN);
    const shown = level.filter((room) => intersects(bounds, room));
    if (shown.length < level.length || this.floors) this.bounds = bounds;
    // Panning must not change the backdrop or the zone from which signs are read.
    const last = level.reduce((last, room) => !last || room.seen > last.seen ? room : last, null);
    const focal = on(this.here) ? this.here : last;
    this.container.dataset.scene = focal && this.here ? landscape(focal) : 'plain';
    if (this.style === 'illustrated') paintTiles(make, terrain, shown, CELL);
    if (tabletop) paintBoard(make, terrain, shown);
    const zone = this.here?.part === this.part ? this.here.zone : last?.zone ?? '';
    const reach = this.reach();
    // What a sign must not hide, as boxes: doors, and the rooms behind.
    const taken = [];
    if (tabletop) for (const room of shown) {
      const [x, y] = centre(room);
      taken.push([x - 14, y - 14, x + 14, y + 14]);
    }
    if (this.floors) for (const by of [-1, 1]) taken.push(...this.floor(floors, by, reach, bounds));
    const door = (x, y, dir, exit) => {
      this.door(links, x, y, dir, exit);
      taken.push([x - 6, y - 6, x + 6, y + 6]);
    };
    for (const room of level) {
      const [cx, cy] = centre(room);
      for (const dir of ['n', 'e', 's', 'w']) {
        const exit = room.exits[dir];
        if (!exit) continue;
        const [dx, dy] = STEP[dir];
        const other = exit.to === undefined ? null : atlas.rooms.get(exit.to);
        if (on(other)) {
          if (!intersects(bounds, room, other)) continue;
          const back = other.exits[BACK[dir]]?.to === room.num;
          const key = back ? [Math.min(room.num, other.num), Math.max(room.num, other.num)].join('-') : `${room.num}>${other.num}`;
          if (drawn.has(key)) continue;
          drawn.add(key);
          const [ox, oy] = centre(other);
          const bends = turns(room, other, dir);
          const straight = bends.length === 0;
          const kind = ['link', straight ? '' : 'bent', back ? '' : 'oneway'].join(' ').trim();
          const points = tabletop ? bendTrail(bends, bounds) : bends.map(([x, y]) => centre({ x, y }));
          const d = tabletop && straight ? trail(cx, cy, ox, oy, dx, dy) : road(cx, cy, points, ox, oy);
          if (tabletop && straight) make('path', { d, class: 'track' }, links);
          const path = make('path', { d, class: kind }, links);
          if (!back) path.setAttribute('marker-end', 'url(#arrow)');
          const otherSide = back ? other.exits[BACK[dir]] : {};
          const both = {
            door: exit.door ?? otherSide.door,
            closed: Boolean(exit.closed || otherSide.closed),
          };
          if (both.door !== undefined || both.closed) {
            if (straight) door((cx + ox) / 2, (cy + oy) / 2, dir, both);
            else door(cx + dx * BOX * 0.75, cy + dy * BOX * 0.75, dir, both);
          }
        } else {
          if (!intersects(bounds, room)) continue;
          // An exit to a room not drawn here: unknown, in another part, on another level.
          const away = other ? (other.part !== this.part ? 'away' : 'level') : 'unknown';
          const ex = cx + dx * this.plane.step * 0.38;
          const ey = cy + dy * this.plane.step * 0.38;
          make('path', { d: `M${cx} ${cy}L${ex} ${ey}`, class: `stub ${away}` }, links);
          const end = make('circle', { cx: ex, cy: ey, r: 2.5, class: `stub-end ${away}` }, links);
          if (other) make('title', {}, end).textContent = other.name;
          const at = tabletop ? 19 : BOX * 0.6;
          if (exit.door !== undefined || exit.closed) door(cx + dx * at, cy + dy * at, dir, exit);
        }
      }
    }
    for (const room of level) {
      if (!room.ways.length) continue;
      const [cx, cy] = centre(room);
      for (const { to } of room.ways) {
        const other = atlas.rooms.get(to);
        if (!on(other)) continue;
        const bend = {
          x: (room.x + other.x) / 2 + (other.y - room.y) / 4,
          y: (room.y + other.y) / 2 - (other.x - room.x) / 4,
        };
        if (!intersects(bounds, room, other, bend)) continue;
        const [ox, oy] = centre(other);
        const [bx, by] = centre(bend);
        make('path', { d: `M${cx} ${cy}Q${bx} ${by} ${ox} ${oy}`, class: 'link way', 'marker-end': 'url(#arrow)' }, links);
      }
    }
    for (const room of shown) {
      const [cx, cy] = centre(room);
      const here = this.here && room.num === this.here.num;
      const abroad = zone !== '' && room.zone !== '' && room.zone !== zone;
      const kinds = ['room', here ? 'here' : '', abroad ? 'abroad' : '', room.danger ? 'danger' : '', reach(room) ? '' : 'cut', room.num === this.picked ? 'picked' : ''];
      const group = make('g', { class: kinds.filter(Boolean).join(' '), 'data-num': room.num }, rooms);
      const ways = room.ways.map(({ line, to }) => `${line || 'carried on'} → ${atlas.rooms.get(to)?.name ?? 'a room not on the map'}`);
      make('title', {}, group).textContent = roomTitle(room, abroad ? room.zone : '', reach(room), ways);
      // The hit area is wider than the ink. Leave the corners of the other levels exposed.
      make('circle', { cx, cy, r: 18, class: 'target' }, group);
      const decorate = !here && !room.danger && this.style !== 'plain';
      const mark = decorate && landmark(room.name);
      const tile = decorate && (this.style === 'relief' || tabletop) && relief(room, mark);
      const side = here || mark || tile || room.danger ? BOX : 16;
      if (tile) {
        group.dataset.scene = tile.scene;
        if (!tabletop) make('rect', { x: cx - BOX / 2, y: cy - BOX / 2 + 2, width: BOX, height: BOX, rx: 5, class: 'base' }, group);
      }
      make('rect', {
        x: cx - side / 2, y: cy - side / 2, width: side, height: side, rx: here || tabletop ? side / 2 : 5, class: 'box',
      }, group);
      if (here && !room.danger) {
        make('circle', { cx, cy, r: 4, class: 'location' }, group);
        if (tabletop) make('use', { x: cx - 14, y: cy - 19, width: 28, height: 28, href: '#traveler', class: 'miniature' }, group);
      }
      if (tile) {
        make('use', { x: cx - 12, y: cy - 14, width: 24, height: 24, href: '#model-' + tile.model, class: 'miniature' }, group);
      } else if (mark) {
        make('use', { x: cx - 8, y: cy - 8, href: '#mark-' + mark, class: 'landmark' }, group);
      }
      if (room.danger) make('path', { d: `M${cx} ${cy - 5}V${cy + 1}M${cx} ${cy + 5}V${cy + 5}`, class: 'danger-mark' }, group);
      if (room.note !== '') make('circle', { cx: cx - 9, cy: cy - 9, r: 3, class: 'note-mark' }, group);
      if (room.ways.length > 0) {
        const [x, y] = [cx + 9, cy + 9];
        make('path', { d: `M${x} ${y - 3.5}L${x + 3.5} ${y}L${x} ${y + 3.5}L${x - 3.5} ${y}z`, class: 'way-mark' }, group);
      }
      if (room.exits.u) this.updown(group, cx, cy, 'u', room.exits.u);
      if (room.exits.d) this.updown(group, cx, cy, 'd', room.exits.d);
    }
    for (const { text: words, x, y, anchor } of signs(atlas, shown, zone, taken, this.plane)) {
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
  floor(floors, by, reach, bounds) {
    const layer = make('g', { class: `floor ${by > 0 ? 'above' : 'below'}` }, floors);
    const { atlas, part, level } = this;
    const on = (room, z) => room && room.part === part && room.z === z;
    const at = (room) => {
      const [x, y] = this.plane.at(room);
      const shift = room.z === level ? 0 : by * FLOOR_SHIFT;
      return [x + shift, y - shift];
    };
    const rooms = [];
    // Under the rooms, so what shows of short stairs is little; the arrow is half-way.
    const link = (room, dir, kind) => {
      const other = atlas.rooms.get(room.exits[dir].to);
      if (!intersects(bounds, room, other)) return;
      const [[ax, ay], [bx, bend]] = [at(room), at(other)];
      const path = make('path', { d: `M${ax} ${ay}L${(ax + bx) / 2} ${(ay + bend) / 2}L${bx} ${bend}`, class: `link ${kind}` }, layer);
      if (other.exits[BACK[dir]]?.to !== room.num) path.setAttribute('marker-mid', `url(#${by > 0 ? 'above' : 'below'}-arrow)`);
    };
    for (const room of atlas.rooms.values()) {
      const there = on(room, level + by);
      if (there && intersects(bounds, room)) rooms.push(room);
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
      make('title', {}, group).textContent = roomTitle(room, by > 0 ? 'One level up' : 'One level down', reach(room));
      make('rect', { x: cx - FLOOR_BOX / 2, y: cy - FLOOR_BOX / 2, width: FLOOR_BOX, height: FLOOR_BOX, rx: 3, class: 'box' }, group);
      const [x, y] = [cx + by, cy - by];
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
    const x = dir === 'u' ? cx + 10 : cx - 10;
    const y = dir === 'u' ? cy - 10 : cy + 10;
    const d = dir === 'u'
      ? `M${x - s} ${y + s * 0.6}L${x} ${y - s * 0.6}L${x + s} ${y + s * 0.6}z`
      : `M${x - s} ${y - s * 0.6}L${x} ${y + s * 0.6}L${x + s} ${y - s * 0.6}z`;
    make('path', { d, class: exit.closed ? 'updown closed' : 'updown' }, group);
  }

  apply(smooth) {
    this.view.classList.toggle('smooth', smooth);
    this.svg.classList.toggle('overview', this.scale < 0.95);
    this.svg.classList.toggle('close-up', this.scale >= 1.5);
    this.container.classList.toggle('following', this.following);
    this.view.style.transform = `translate(${this.x}px, ${this.y}px) scale(${this.scale})`;
    if (this.bounds) {
      const { left, top, right, bottom } = this.viewport(1);
      if (left < this.bounds.left || top < this.bounds.top || right > this.bounds.right || bottom > this.bounds.bottom) {
        this.draw();
      }
    }
  }

  size() {
    const box = this.svg.getBoundingClientRect();
    return [box.width, box.height];
  }

  // Put a room in the middle.
  goTo(room, smooth = false) {
    const [w, h] = this.size();
    const [x, y] = this.plane.at(room);
    this.x = w / 2 - x * this.scale;
    this.y = h / 2 - y * this.scale;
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
    if (at && k !== 1) this.following = false;
    this.apply(false);
  }

  zoomBy(steps) {
    this.zoom(1.25 ** steps);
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
    let pressed = null;
    let held = null;
    const svg = this.svg;
    const roomAt = (event) => {
      const room = document.elementFromPoint(event.clientX, event.clientY)?.closest('.room');
      return room && svg.contains(room) ? room : null;
    };
    const inspect = (room) => {
      clearTimeout(held);
      pointers.clear(); // Lifting or moving after a hold mustn't move the map behind the sheet.
      pressed = null;
      this.onDetails(Number(room.dataset.num));
    };
    svg.addEventListener('contextmenu', (event) => {
      const room = roomAt(event);
      if (!room) return;
      event.preventDefault();
      inspect(room);
    });
    // Pointers handle all map gestures. A synthetic click after a tap can
    // dismiss the new sheet or activate a control that opened under the finger.
    svg.addEventListener('touchend', (event) => {
      if (event.cancelable) event.preventDefault();
    }, { passive: false });
    svg.addEventListener('pointerdown', (event) => {
      if (event.button !== 0) return;
      svg.setPointerCapture(event.pointerId);
      pointers.set(event.pointerId, [event.clientX, event.clientY]);
      clearTimeout(held);
      if (pointers.size === 1) {
        moved = 0;
        pressed = roomAt(event);
        if (pressed && event.pointerType !== 'mouse') {
          held = setTimeout(() => {
            if (roomAt(event) === pressed) inspect(pressed);
          }, HOLD);
        }
      } else {
        pressed = null; // Even a stationary second finger cancels the tap.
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
      } else if (pointers.size === 2) {
        // The browser reports one finger at a time. Move the midpoint by
        // half that finger's travel, then zoom about its new position.
        const [[id, a], [, b]] = pointers;
        const [x, y] = id === event.pointerId ? b : a;
        const before = Math.hypot(last[0] - x, last[1] - y);
        const after = Math.hypot(event.clientX - x, event.clientY - y);
        const box = svg.getBoundingClientRect();
        this.x += dx / 2;
        this.y += dy / 2;
        this.following = false;
        this.zoom(before && after ? after / before : 1, [(x + event.clientX) / 2 - box.left, (y + event.clientY) / 2 - box.top]);
      }
    });
    const up = (event) => {
      if (!pointers.delete(event.pointerId) || pointers.size) return;
      clearTimeout(held);
      const room = pressed;
      pressed = null;
      if (event.type !== 'pointerup' || moved >= CLICK_MOVES) return;
      // An arrival or a map refresh can replace a room under a still finger.
      if (!room || roomAt(event) !== room) return;
      if (event.pointerType === 'mouse') this.onPick(Number(room.dataset.num));
      else inspect(room);
    };
    svg.addEventListener('pointerup', up);
    svg.addEventListener('pointercancel', up);
    svg.addEventListener('lostpointercapture', up);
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
        '+': () => this.zoomBy(1),
        '=': () => this.zoomBy(1),
        '-': () => this.zoomBy(-1),
        c: () => this.follow(),
        C: () => this.follow(),
        PageUp: () => this.changeLevel(1),
        PageDown: () => this.changeLevel(-1),
      };
      if (keys[event.key]) {
        event.preventDefault();
        keys[event.key]();
      }
    });
    let size = this.size();
    new ResizeObserver(() => {
      const [w, h] = this.size();
      if (!w || !h) return;
      const [w0, h0] = size;
      size = [w, h];
      if (this.following && this.here) this.goTo(this.here);
      else if (w0 && h0) {
        this.x += (w - w0) / 2;
        this.y += (h - h0) / 2;
        this.apply(false);
      }
    }).observe(svg);
  }
}
