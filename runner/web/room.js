// A miniature of this visit. The game decides the terrain, weather and
// openings. Everything else is set dressing. There is deliberately no
// atlas, destination, player note or way to issue a command here.
import { DIRECTIONS } from './map.js';
import { traveler } from './figure.js';
import { Mesh, Model } from './mesh.js';
import { landscape, landmark } from './scenery.js';

export function roomPlan(room, sky) {
  if (!room || !Number.isInteger(room.num)) return null;
  const exits = DIRECTIONS.map(dir => {
    const exit = room.exits[dir];
    return !exit ? null : exit.closed ? 'closed' : exit.door !== undefined ? 'open' : 'path';
  });
  return { seed: room.num, land: landscape(room), feature: landmark(room.name), exits, sky };
}

const turn = Math.PI / 2;
const tau = 2 * Math.PI;
const iron = 0x494654,
  wood = 0x895033,
  oak = 0xbf8352,
  brass = 0xe7a74f;
const stone = 0xa39b91,
  chalk = 0xe6dabe,
  slate = 0x626173;
const red = 0xbc3b2e,
  pine = 0x286453,
  leaf = 0x699e4f;
const fire = [1.32, 0.53, 0.13];
const stairs = [1.38, 0, -1.45];
const hatch = [-1.3, 0, 1.41];
const water = new Set(['river', 'water']);
const rooms = new Set(['inside', 'ruins']);
const skylands = new Set(['air', 'sky']);
const ground = {
  city: 0xbba68e,
  inside: 0x927057,
  ruins: 0xada58a,
  cave: 0x70697b,
  plain: 0xb9a887,
  forest: 0x72974a,
  field: 0xaabe59,
  hills: 0x99b45b,
  mountain: 0x84917d,
  desert: 0xdfa457,
  water: 0x3394b3,
  river: 0x398f96,
  underwater: 0x4c9f9e,
  air: 0xafcdd6,
  sky: 0x695a8b,
};

function lighting({ land, sky }) {
  // A warm studio fill keeps the miniature readable even at midnight.
  const evening = sky?.light === 'dusk' || sky?.light === 'dawn';
  const night = sky?.light === 'night' || land === 'sky' || land === 'cave';
  const cloud = sky && sky.weather !== 'clear';
  const ambient = night ? [0.39, 0.47, 0.69] : evening ? [0.68, 0.53, 0.58] : [0.64, 0.68, 0.75];
  const key = night ? [0.34, 0.44, 0.59] : evening ? [0.78, 0.5, 0.29] : [0.56, 0.49, 0.37];
  return {
    azimuth: sky?.light === 'dusk' ? 1.15 : -0.98,
    elevation: evening ? 0.57 : 0.96,
    ambient,
    key: cloud ? key.map(c => c * 0.57) : key,
  };
}

function tint(colour, by) {
  const scale = n => Math.min(255, Math.round((n & 255) * by));
  return (scale(colour >> 16) << 16) | (scale(colour >> 8) << 8) | scale(colour);
}

// All dimensions are local to the plinth. The four compass edges are at
// ±4. A fixed sequence keeps trees, stones and furniture in place on a
// change of light, a return visit or a turn of the camera.
function dice(seed) {
  let state = seed + 1;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 4294967296;
  };
}

// Sample one travelling swell at the position of each reflection or
// mooring. Motion never consumes the dice used to lay out the room.
const swell = (x, z, t) => 1.8 * t + 1.3 * x + 2.1 * z;
const breeze = (x, z, t) => 0.7 * Math.sin(1.43 * t - x - z * 0.4) + 0.3 * Math.sin(2.32 * t - x * 0.62);

// A short flight in the object's own frame. Start and finish at a point
// so the return trip is invisible. The still shows the object at rest.
function drift(m, centre, period, phase, fly, draw) {
  const pose = t => {
    const u = (t / period + phase) % 1;
    const size = Math.min(1, 6 * u, 6 * (1 - u));
    return { ...fly(u), sx: size, sy: size, sz: size };
  };
  m.at(...centre, 0, () => m.animate([0, 0, 0], pose, draw));
}

function glint(m, x, y, z, width) {
  const ripple = t => {
    const phase = swell(x, z, t);
    return { z: 0.08 * Math.cos(phase), sx: 0.66 + 0.34 * Math.sin(phase) };
  };
  m.animate([x, y, z], ripple, () => {
    const end = width / 2;
    m.quad([x - end, y, z], [x, y + 0.018, z + 0.043], [x + end, y, z], [x, y + 0.018, z - 0.043], 0x9be1e6);
  });
}

function plinth(m, paint, top) {
  const rim = (r, h) => {
    const q = r - 0.85;
    return [
      [-q, -r],
      [q, -r],
      [r, -q],
      [r, q],
      [q, r],
      [-q, r],
      [-r, q],
      [-r, -q],
    ].map(([x, z]) => [x, h, z]);
  };
  m.solid(rim(3.77, -0.83), rim(4.09, -0.56), 0x56372e);
  m.solid(rim(4.1, -0.56), rim(4.1, -0.48), brass);
  m.solid(rim(4.1, -0.48), rim(4.03, -0.1), 0x845133);
  m.solid(rim(4.03, -0.1), rim(4, top), paint);
  for (let i = 0; i < 4; i++)
    m.at(0, 0, 0, i * turn, () => {
      for (const x of [-2.93, 2.93]) m.stone(x, -0.29, -4.06, 0.12, 0.12, 0.08, brass, 5);
    });
}

// Keep the land level beneath the token and on the ways out. Steeper
// country rises behind them, tapering back down to the edge of the base.
function floor(m, plan, random, snow) {
  const { land, exits, seed } = plan;
  const sea = water.has(land);
  const amplitude = { forest: 0.33, hills: 1.05, mountain: 0.92, desert: 0.54, cave: 0.35, field: 0.3 }[land] ?? 0;
  // Keep the surrounding half-unit terrain vertices level too. A raised
  // corner can otherwise bury a hatch or the first steps in a hillside.
  const landings = [exits[4] && stairs, exits[5] && hatch].filter(Boolean);
  const landing = (x, z) => landings.some(([u, , v]) => Math.abs(x - u) < 0.95 && Math.abs(z - v) < 1.1);
  const distance = (x, z) =>
    Math.min(Math.hypot(x, z), exits[z < 0 ? 0 : 2] ? Math.abs(x) : 9, exits[x < 0 ? 3 : 1] ? Math.abs(z) : 9);
  const height = (x, z) => {
    if (landing(x, z)) return 0;
    const edge = Math.min(4 - Math.abs(x), 4 - Math.abs(z));
    const rise = Math.max(0, Math.min(1, (distance(x, z) - 0.58) * 0.74, edge * 1.6));
    return amplitude * rise * (0.66 + 0.22 * Math.sin(seed + x * 1.8) + 0.22 * Math.cos(seed + z * 1.44));
  };
  const top = ground[land];
  const paved = rooms.has(land) || land === 'city';
  plinth(m, tint(top, 0.78), paved ? 0.032 : 0);
  const columns = 16,
    rows = land === 'inside' ? 6 : 16;
  for (let i = 0; i < columns; i++)
    for (let j = 0; j < rows; j++) {
      const w = 8 / columns,
        d = 8 / rows;
      const x = (i + 0.5) * w - 4,
        z = (j + 0.5) * d - 4;
      if (paved) {
        if (Math.abs(x) + Math.abs(z) > 7.1) continue;
        // The plinth supplies the grout. Only the top of each inlaid tile
        // is exposed, saving ten triangles per tile in the busiest rooms.
        const corner = (dx, dz) => [x + dx * (w / 2 - 0.009), 0.038, z + dz * (d / 2 - 0.009)];
        m.quad(corner(-1, -1), corner(-1, 1), corner(1, 1), corner(1, -1), tint(top, 0.89 + random() * 0.21));
      } else {
        const corner = (x, z) => {
          const trim = Math.max(0, (Math.abs(x) + Math.abs(z) - 7.15) / 2);
          return [x - trim * Math.sign(x), 0.013 + height(x, z), z - trim * Math.sign(z)];
        };
        const a = corner(x - w / 2, z - d / 2),
          b = corner(x + w / 2, z - d / 2);
        const c = corner(x + w / 2, z + d / 2),
          e = corner(x - w / 2, z + d / 2);
        const path = distance(x, z) < 0.56 && !sea && land !== 'underwater';
        const trail = land === 'cave' ? 0x938597 : 0xd5b57f;
        const paint = path ? trail : snow && !sea && land !== 'underwater' ? 0xd6e0e0 : top;
        m.triangle(a, e, c, tint(paint, 0.94 + random() * 0.1));
        m.triangle(a, c, b, tint(paint, 0.94 + random() * 0.1));
      }
    }
  if (sea) m.box(0, 0, 0, 1.56, 0.11, 1.56, oak);
  if (!paved)
    for (let i = 0; i < 90; i++) {
      const x = random() * 7.4 - 3.7,
        z = random() * 7.4 - 3.7;
      if (Math.abs(x) + Math.abs(z) > 6.7 || distance(x, z) < 0.87) continue;
      const size = random(); // Keep later scenery in place even if we omit this tuft.
      if (landing(x, z)) continue;
      const y = height(x, z) + 0.025;
      if (sea) glint(m, x, y, z, 0.12 + size * 0.43);
      else if (land === 'forest' || land === 'hills' || land === 'field') {
        const h = 0.18 + size * 0.15;
        const stem = () => m.round(x, y, z, 0.08, 0.006, h, leaf, 4);
        if (i % 3) stem();
        else
          m.animate([x, y, z], t => ({ roll: -0.29 * breeze(x, z, t) }), () => {
            stem();
            m.stone(x, y + 0.19, z, 0.08, 0.075, 0.08, i % 2 ? 0xf0bc42 : chalk, 4);
          });
      } else m.stone(x, y, z, 0.08 + size * 0.16, 0.09, 0.11, tint(top, 0.8), 5);
    }
  return height;
}

// A flame leans from the wick. The light moves with it, so there is no
// brightness switch to flicker when frames are skipped.
function flame(m, wick, draw) {
  const [x, y, z] = wick;
  const phase = 2 * x + 3 * y + z;
  const lick = t => {
    const lean = 0.11 * Math.sin(3.6 * t + phase) + 0.06 * Math.sin(5.1 * t - phase);
    return { roll: lean, pitch: 0.09 * Math.cos(2.4 * t + phase), sy: 1 + 0.087 * Math.sin(4.3 * t + phase) };
  };
  m.animate(wick, lick, draw);
}

function lantern(m, x, y, z) {
  m.round(x, y, z, 0.19, 0.2, 0.075, iron, 6);
  flame(m, [x, y + 0.07, z], () => {
    m.round(x, y + 0.07, z, 0.145, 0.125, 0.34, -0xffcf67, 6);
    m.light(x, y + 0.23, z, 2.4, fire);
  });
  m.round(x, y + 0.4, z, 0.24, 0.075, 0.17, iron, 6);
  m.stone(x, y + 0.59, z, 0.065, 0.08, 0.065, brass, 5);
}

function banner(m, x, z, colour) {
  m.beam([x - 0.54, 2.13, z], [x + 0.54, 2.13, z], 0.046, brass);
  m.animate([x, 2.13, z], t => ({ pitch: -0.086 * (1 + breeze(x, z, t)) }), () => {
    m.box(x, 0.85, z, 0.74, 1.28, 0.06, colour);
    m.box(x, 0.94, z + 0.035, 0.72, 0.065, 0.025, brass);
    m.round(x, 1.36, z + 0.041, 0.17, 0.01, 0.34, brass, 4);
  });
}

function wall(m, opening, random) {
  const block = (x, y, length, paint) => m.box(x, y, -3.78, length, 0.36, 0.39, paint);
  for (let row = 0; row < 7; row++) {
    // At a doorway each jamb is a new starting point for the stonework.
    const inset = opening && row < 5 ? 0.79 : 0;
    for (const sign of [-1, 1]) {
      let at = inset;
      for (let i = 0; at < 3.17; i++) {
        const length = Math.min(3.2 - at, i === 0 && row % 2 ? 0.53 : 1.07);
        block(sign * (at + length / 2), row * 0.38, length - 0.023, tint(stone, 0.83 + random() * 0.32));
        at += length;
      }
    }
  }
  m.box(0, 2.62, -3.78, 6.55, 0.18, 0.54, slate);
  for (const x of [-3.04, 3.04]) m.box(x, 0.04, -3.54, 0.22, 2.6, 0.29, wood);
  if (!opening) banner(m, 0, -3.51, random() < 0.5 ? 0xa43e31 : 0x285e75);
}

function doorway(m, closed) {
  for (const x of [-0.74, 0.74]) {
    m.box(x, 0, -3.69, 0.21, 1.95, 0.4, wood);
    m.box(x, 0, -3.69, 0.29, 0.34, 0.52, slate);
    m.box(x, 1.73, -3.69, 0.28, 0.12, 0.52, oak);
  }
  m.box(0, 1.91, -3.69, 1.95, 0.24, 0.48, oak);
  if (closed) {
    for (let i = 0; i < 6; i++) m.box((i - 2.5) * 0.22, 0, -3.7, 0.215, 1.9, 0.14, i % 2 ? 0xa35530 : 0x924628);
    for (const y of [0.26, 1.51]) m.box(0, y, -3.7, 1.32, 0.12, 0.22, iron);
    m.box(0, 0.86, -3.7, 1.64, 0.24, 0.38, red);
    m.stone(0, 0.98, -3.49, 0.12, 0.14, 0.08, brass, 6);
  }
}

function edges(m, plan, random) {
  const { exits, land } = plan;
  const indoor = rooms.has(land);
  for (let i = 0; i < 4; i++) {
    const exit = exits[i];
    const angle = i * turn;
    m.at(0, 0, 0, angle, () => {
      if (indoor) {
        for (const x of [-2, 2]) m.box(x, 0, -3.78, 2.48, 0.26, 0.4, slate);
        if (!exit) m.box(0, 0, -3.78, 1.55, 0.26, 0.4, slate);
        m.wall = [Math.sin(angle), 0, -Math.cos(angle)];
        wall(m, exit, random);
        if (i % 2 === 0) lantern(m, 1.28, 1.02, -3.38);
        m.wall = null;
      }
      if (!exit) return;
      if (water.has(land)) {
        for (let j = 0; j < 8; j++) m.box(0, 0.02, -0.98 - j * 0.4, 1.24, 0.09, 0.37, j % 2 ? wood : oak);
        for (const x of [-0.54, 0.54])
          for (const z of [-1.23, -3.77]) {
            m.round(x, 0, z, 0.1, 0.11, 0.53, wood, 7, oak);
            m.round(x, 0.31, z, 0.118, 0.118, 0.09, chalk);
          }
      } else if (indoor || land === 'city') {
        m.box(0, 0.041, -2.2, 1.14, 0.014, 3.56, indoor ? 0x963c37 : 0x957e69);
        for (const x of [-0.48, 0.48]) m.box(x, 0.055, -2.2, 0.047, 0.01, 3.5, indoor ? brass : chalk);
      }
      if (indoor || exit !== 'path') doorway(m, exit === 'closed');
      const paint = exit === 'closed' ? red : -0xffedb5;
      // The threshold marker also shows an opening on the lifted side.
      m.box(0, 0.04, -3.94, 1.26, 0.12, 0.14, paint);
      for (const sign of [-1, 1]) m.beam([sign * 0.19, 0.13, -3.12], [0, 0.13, -3.35], 0.048, paint);
    });
  }
  if (exits[4])
    m.at(...stairs, 0, () => {
      for (let i = 0; i < 6; i++) m.box(0, 0, 0.63 - i * 0.25, 0.86, 0.26 + i * 0.21, 0.255, slate, stone);
      if (exits[4] === 'closed') m.box(0, 1.32, -0.65, 0.95, 0.1, 0.3, red);
    });
  if (exits[5])
    m.at(...hatch, 0, () => {
      m.box(0, 0.05, 0, 1.09, 0.08, 1.12, slate, 0x211c29);
      for (const x of [-0.47, 0.47]) m.box(x, 0.13, 0, 0.1, 0.09, 1.08, oak);
      if (exits[5] === 'closed') m.box(0, 0.13, 0, 0.86, 0.11, 1.09, red);
      else for (let i = 0; i < 3; i++) m.box(0, 0.14, -0.2 + 0.27 * i, 0.88, 0.06, 0.09, oak);
    });
}

function tree(m, h, broad, snow) {
  m.round(0, -0.18, 0, h * 0.095, h * 0.04, h * 0.73, wood, 7);
  const crown = snow ? 0xe7eeed : 0x7eaa4c;
  if (broad) {
    for (const [x, y, z, s, c] of [
      [-0.14, 0.62, 0.06, 0.24, 0x477f4a],
      [0.12, 0.57, -0.07, 0.22, leaf],
      [0.04, 0.79, 0, 0.24, crown],
    ]) {
      m.stone(x * h, y * h, z * h, h * s, h * s * 1.14, h * s, c, 8);
    }
  } else {
    for (let i = 0; i < 3; i++) {
      const r = h * (0.32 - i * 0.065),
        y = h * (0.2 + i * 0.225);
      m.round(0, y, 0, r, 0.018, h * 0.46, [pine, 0x33775a, 0x4e9359][i], 8);
      if (snow) m.round(0, y + h * 0.14, 0, r * 0.76, 0.015, h * 0.35, crown);
    }
  }
}

function fallingLeaf(m, h, x) {
  const tumble = u => ({
    x: 0.74 * (u - 0.5) + 0.15 * Math.sin(2 * tau * u),
    y: h * 0.68 * (0.5 - u),
    z: 0.18 * Math.cos(2 * tau * u),
    yaw: tau * u,
    roll: 0.83 * Math.cos(2 * tau * u),
  });
  drift(m, [Math.sign(x) * 0.66, 0.46 * h, 0.18], 2.3 + h * 0.45, 4 + x + h, tumble, () => {
    m.stone(0, 0, 0, 0.145, 0.041, 0.085, 0xffbd3c, 4);
  });
}

function boulder(m, size, colour, cap) {
  m.round(0, -0.28, 0, size * 0.57, size * 0.16, size + 0.28, colour, 6);
  m.round(0, size * 0.72, 0, size * 0.29, 0.015, size * 0.62, cap, 6);
  m.stone(-size * 0.36, 0.17, size * 0.31, size * 0.26, size * 0.36, size * 0.31, tint(colour, 0.86));
}

function crystals(m, h, colour) {
  for (const [x, z, r] of [
    [0, 0, 1],
    [-0.37, -0.1, 0.6],
    [0.32, 0.27, 0.42],
  ]) {
    m.round(x, -0.2, z, 0.19, 0.24, r * h + 0.2, colour, 5);
    m.round(x, r * h, z, 0.24, 0.01, 0.48, tint(colour, 1.35), 5);
    const spiral = u => ({ x: 0.16 * Math.cos(tau * u), y: u - 0.5, z: 0.16 * Math.sin(tau * u) });
    drift(m, [x, r * h + 0.74, z], 2.4 + r, h + x, spiral, () => {
      m.round(0, -0.06, 0, 0.058, 0.006, 0.16, -0xcdffff, 4);
    });
  }
  m.light(0, 0.75, 0.32, 2.25, [0.19, 0.51, 0.98]);
}

function barrel(m, x, z) {
  m.round(x, 0, z, 0.29, 0.36, 0.43, wood, 10);
  m.round(x, 0.43, z, 0.36, 0.29, 0.43, wood, 10, oak);
  for (const y of [0.12, 0.65]) m.round(x, y, z, 0.34, 0.34, 0.08, iron, 10);
}

function table(m) {
  for (const x of [-0.51, 0.51]) for (const z of [-0.31, 0.31]) m.box(x, 0, z, 0.12, 0.78, 0.11, wood);
  m.box(0, 0.7, 0, 1.33, 0.13, 0.87, wood, oak);
  lantern(m, -0.32, 0.83, 0.08);
  m.round(0.27, 0.83, 0.1, 0.2, 0.24, 0.06, chalk, 10);
  m.stone(0.26, 0.92, 0.08, 0.14, 0.11, 0.12, red);
  m.round(0.43, 0, 0.78, 0.21, 0.14, 0.4, wood);
  m.round(0.43, 0.4, 0.78, 0.29, 0.28, 0.1, oak);
}

function market(m) {
  for (const x of [-0.88, 0.88]) for (const z of [-0.41, 0.41]) m.box(x, 0, z, 0.09, 1.88, 0.09, wood);
  m.box(0, 0.04, 0.25, 1.84, 0.66, 0.73, wood, oak);
  for (let i = 0; i < 7; i++) {
    const x = (i - 3) * 0.294,
      paint = i % 2 ? chalk : red;
    for (let j = 0; j < 3; j++) m.box(x, 1.92 - 0.145 * j, -0.5 + 0.44 * j, 0.295, 0.1, 0.45, paint);
    const flutter = t => ({ pitch: -0.25 * (1 + breeze(x * 2.5, 0, t * 1.36)) });
    m.animate([x, 1.63, 0.6], flutter, () => m.box(x, 1.39, 0.6, 0.295, 0.24, 0.05, paint));
    m.stone(x * 0.86, 0.81, 0.38, 0.13, 0.12, 0.13, [leaf, 0xe27530, red][i % 3]);
  }
}

function house(m, roof) {
  m.box(0, 0, 0, 1.72, 1.68, 1.43, 0xe0bb89);
  for (const x of [-0.82, 0.82]) for (const z of [-0.69, 0.69]) m.box(x, 0, z, 0.14, 1.78, 0.14, wood);
  for (const y of [0.08, 0.54, 1.46]) m.box(0, y, 0, 1.81, 0.11, 1.51, wood);
  for (const z of [-0.72, 0.72])
    for (const x of [-0.39, 0.39]) {
      m.box(x, 0.78, z, 0.46, 0.49, 0.05, -0xffc167);
      m.box(x, 0.78, z, 0.055, 0.53, 0.08, wood);
      m.box(x, 0.74, z, 0.55, 0.08, 0.12, wood);
    }
  const ridge = (w, y) => [
    [-w, y, -0.9],
    [w, y, -0.9],
    [w, y, 0.9],
    [-w, y, 0.9],
  ];
  m.solid(ridge(1.08, 1.64), ridge(0.08, 2.61), roof);
  m.box(0, 2.58, 0, 0.23, 0.15, 1.91, tint(roof, 0.8));
  m.box(0.61, 1.91, -0.46, 0.35, 0.79, 0.39, stone);
  m.box(0.61, 2.65, -0.46, 0.43, 0.14, 0.47, slate);
  m.light(0, 1.07, 0.94, 1.7, fire);
}

function fountain(m) {
  m.round(0, 0, 0, 1.02, 0.96, 0.32, stone, 14);
  m.round(0, 0.32, 0, 1.04, 1.04, 0.13, chalk, 14);
  m.round(0, 0.45, 0, 0.89, 0.89, 0.02, 0x4fbed5, 14);
  m.round(0, 0.46, 0, 0.29, 0.14, 0.76, stone);
  m.round(0, 1.1, 0, 0.21, 0.52, 0.18, chalk, 12, 0x428fbe);
  m.round(0, 1.28, 0, 0.09, 0.15, 0.34, 0x77d6e5);
  m.stone(0, 1.63, 0, 0.16, 0.19, 0.17, 0xaff1ef);
  // A bead accelerates down each jet, disappears into the foam and
  // kicks up a smaller drop. Both paths end below the water line.
  const jet = u => [0.72 * u, 1.58 + u * (0.92 - 2.04 * u), 0];
  for (let i = 0; i < 6; i++)
    m.at(0, 0, 0, (i * tau) / 6, () => {
      for (let j = 0; j < 4; j++)
        m.beam(jet(j / 4), jet((j + 1) / 4), 0.046 - j * 0.004, j < 2 ? 0x8fe4ec : 0x7cd3ee, 4);
      const progress = t => (t / (0.68 + i * 0.013) + i * 0.38) % 1;
      const bead = jet(0.6);
      const fall = t => {
        const [x, y] = jet(progress(t));
        return { x: x - bead[0], y: y - bead[1] };
      };
      m.animate(bead, fall, () => m.stone(...bead, 0.067, 0.087, 0.067, -0xcefbff, 4));
      m.stone(0.72, 0.49, 0, 0.1, 0.065, 0.12, 0xbbfcfb, 4);
      const splash = t => {
        const u = Math.min(1, 1.32 * progress(t));
        return { x: 0.08 * u, y: 1.18 * u * (1 - u) - 0.08, z: 0.14 * u };
      };
      m.animate(jet(1), splash, () => m.round(0.72, 0.44, 0, 0.053, 0.026, 0.1, -0xd6ffff, 4));
    });
}

function tower(m) {
  m.box(0, 0, 0, 1.56, 0.42, 1.6, slate);
  m.box(0, 0.42, 0, 1.37, 1.89, 1.4, stone);
  m.box(0, 2.31, 0, 1.59, 0.21, 1.59, slate);
  for (const x of [-0.62, 0, 0.62])
    for (const z of [-0.62, 0, 0.62]) {
      if (x || z) m.box(x, 2.52, z, 0.34, 0.32, 0.34, stone);
    }
  for (const x of [-0.69, 0.69]) m.box(x, 1.57, 0, 0.04, 0.54, 0.13, iron);
  banner(m, 0, 0.73, red);
}

function shrine(m) {
  m.box(0, 0, 0, 2.06, 0.2, 1.21, stone, chalk);
  for (const x of [-0.77, 0.77]) {
    m.round(x, 0.17, 0, 0.28, 0.24, 0.31, stone);
    m.round(x, 0.48, 0, 0.2, 0.16, 1.56, chalk, 10);
    m.round(x, 2.04, 0, 0.21, 0.27, 0.24, brass);
  }
  m.box(0, 2.28, 0, 2.15, 0.26, 0.69, chalk);
  m.box(0, 0.2, 0.21, 0.84, 0.63, 0.77, stone);
  m.round(0, 0.83, 0.21, 0.21, 0.39, 0.2, brass);
  flame(m, [0, 1.02, 0.21], () => {
    m.stone(0, 1.32, 0.21, 0.22, 0.36, 0.22, -0xffdf77);
    m.light(0, 1.33, 0.21, 2.5, fire);
  });
}

function portal(m) {
  m.round(0, 0, 0, 1.15, 1.08, 0.25, slate, 12);
  m.round(0, 0.25, 0, 0.97, 0.92, 0.12, brass, 12);
  const arc = (i, r) => [r * Math.cos((i * Math.PI) / 10), 1.37 + r * Math.sin((i * Math.PI) / 10), 0];
  for (let i = 0; i < 20; i++) {
    m.beam(arc(i, 1.03), arc(i + 1, 1.03), 0.17, i % 5 ? 0x8658a2 : brass);
    m.beam(arc(i, 0.84), arc(i + 1, 0.84), 0.056, -0x96edff, 4);
  }
  const centre = [0, 1.37, 0];
  const orbit = t => ({ roll: 0.61 * t, pitch: 0.37 * Math.sin(0.82 * t) });
  m.animate(centre, orbit, () => {
    for (let i = 0; i < 20; i += 3) m.stone(...arc(i, 0.59), 0.05, 0.07, 0.07, -0xf8dfe8, 4);
  });
  m.animate(centre, t => ({ y: 0.12 * Math.sin(1.7 * t), yaw: -0.96 * t }), () => {
    m.round(0, 1, 0, 0.005, 0.15, 0.37, -0xa8efff, 4);
    m.round(0, 1.37, 0, 0.15, 0.005, 0.37, -0xf5ebff, 4);
  });
  m.light(0, 1.39, 0.23, 3.55, [0.39, 0.62, 1.53]);
}

function cactus(m, h, coral) {
  const colour = coral ? 0xeb6857 : 0x398967;
  const branch = (x, y, length) => {
    m.round(x, y, 0, 0.12, 0.125, length, colour, 7);
    m.stone(x, y + length, 0, 0.13, 0.14, 0.13, colour);
  };
  branch(0, -0.16, h + 0.16);
  for (const side of [-1, 1]) {
    const y = h * (0.39 + side * 0.1);
    m.beam([0, y, 0], [side * 0.38, y, 0], 0.116, colour, 6);
    branch(side * 0.38, y - 0.09, h * 0.33);
    if (coral) {
      const rise = u => ({ y: 1.62 * (u - 0.5), x: 0.13 * Math.sin(2 * tau * u), z: 0.08 * Math.cos(tau * u) });
      drift(m, [0.38 * side, y + h * 0.33 + 0.87, 0.13], 2.8 + side * 0.39, y, rise, () => {
        m.stone(0, 0, 0, 0.092, 0.1, 0.09, 0x9fe5ee, 5);
        m.stone(0.034, 0.057, 0.044, 0.033, 0.032, 0.034, -0xe9ffff, 4);
      });
    }
  }
  m.stone(0, h + 0.17, 0, 0.08, 0.07, 0.1, coral ? chalk : red);
}

function reeds(m) {
  for (const x of [-0.31, -0.12, 0, 0.16, 0.29]) {
    const h = 1.18 - Math.abs(x) * 1.8;
    m.beam([x, 0, 0], [x * 1.6, h, 0.07], 0.06, leaf, 4);
    m.stone(x * 1.6, h, 0.07, 0.075, 0.24, 0.075, oak, 5);
  }
}

function boat(m) {
  const hull = (y, w, d) => [
    [-w, y, -d],
    [w, y, -d],
    [w, y, d],
    [0, y, d + 0.57],
    [-w, y, d],
  ];
  m.solid(hull(0, 0.36, 0.68), hull(0.39, 0.53, 0.96), wood, oak);
  m.box(0, 0.39, 0, 0.11, 2.15, 0.11, wood);
  const a = [0, 2.29, 0],
    b = [-0.73, 0.74, 0.07],
    c = [0.71, 0.74, 0.07];
  const belly = [0, 0.74, 0.38];
  for (const [from, to] of [
    [b, belly],
    [belly, c],
  ]) {
    m.triangle(a, from, to, chalk);
    m.triangle(to, from, a, chalk);
  }
  m.box(-0.23, 2.28, 0, 0.49, 0.22, 0.04, red);
}

function fence(m) {
  for (const x of [-0.81, 0, 0.81]) m.box(x, -0.21, 0, 0.13, 0.95, 0.14, wood);
  for (const y of [0.19, 0.51]) m.box(0, y, 0, 1.89, 0.11, 0.12, oak);
}

function scene(m, plan, random, height, snow) {
  const { land, feature } = plan;
  // Dressing stays in the corners. The open cross, the steps to the
  // north-east and the hatch to the south-west belong to the exits.
  const at = (x, z, turn, build) => m.at(x, height(x, z), z, turn, () => build(x, z));
  const back = build => at(-2.01, -2.14, -0.38, build);
  const right = build => at(2.62, -2.12, 0.32, build);
  const left = build => at(-2.71, 1.89, -0.78, build);
  const front = build => at(2.34, 2.43, -0.13, build);
  const rocks = () => {
    m.stone(0, 0.11, 0, 0.58, 0.38, 0.47, stone);
    m.stone(-0.49, 0.16, 0.14, 0.27, 0.23, 0.31, slate);
  };
  const buildings = { temple: shrine, gate: tower, guild: tower, portal, fountain, shop: market, inn: table };
  const landmark = buildings[feature];
  if (landmark) back(() => landmark(m));

  if (land === 'city') {
    const roof = random() < 0.5 ? 0xb44a2f : 0x3f6977;
    if (!landmark) back(() => house(m, roof));
    right(() => (feature === 'shop' || !landmark ? tower(m) : house(m, roof)));
    left(() => (feature === 'shop' ? table(m) : market(m)));
    front(() => {
      barrel(m, 0.22, 0);
      barrel(m, -0.46, -0.22);
    });
  } else if (rooms.has(land)) {
    if (!landmark) back(() => (land === 'ruins' ? shrine(m) : table(m)));
    right(() => {
      barrel(m, -0.12, 0.39);
      barrel(m, 0.31, -0.34);
      lantern(m, 0.31, 0.86, -0.34);
    });
    left(() => (land === 'ruins' ? crystals(m, 1, 0x569bd2) : table(m)));
    front(() => {
      m.box(0, 0, 0, 1.03, 0.52, 0.62, wood, oak);
      for (const x of [-0.32, 0.32]) m.box(x, 0, 0, 0.095, 0.54, 0.64, brass);
    });
  } else if (land === 'cave' || skylands.has(land)) {
    const cluster = () => crystals(m, 1.04 + random() * 0.92, random() < 0.5 ? 0x53c7ec : 0xb078de);
    if (!landmark) back(() => (land === 'cave' ? boulder(m, 2.13, slate, stone) : cluster()));
    right(cluster);
    left(cluster);
    if (skylands.has(land)) {
      for (let i = 0; i < 36; i++) {
        const x = (random() - 0.5) * 7.1,
          z = (random() - 0.5) * 7.1;
        if (Math.abs(x) < 0.89 || Math.abs(z) < 0.89) continue;
        const star = [x, 0.39 + random() * 2.9, z];
        const float = t => ({ x: 0.06 * Math.cos(t + x), y: 0.13 * Math.sin(0.94 * t + z) });
        m.animate(star, float, () => m.stone(...star, 0.035, 0.076, 0.036, -0xffe6a1, 4));
      }
    } else front(rocks);
  } else if (water.has(land)) {
    if (!landmark)
      back((x, z) => {
        const rock = t => {
          const phase = swell(x, z, t);
          // The keel stays in the water. Pitch follows the slope of a wave.
          return {
            y: 0.065 * (Math.sin(phase) - 1),
            pitch: 0.056 * Math.cos(phase),
            roll: 0.074 * Math.sin(1.3 * t),
          };
        };
        m.animate([0, 0, 0], rock, () => boat(m));
      });
    const bank = (x, z) => m.animate([0, 0, 0], t => ({ roll: 0.093 * Math.sin(swell(x, z, t)) }), () => reeds(m));
    right(bank);
    left(rocks);
    front(bank);
  } else if (land === 'desert' || land === 'underwater') {
    const coral = land === 'underwater';
    if (!landmark) back(() => boulder(m, 1.88, coral ? slate : 0xbf6939, coral ? 0x6bb2a0 : 0xffc972));
    right(() => cactus(m, 1.86, coral));
    left(() => cactus(m, 1.27, coral));
    front(() => {
      rocks();
      if (coral) return;
      // Sand lifts over the rocks, then settles on the sheltered side.
      const gust = u => ({ x: 2.1 * (u - 0.5), y: 1.9 * u * (1 - u) - 0.41, z: 0.08 * Math.sin(tau * u) });
      for (let i = 0; i < 5; i++)
        drift(m, [0, 0.6 + i * 0.055, i * 0.21 - 0.42], 2.7 + i * 0.14, 0.36 * i, gust, () => {
          m.stone(0, 0, 0, 0.15, 0.038, 0.058, 0xffdb94, 4);
        });
    });
  } else {
    const high = land === 'mountain';
    const wooded = land === 'forest';
    const plant = (x, z, h, broad) => {
      const sway = t => ({ roll: -0.051 * breeze(x, z, t), pitch: 0.018 * breeze(z, x, t) });
      m.animate([0, 0, 0], sway, () => tree(m, h, broad, snow));
      if (!snow && (broad || (wooded && h > 2))) fallingLeaf(m, h, x);
    };
    const grove = (x, z) => plant(x, z, 2.35 + random() * 0.79, !high && random() < 0.53);
    if (!landmark) back(high ? () => boulder(m, 2.61, slate, chalk) : grove);
    right(high || land === 'hills' ? () => boulder(m, 1.59, stone, high || snow ? chalk : slate) : grove);
    left(wooded || high ? grove : () => fence(m));
    front(rocks);
    if (wooded) {
      for (const [x, z, h] of [[3, -1.05, 1.79], [-2.89, -1.21, 1.68], [1.34, 2.83, 1.17]])
        at(x, z, 0, () => plant(x, z, h, false));
    }
  }
}

export function buildRoom(plan) {
  const m = new Mesh();
  const random = dice(plan.seed);
  const snow = ['snow', 'blizzard'].includes(plan.sky?.weather);
  const height = floor(m, plan, random, snow);
  edges(m, plan, random);
  scene(m, plan, random, height, snow);
  traveler(m, water.has(plan.land) ? 0.12 : 0.066, plan.appearance);
  // A low, wide room can fill up to 25% more of a short phone viewport.
  const span = 11.6;
  return new Model(m, lighting(plan), { target: [0, 0.86, 0], span, minHeight: span / 1.25 });
}
