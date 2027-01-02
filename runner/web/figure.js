// A hand-painted tabletop piece shared by the room and the character sheet.
// Materials and silhouettes are illustrations suggested by *visible* names.
// Nothing here decides statistics, what someone wears or what a spell does.
import { Mesh, Model } from './mesh.js';
import { effectLayers } from './effects.js';

const iron = 0x484755,
  steel = 0x94a9bb,
  shine = 0xe9f3f5;
const gold = 0xe5a34b,
  gilt = 0xffdf8d,
  copper = 0xa96434;
const leather = 0x703a29,
  boot = 0x472934,
  linen = 0xe6c587;
const wool = 0x4b3851,
  red = 0xb9312e,
  scarlet = 0xe84c32,
  fold = 0x772331;
const jade = 0x45dec2,
  amber = -0xffdd85,
  dark = 0x201b2a;
const tau = 2 * Math.PI;

// Twelve seconds, shared by the miniature in the room and the portrait.
// The pose depends only on the clock, so a change of gear can join it at
// any point. Three breaths, two glances, a blink before each glance.
const phase = seconds => (seconds % 12) * tau / 12;
const wave = (cycles, offset, pose) => seconds => pose(cycles * phase(seconds) + offset);

function breathe(seconds) {
  const a = phase(seconds), lift = Math.sin(3 * a);
  return { y: 0.018 * lift, pitch: -0.02 * lift, yaw: 0.033 * Math.sin(a), roll: 0.01 * Math.sin(2 * a) };
}

function look(seconds) {
  const a = phase(seconds), turn = Math.sin(a) ** 5;
  return { yaw: 0.218 * turn, roll: -0.028 * turn, pitch: 0.038 * turn * turn + 0.022 * Math.sin(3 * a - 0.6) };
}

function blink(seconds) {
  const open = Math.min(1, Math.abs(seconds % 6 - 1.5) / 0.15);
  return { sy: 0.09 + 0.91 * open * open * (3 - 2 * open) };
}

function material(name, fallback) {
  if (/gold|sun|yellow|brass/i.test(name)) return gold;
  if (/copper|bronze|dwarv/i.test(name)) return copper;
  if (/leather|hide|wood|brown|fur/i.test(name)) return leather;
  if (/silver|crystal|white|ivory/i.test(name)) return shine;
  if (/blue|sapphire|sea|frost/i.test(name)) return 0x3e75aa;
  if (/emerald|green|jade|forest/i.test(name)) return 0x248170;
  if (/red|ruby|fire|blood|scarlet/i.test(name)) return red;
  if (/black|dark|shadow/i.test(name)) return 0x313344;
  if (/purple|violet|amethyst/i.test(name)) return 0x8455ae;
  return fallback;
}

function pedestal(m, grand) {
  const r = grand ? 0.71 : 0.56;
  m.round(0, 0, 0, r, r + 0.02, 0.07, iron, 24);
  m.round(0, 0.07, 0, r + 0.02, r + 0.02, 0.04, gold, 24);
  m.round(0, 0.11, 0, r + 0.02, r - 0.03, 0.06, boot, 24, 0x523c3d);
  m.round(0, 0.17, 0, r - 0.07, r - 0.07, 0.008, copper, 24);
  m.round(0, 0.178, 0, r - 0.09, r - 0.09, 0.008, 0x694637, 24);
  if (grand)
    for (let i = 0; i < 16; i++)
      m.at(0, 0, 0, (i * tau) / 16, () => {
        m.box(0, 0.176, r - 0.114, 0.026, 0.015, i % 4 ? 0.051 : 0.123, gold);
        m.stone(0, 0.1, r + 0.016, 0.036, 0.036, 0.018, gilt, 4);
      });
}

function cloak(m, colour) {
  // Pleats flare away from the back and gather at the collar.
  const row = (width, y, z, pleat) =>
    Array.from({ length: 11 }, (_, i) => {
      const x = (i - 5) / 5;
      return [width * x, y + x * x * 0.067 + (i % 2) * pleat, z + x * x * 0.24 - (i % 2) * pleat];
    });
  const hem = row(0.504, 0.08, -0.45, 0.038);
  const edge = row(0.502, 0.125, -0.438, 0.038);
  const neck = row(0.32, 0.91, -0.213, 0.012);
  for (let i = 0; i < 10; i++)
    for (const [low, high, paint] of [
      [hem, edge, gold],
      [edge, neck, colour],
    ]) {
      m.quad(low[i], high[i], high[i + 1], low[i + 1], paint);
      m.quad(low[i + 1], high[i + 1], high[i], low[i], paint);
    }
}

function legs(m, gear) {
  for (const s of [-1, 1]) {
    const x = s * 0.146,
      z = s * 0.045;
    const foot = gear.feet ? material(gear.feet, leather) : boot;
    m.box(x, 0, z + 0.08, 0.192, 0.135, 0.282, foot);
    m.round(x, 0.11, z, 0.092, 0.111, 0.158, foot);
    if (gear.feet) {
      m.box(x, 0.04, z + 0.166, 0.197, 0.101, 0.138, steel);
      m.round(x, 0.198, z, 0.113, 0.115, 0.052, gold);
    }
    const legs = gear.legs ? material(gear.legs, steel) : wool;
    m.round(x, 0.252, z, 0.084, 0.107, 0.219, legs, 7);
    if (gear.legs) m.stone(x, 0.304, z + 0.066, 0.098, 0.102, 0.086, legs);
  }
  m.round(0, 0.373, 0, 0.296, 0.2, 0.25, gear.body ? iron : wool, 10);
  m.round(0, 0.372, 0, 0.297, 0.284, 0.036, gear.body ? gold : fold, 10);
}

function torso(m, gear) {
  if (gear.cloak) {
    m.animate([0, 0.91, -0.213], t => ({
      pitch: 0.054 + 0.046 * Math.sin(4 * phase(t)),
      roll: 0.042 * Math.sin(2 * phase(t) - 0.7),
    }), () => cloak(m, material(gear.cloak, 0x205975)));
  } else m.stone(0, 0.62, -0.19, 0.34, 0.42, 0.22, fold);
  const armour = gear.body ? material(gear.body, steel) : 0x70435b;
  m.round(0, 0.566, 0, 0.208, 0.301, 0.36, armour, 10);
  if (gear.body) {
    m.stone(0, 0.804, 0.115, 0.277, 0.189, 0.184, armour, 10);
    for (const s of [-1, 1]) {
      m.beam([s * 0.185, 0.827, 0.223], [0, 0.71, 0.283], 0.022, gold);
      m.stone(s * 0.298, 0.923, 0, 0.163, 0.13, 0.198, armour, 8);
      m.round(s * 0.298, 0.878, 0, 0.165, 0.163, 0.032, gold, 8);
    }
  }
  m.round(0, 0.541, 0, 0.251, 0.242, 0.099, gear.waist ? material(gear.waist, copper) : boot, 10);
  m.box(0, 0.543, 0.239, 0.118, 0.089, 0.038, gold);
  m.box(0, 0.561, 0.26, 0.07, 0.05, 0.016, boot);
  if (gear.waist) {
    m.box(-0.177, 0.48, 0.194, 0.116, 0.148, 0.066, leather);
    m.box(-0.177, 0.579, 0.194, 0.134, 0.057, 0.088, copper);
  }
  m.round(0, 0.911, 0, 0.37, 0.257, 0.155, gear.cloak ? material(gear.cloak, red) : red, 10);
  m.stone(0, 0.939, 0.347, 0.068, 0.068, 0.046, gold, 7);
  for (const [item, y] of [
    [gear.neck, 0.83],
    [gear.pendant, 0.738],
  ]) {
    if (!item) continue;
    for (const s of [-1, 1]) m.beam([s * 0.203, 0.952, 0.287], [0, y, 0.323], 0.014, gilt);
    m.stone(0, y, 0.328, 0.047, 0.065, 0.03, material(item, jade), 6);
  }
}

function head(m, headgear, blind) {
  // A shadowed face keeps the token recognisable in a hood or an open helm.
  const cap = !!headgear;
  const paint = cap ? material(headgear, steel) : scarlet;
  m.stone(0, 1.267, 0, 0.348, 0.388, 0.342, cap ? iron : red, 10);
  m.stone(0, 1.25, 0.155, 0.299, 0.318, 0.232, cap ? paint : fold, 10);
  m.stone(0, 1.224, 0.224, 0.26, 0.266, 0.179, dark, 10);
  if (blind) m.box(0, 1.208, 0.38, 0.47, 0.096, 0.07, 0x643a6a);
  else m.animate([0, 1.263, 0.391], blink, () => {
    for (const s of [-1, 1]) m.stone(s * 0.094, 1.263, 0.391, 0.033, 0.052, 0.025, amber, 6);
  });
  if (!cap) {
    m.round(0, 1.426, 0, 0.304, 0.205, 0.151, scarlet, 10);
    m.stone(0, 1.55, -0.08, 0.211, 0.137, 0.23, scarlet);
    m.beam([0, 1.589, -0.08], [0, 1.615, -0.394], 0.072, red);
    m.stone(0, 1.603, -0.408, 0.073, 0.086, 0.083, gold);
    return;
  }
  m.round(0, 1.391, 0, 0.372, 0.233, 0.238, paint, 12);
  m.round(0, 1.623, 0, 0.244, 0.082, 0.065, paint, 12);
  m.round(0, 1.353, 0.026, 0.399, 0.393, 0.081, gold, 12);
  for (const s of [-1, 1]) {
    m.box(s * 0.257, 1.076, 0.204, 0.096, 0.311, 0.212, paint);
    m.stone(s * 0.258, 1.164, 0.305, 0.043, 0.047, 0.024, gilt, 6);
  }
  if (/mining|lamp/i.test(headgear)) {
    m.beam([0, 1.445, 0.286], [0, 1.445, 0.442], 0.115, iron, 10);
    m.stone(0, 1.445, 0.44, 0.098, 0.099, 0.046, amber, 9);
    m.light(0, 1.481, 0.53, 0.69, [0.78, 0.37, 0.125]);
  } else if (/crown|circlet/i.test(headgear)) {
    for (let i = 0; i < 8; i++)
      m.at(0, 0, 0, (i * tau) / 8, () => {
        m.round(0, 1.42, 0.345, 0.095, 0.008, 0.248, gold, 4);
        m.stone(0, 1.452, 0.411, 0.042, 0.058, 0.025, jade, 5);
      });
  } else if (/hat|wizard|witch|pointy/i.test(headgear)) {
    m.round(0, 1.407, 0, 0.477, 0.385, 0.095, paint, 12);
    m.round(0, 1.487, 0, 0.373, 0.03, 0.489, paint, 12);
  } else {
    m.stone(0, 1.712, -0.072, 0.07, 0.127, 0.305, red, 9);
    m.box(0, 1.217, 0.386, 0.054, 0.214, 0.055, gold);
  }
}

function shield(m, name) {
  // A convex kite shield with a gold rim. The centre faces the viewer.
  const plate = material(name, 0x326882);
  const corners = [
    [-0.3, 0.22],
    [0, 0.354],
    [0.3, 0.22],
    [0.255, -0.16],
    [0, -0.433],
    [-0.255, -0.16],
  ];
  for (let i = 0; i < corners.length; i++) {
    const [x, y] = corners[i],
      [u, v] = corners[(i + 1) % corners.length];
    const a = [x, y, 0],
      b = [u, v, 0];
    m.triangle(a, [0, 0, 0.122], b, plate);
    m.triangle(a, b, [0, 0, -0.05], leather);
    m.beam(a, b, 0.032, gold);
    m.stone(x, y, 0.02, 0.032, 0.032, 0.025, gilt, 5);
  }
  for (const s of [-1, 1]) {
    m.beam([0, 0, 0.13], [s * 0.247, 0.157, 0.04], 0.029, gilt);
    m.beam([0, 0, 0.13], [0, s * 0.33, 0.034], 0.029, gold);
  }
  m.stone(0, 0, 0.133, 0.106, 0.106, 0.057, gilt, 8);
  m.stone(0, 0, 0.185, 0.061, 0.066, 0.037, jade);
}

function blade(m, length, paint, lean) {
  const centre = [lean * 0.62, length * 0.62, 0];
  const tip = [lean, length, 0];
  const edge = [
    [-0.085, 0, 0],
    [0, 0, -0.031],
    [0.085, 0, 0],
    [0, 0, 0.031],
  ];
  const top = edge.map(([x, , z]) => [centre[0] + x, centre[1], z]);
  m.solid(edge, top, paint);
  for (let i = 0; i < 4; i++) m.triangle(top[i], tip, top[(i + 1) % 4], i % 2 ? shine : paint);
}

const bow = /\b(?:long|short|cross|war|great)?bow\b/i;

function weapon(m, name, loaded) {
  const paint = material(name, steel);
  if (/claws/i.test(name)) {
    for (let i = -1; i <= 1; i++) m.at(i * 0.078, 0.03, 0.127, 0, () => blade(m, 0.369, paint, -0.115));
  } else if (bow.test(name)) {
    for (const s of [-1, 1]) {
      const curve = [-0.186, s * 0.353, 0.04],
        tip = [-0.034, s * 0.662, 0];
      m.beam([-0.041, 0, 0], curve, 0.043, copper);
      m.beam(curve, tip, 0.035, gold);
      m.beam(tip, [0.012, 0, 0], 0.009, linen);
    }
    if (loaded) {
      m.beam([0.24, -0.23, 0.06], [-0.37, 0.4, 0.06], 0.016, leather);
      m.stone(-0.355, 0.416, 0.069, 0.049, 0.075, 0.033, shine, 4);
    }
  } else if (/\bstick\b|\bcudgel\b/i.test(name)) {
    m.beam([0.043, -0.224, 0], [-0.124, 0.422, 0], 0.047, leather, 6);
    m.beam([-0.124, 0.414, 0], [-0.246, 0.69, -0.018], 0.066, copper, 6);
    m.beam([-0.124, 0.409, 0], [-0.071, 0.542, 0], 0.037, copper);
  } else if (/staff|stave|spear|lance|trident|pike|wand|\brod\b/i.test(name)) {
    const short = /wand|rod/i.test(name);
    m.beam([0, short ? -0.21 : -0.68, 0], [-0.155, 0.875, 0], 0.044, leather, 7);
    m.round(-0.15, 0.795, 0, 0.086, 0.091, 0.108, gold);
    if (/spear|lance|trident|pike/i.test(name)) m.at(-0.153, 0.9, 0, 0, () => blade(m, 0.373, paint, -0.046));
    else {
      m.stone(-0.154, 1, 0, 0.12, 0.149, 0.115, -0x80eefa, 6);
      m.light(-0.154, 1, 0, 0.87, [0.083, 0.51, 0.68]);
    }
  } else if (/axe|hammer|mace|club|flail/i.test(name)) {
    m.beam([0.04, -0.23, 0], [-0.182, 0.646, 0], 0.051, copper, 6);
    m.round(-0.172, 0.426, 0, 0.076, 0.076, 0.263, gold);
    if (/axe/i.test(name)) {
      for (const s of [-1, 1]) {
        m.stone(-0.179 + s * 0.155, 0.575, 0, 0.166, 0.196, 0.057, paint, 6);
        m.beam([-0.179 + s * 0.286, 0.47, 0], [-0.179 + s * 0.286, 0.681, 0], 0.032, steel, 4);
      }
    } else if (/hammer/i.test(name)) {
      m.box(-0.17, 0.47, 0, 0.501, 0.229, 0.214, paint);
      for (const s of [-1, 1]) m.box(-0.17 + s * 0.198, 0.45, 0, 0.074, 0.27, 0.253, gold);
    } else m.stone(-0.18, 0.564, 0, 0.173, 0.229, 0.163, paint, 8);
  } else {
    m.round(0, -0.191, 0, 0.037, 0.037, 0.387, boot);
    m.stone(0, -0.193, 0, 0.067, 0.071, 0.07, gold);
    for (const s of [-1, 1]) m.beam([0, 0.138, 0], [s * 0.208, 0.208, 0], 0.034, gold);
    m.at(0, 0.155, 0, 0, () => blade(m, /dagger|knife|dirk/i.test(name) ? 0.411 : 0.866, paint, -0.26));
    m.stone(0, 0.17, 0.037, 0.062, 0.059, 0.065, jade);
  }
}

function lantern(m, x, y, z) {
  m.round(x, y, z, 0.108, 0.113, 0.063, gold, 6);
  m.round(x, y + 0.055, z, 0.078, 0.081, 0.151, amber, 6);
  m.round(x, y + 0.202, z, 0.122, 0.038, 0.088, copper, 6);
  m.light(x, y + 0.132, z, 0.905, [1.34, 0.54, 0.14]);
}

// Coordinates relative to the grip. A bag hangs from its handle, while
// a drinking cup and a book rest on the palm.
function held(m, name, side) {
  if (/\b(?:bag|pouch|sack|satchel|pack|backpack)\b/i.test(name)) {
    const hide = material(name, 0xa4552a);
    for (const s of [-1, 1]) m.beam([0, 0, 0], [s * 0.133, -0.186, 0.065], 0.024, leather);
    m.box(0, -0.432, 0.063, 0.349, 0.268, 0.178, hide);
    m.box(0, -0.42, 0.064, 0.36, 0.038, 0.191, boot);
    m.box(0, -0.289, 0.081, 0.366, 0.139, 0.205, leather);
    m.box(0, -0.343, 0.19, 0.058, 0.184, 0.023, hide);
    m.box(0, -0.311, 0.207, 0.091, 0.066, 0.016, gold);
    m.box(0, -0.3, 0.217, 0.051, 0.038, 0.014, boot);
  } else if (/\b(?:cup|goblet|mug|tankard|chalice)\b/i.test(name)) {
    m.round(0, 0.083, 0, 0.102, 0.078, 0.038, copper);
    m.round(0, 0.118, 0, 0.086, 0.128, 0.181, material(name, steel));
    m.round(0, 0.294, 0, 0.137, 0.137, 0.032, gold);
    m.round(0, 0.325, 0, 0.106, 0.106, 0.004, dark);
    for (const y of [0.163, 0.263]) m.beam([side * 0.086, y, 0], [side * 0.193, y, 0], 0.023, gold);
    m.beam([side * 0.193, 0.161, 0], [side * 0.193, 0.267, 0], 0.023, gold);
  } else if (/scroll|book|tome/i.test(name)) {
    m.box(0, 0.091, 0, 0.218, 0.288, 0.095, red, gold);
    m.box(0, 0.119, 0, 0.231, 0.237, 0.065, linen);
  } else if (/sword|blade|dagger|knife|axe|mace|stick|hammer|spear|staff|wand/i.test(name)) {
    m.at(0, 0, 0, side > 0 ? Math.PI : 0, () => weapon(m, name, false));
  } else if (/torch|light|lamp|lantern|candle/i.test(name)) {
    lantern(m, 0, 0.102, 0);
  } else {
    m.round(0, 0.09, 0, 0.08, 0.137, 0.059, gold);
    m.stone(0, 0.235, 0, 0.119, 0.137, 0.118, material(name, jade));
  }
}

function arm(m, gear, s, shoulder) {
  const x = s * 0.393,
    elbow = [s * 0.397, 0.631, 0.047];
  m.beam(shoulder, elbow, 0.106, gear.arms ? material(gear.arms, steel) : fold, 8);
  m.stone(...elbow, 0.109, 0.113, 0.123, gear.arms ? iron : wool);
  m.beam(elbow, [x, 0.732, 0.255], 0.092, gear.arms ? steel : wool, 7);
  const wrist = s < 0 ? gear.rightWrist : gear.leftWrist;
  if (wrist) m.beam([x, 0.674, 0.158], [x, 0.701, 0.207], 0.115, material(wrist, gold), 8);
  m.stone(x, 0.718, 0.264, 0.112, 0.112, 0.103, gear.hands ? material(gear.hands, iron) : leather);
  const ring = s < 0 ? gear.rightRing : gear.leftRing;
  if (ring) m.stone(x, 0.741, 0.366, 0.031, 0.032, 0.021, material(ring, gold), 6);
}

function arms(m, gear) {
  const grip = gear.shield && !gear.weapon ? -1 : 1;
  const light = !gear.weapon && (!gear.held || grip > 0) ? -1 : !gear.shield && !gear.held ? 1 : 0;
  // Each shoulder carries the whole arm and everything in its hand.
  for (const s of [-1, 1]) {
    const shoulder = [s * 0.246, 0.907, 0];
    m.animate(shoulder, t => ({
      pitch: 0.036 * Math.sin(3 * phase(t) - 0.32) + s * 0.015 * Math.sin(2 * phase(t)),
      roll: s * 0.018 * Math.sin(3 * phase(t)),
    }), () => {
      arm(m, gear, s, shoulder);
      if (gear.weapon && s < 0) m.at(-0.412, 0.718, 0.287, 0, () => weapon(m, gear.weapon, gear.loaded));
      if (gear.shield && s > 0) m.at(0.487, 0.687, 0.38, -0.35, () => shield(m, gear.shield));
      if (gear.held && grip === s) m.at(0.411 * s, 0.718, 0.291, 0, () => held(m, gear.held, s));
      if (gear.light && light === s) lantern(m, s * 0.41, 0.815, 0.271);
    });
  }
  if (gear.light && !light) lantern(m, 0.239, 0.354, 0.238);
  if (gear.loaded && !bow.test(gear.weapon)) {
    m.beam([0.184, 0.47, -0.289], [0.314, 1.129, -0.331], 0.091, leather);
    for (let i = 0; i < 3; i++) m.beam([0.253, 1.06, -0.329], [0.369 + i * 0.073, 1.311, -0.349], 0.021, linen);
  }
}

// A tapered, four-sided crystal. Its ridge runs from the base to the
// point. The two faces on one side pick up the brighter colour.
function shard(m, base, tip, width, depth, colour, glint) {
  const dx = tip[0] - base[0], dy = tip[1] - base[1];
  const unit = width / Math.hypot(dx, dy);
  const [x, y, z] = base.map((v, i) => v * 0.6 + tip[i] * 0.4);
  const rim = [
    [x + dy * unit, y - dx * unit, z], [x, y, z + depth],
    [x - dy * unit, y + dx * unit, z], [x, y, z - depth],
  ];
  for (let i = 0; i < rim.length; i++) {
    const a = rim[i], b = rim[(i + 1) % rim.length];
    m.triangle(base, a, b, i === 0 || i === 3 ? colour : glint);
    m.triangle(a, tip, b, i === 0 || i === 3 ? glint : colour);
  }
}

function around(m, count, build) {
  for (let i = 0; i < count; i++) m.at(0, 0, 0, tau * i / count, () => build(i));
}

function halo(m, colour) {
  const orbit = wave(1, 0, a => ({ yaw: a, y: 0.017 * Math.sin(2 * a), roll: 0.023 * Math.cos(2 * a) }));
  m.animate([0, 1.828, 0], orbit, () => {
    around(m, 24, i => {
      m.beam([-0.065, 1.828, 0.458], [0.065, 1.828, 0.458], 0.012, colour, 4);
      if (i % 3 === 0) shard(m, [0, 1.794, 0.458], [0, 1.914, 0.458], 0.034, 0.025, colour, -0xfff2cd);
    });
  });
  m.light(0, 1.934, 0.37, 1.25, [0.65, 0.47, 0.12]);
}

function wings(m, colour) {
  for (const s of [-1, 1]) {
    for (let i = 0; i < 6; i++) {
      const end = [s * (0.965 - i * 0.061), 1.418 - i * 0.14, -0.326 - i * 0.025];
      const root = [s * 0.187, 0.937 - i * 0.06, -0.224];
      // The trailing feathers catch up a little later on each stroke.
      const stroke = wave(4, -0.12 * i, a => ({
        roll: s * 0.135 * Math.sin(a),
        yaw: s * (0.155 * Math.cos(a) - 0.075),
      }));
      m.animate(root, stroke, () => {
        shard(m, root, end, 0.095 - i * 0.004, 0.048, colour, 0x6ab8ce);
        m.beam([s * 0.482, 1.12 - i * 0.109, -0.269 - i * 0.014], end, 0.014, -0xe3fafa, 4);
      });
    }
  }
}

function speed(m, colour) {
  for (const s of [-1, 1]) {
    for (let i = 0; i < 2; i++) {
      const dash = wave(7, -1.32 * i, a => ({ y: 0.042 * Math.sin(a), roll: s * 0.094 * Math.cos(a) }));
      m.at(s * (0.833 + i * 0.111), 1.183 - i * 0.31, 0.033, 0, () => {
        m.animate([0, 0, 0], dash, () => {
          m.beam([s * 0.111, 0.211, 0], [0, 0, 0], 0.031, amber, 4);
          m.beam([0, 0, 0], [s * 0.099, 0.048, 0], 0.029, colour, 4);
          m.beam([s * 0.099, 0.048, 0], [s * 0.017, -0.133, 0], 0.024, amber, 4);
        });
      });
    }
  }
}

// Each segment has a local origin on the ring. A phase offset sends the
// movement around it without turning the tall effects in front of the gear.
function segment(cycles, pose, draw) {
  return (m, colour, height, offset) => {
    m.animate([0, 0, 0], wave(cycles, offset, pose), () => draw(m, colour, height, offset));
  };
}

// Embers and bubbles rise on the near side of a small oval and shrink
// as they recede. The path closes without popping in or flashing.
function mote(m, centre, offset, draw) {
  m.animate(centre, wave(6, offset, a => {
    const size = 0.68 + 0.32 * Math.cos(a);
    return { x: 0.036 * Math.cos(a), y: 0.081 * Math.sin(a), z: 0.062 * Math.cos(a), sx: size, sy: size, sz: size };
  }), draw);
}

const segments = {
  fire: segment(9, a => ({ sy: 0.96 + 0.19 * Math.sin(a), roll: 0.185 * Math.cos(a) }), (m, colour, h, offset) => {
    shard(m, [0, -0.062, 0], [0.068, h, 0], 0.089, 0.065, colour, -0xf04c35);
    shard(m, [0, -0.046, 0.052], [-0.034, h * 0.64, 0.074], 0.039, 0.022, amber, colour);
    mote(m, [0.026, h + 0.1, 0], offset, () => {
      shard(m, [0.009, h + 0.056, 0], [0.044, h + 0.143, 0], 0.021, 0.014, colour, amber);
    });
  }),
  frost: segment(3, a => ({ sy: 0.98 + 0.124 * Math.sin(a), yaw: 0.28 * Math.cos(a) }), (m, colour, h) => {
    shard(m, [0.025, -0.054, 0], [0.057, h + 0.082, -0.067], 0.066, 0.048, colour, -0xe0ffff);
    shard(m, [0.004, -0.024, 0], [-0.094, h * 0.59, 0.068], 0.042, 0.029, -0x588cfd, colour);
  }),
  venom: segment(4, a => ({ x: 0.028 * Math.cos(a), y: 0.058 * Math.sin(a) }), (m, colour, h, offset) => {
    m.stone(-0.02, 0.082, 0, 0.063, 0.071, 0.06, 0x7abf4f, 5);
    const centre = [0.054, h + 0.049, 0.025];
    mote(m, centre, offset, () => m.stone(...centre, 0.034, 0.039, 0.034, colour, 4));
  }),
  hex: segment(5, a => ({ yaw: 0.46 * Math.cos(a), roll: 0.19 * Math.sin(a) }), (m, colour, h) => {
    shard(m, [0.015, -0.028, 0], [-0.087, h, 0], 0.032, 0.025, colour, -0x9942bb);
    shard(m, [-0.03, 0.061, 0], [0.101, h * 0.81, 0], 0.025, 0.021, colour, -0xfed2fd);
  }),
  ward: segment(3, a => ({ y: 0.028 * Math.sin(a), yaw: 0.31 * Math.cos(a) }), (m, colour, h) => {
    shard(m, [0, -0.098, 0], [0, h * 0.62, 0], 0.082, 0.039, colour, -0xd9e6ff);
  }),
  growth: segment(4, a => ({ sx: 0.9 + 0.26 * Math.cos(a), sy: 1 + 0.13 * Math.sin(a) }), (m, colour, h) => {
    for (const s of [-1, 1])
      shard(m, [0, 0, 0], [s * 0.101, h * 0.8, 0.04], 0.046, 0.022, colour, -0xb4ffb1);
  }),
  veil: segment(3, a => ({ x: 0.063 * Math.cos(a), y: 0.042 * Math.sin(a) }), (m, colour, h) => {
    m.beam([-0.107, h, 0], [0.107, h - 0.073, 0.009], 0.013, colour, 4);
  }),
  spark: segment(4, a => ({ y: 0.071 * Math.sin(a), yaw: a }), (m, colour, h) => {
    shard(m, [0, h - 0.12, 0], [0, h + 0.068, 0], 0.036, 0.025, colour, -0xf7ecff);
  }),
};

// Share a bounded number of segments between all active auras. Each occurs
// on both sides. Height falls at the front to leave the equipment in view.
// Two lamps share the available light, regardless of how many spells apply.
function auras(m, layers) {
  const radius = 0.758, count = 2 * Math.max(8, layers.length);
  const half = radius * Math.tan(Math.PI / count);
  const height = i => 0.078 + 0.21 * Math.sin(i * tau / count) ** 2;
  around(m, count, i => {
    const { id, colour } = layers[(i % (count / 2)) % layers.length];
    m.beam([-half, height(i + 0.5), radius], [half, height(i - 0.5), radius], 0.012, -colour, 4);
    const h = 0.17 + (i % 2 ? 0.096 : 0) + height(i) * 0.4;
    m.at(0, height(i), radius, 0, () => segments[id](m, -colour, h, 5 * tau * i / count));
  });
  const lamp = [16, 8, 0].map(bits =>
    layers.reduce((sum, { colour }) => sum + ((colour >> bits) & 255), 0) / (layers.length * 330));
  for (const s of [-1, 1]) m.light(s * 0.501, 0.283, 0.413, 1, lamp);
}

const silhouettes = { halo, wings, speed };

export function traveler(m, base, appearance, grand = false) {
  const gear = appearance?.gear ?? {};
  const layers = effectLayers(appearance);
  m.at(0, base, 0, grand ? 0 : -0.37, () => {
    pedestal(m, grand);
    m.at(0, 0.186, 0, 0, () => {
      legs(m, gear);
      m.animate([0, 0.56, 0], breathe, () => {
        torso(m, gear);
        m.animate([0, 1.02, 0.07], look, () => head(m, gear.head, layers.some(layer => layer.id === 'blind')));
        arms(m, gear);
        for (const { id, colour } of layers) silhouettes[id]?.(m, -colour);
      });
      const ring = layers.filter(layer => segments[layer.id]);
      if (ring.length) {
        const sway = wave(2, 0, a => ({ yaw: 0.152 * Math.sin(a) }));
        m.animate([0, 0, 0], sway, () => auras(m, ring));
      }
    });
  });
}

export function portrait(appearance) {
  const mesh = new Mesh();
  traveler(mesh, 0, appearance, true);
  return new Model(
    mesh,
    {
      azimuth: -0.81,
      elevation: 0.78,
      ambient: [0.74, 0.78, 0.87],
      key: [0.68, 0.54, 0.39],
    },
    { target: [0, 0.965, 0], span: 2.52 }
  );
}
