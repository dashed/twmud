// The page's own logic, without a browser: the game text and the map. Run with Node:
//
//   node --test runner/tests/page.test.mjs
//
// The page itself is checked in a browser by hand (see "Play in a browser" in README.md).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dress, parse, select, Screen } from '../web/text.js';
import { Atlas, ROOMS_MAX, WAYS_MAX, signs, turns } from '../web/map.js';
import { corners, describeSky, describeTerrain, landscape, landmark, readSky } from '../web/scenery.js';
import { bendTrail, board } from '../web/tabletop.js';
import { mapStyle, mapStyles } from '../web/styles.js';
import { Mesh, Model } from '../web/mesh.js';
import { Miniature, resolution } from '../web/miniature.js';
import { Motion, motionSettings } from '../web/motion.js';
import { MotionClock } from './motion-clock.mjs';
import { buildRoom, roomPlan } from '../web/room.js';
import { readAppearance, effectNames, slots } from '../web/appearance.js';
import { effectChanges, effectCue, effectLayers } from '../web/effects.js';
import { CharacterSheet } from '../web/character.js';
import { portrait, traveler } from '../web/figure.js';
import { Trail, VOID, Walker, direction } from '../web/walk.js';
import './stream-cases.mjs';
import './wiki.test.mjs';
import { Panels, connectPanels, enter, meters } from '../web/panels.js';
import { browser, camera, drawing, frame, frames, street, visiting } from './drawing.mjs';

const PLAIN = Object.freeze({ fg: -1, bg: -1, bold: false, underline: false, inverse: false });

test('without terrain, scenery follows the visible room first and its zone second', () => {
  for (const [name, zone, scene] of [
    ['Fountain Square', 'Sanctuary Proper', 'city'],
    ['Along the river', 'Sanctuary Proper', 'water'],
    ['A narrow trail', 'Haon-Dor Forest', 'forest'],
    ['The Temple', 'Haon-Dor Forest', 'ruins'],
    ['The Phoenix', 'Newbie Academy', 'ruins'],
    ['Under the mountain', '', 'mountain'],
    ['A deep tunnel', 'Frost Mountain', 'cave'],
    ['The Dunes', 'The Realm', 'desert'],
    ['Portal of Creation', 'Sanctuary Proper', 'sky'],
    ['A room', '', 'plain'],
    ['Seat of the Forester', 'Township', 'plain'],
  ]) {
    assert.equal(landscape({ name, zone }), scene, name);
  }
  assert.equal(landmark('The Tower Inn'), 'inn');
  assert.equal(landmark('Old Tower Weapon Shop'), 'shop');
  assert.equal(landmark('The Beginning'), null);
  assert.equal(landmark('Outside the Tower Inn'), null);
});

test('a numbered room learns its ground independently of its name, zone and shelter', () => {
  const atlas = new Atlas();
  for (const type of ['inside', 'city', 'field', 'forest', 'hills', 'mountain', 'water', 'river', 'air', 'underwater', 'desert', 'sky']) {
    for (const outdoors of [false, true]) {
      const terrain = { type, outdoors };
      const room = atlas.enter({ num: 25, name: 'A bend', terrain }, 25);
      assert.deepEqual(room.terrain, terrain);
      assert.equal(landscape(room), type);
    }
  }
  const terrain = { type: 'hills', outdoors: true };
  const info = { num: 25, name: 'Rolling Hills and Trees', zone: { name: 'The Forest' }, terrain };
  assert.equal(landscape(atlas.enter(info, 25)), 'hills');
  assert.equal(atlas.enter({ ...info, num: null }, 25), null);
  assert.equal(atlas.rooms.size, 1);
  assert.equal(landscape(atlas.enter({ ...info, terrain: { type: 'river', outdoors: false } }, 25)), 'river');
  assert.equal(landscape(atlas.enter({ ...info, terrain: undefined }, 25)), 'forest');
  assert.equal(atlas.rooms.get(25).terrain, null, 'no invented terrain on an older server');
});

test('illustration hints never become observed terrain', () => {
  const inside = { type: 'inside', outdoors: false };
  const room = { name: 'The Tower Inn', zone: 'Forest', terrain: inside };
  assert.equal(landscape(room), 'inside');
  assert.equal(landscape({ ...room, name: 'A deep cellar' }), 'cave');
  assert.equal(landscape({ ...room, name: 'Portal of Creation' }), 'sky');
  assert.equal(landscape({ ...room, name: 'A winding path', terrain: { ...inside, outdoors: true } }), 'forest');
  assert.equal(describeTerrain({ type: 'hills', outdoors: true }), 'Hills · Outdoors');
  assert.equal(describeTerrain({ type: 'city', outdoors: false }), 'City · Indoors');
  assert.equal(describeTerrain(inside), 'Indoors');
  assert.equal(describeTerrain({ ...inside, outdoors: true }), '“Inside” terrain · Outdoors');
  assert.equal(describeTerrain(null), '');
});

test('an old map gains terrain on visits and keeps its marks, position and exits', () => {
  const old = { v: 1, rooms: [
    [6, 'Market', 3, 5, -2, 0, { n: { to: 7 } }, 1, { note: 'East gate', danger: true }],
    [7, 'Tower', 3, 5, -3, 0, {}, 2],
  ] };
  const atlas = Atlas.fromJSON(old);
  const market = atlas.rooms.get(6);
  assert.equal(market.terrain, null);
  assert.equal(landscape(market), 'city');
  const terrain = { type: 'field', outdoors: true };
  atlas.enter({ num: 6, name: market.name, exits: { n: {} }, terrain: { ...terrain, extra: 'ignored' } }, 7);
  const data = JSON.parse(JSON.stringify(atlas));
  assert.deepEqual(data.rooms[0][8], { ...old.rooms[0][8], terrain });
  assert.deepEqual(data.rooms[1], old.rooms[1]);
  const saved = Atlas.fromJSON(data).rooms.get(6);
  assert.deepEqual(saved, market);
  assert.equal(landscape(saved), 'field');
  assert.deepEqual([saved.part, saved.x, saved.y, saved.z, saved.exits.n.to], [3, 5, -2, 0, 7]);
});

test('messages and saved maps discard malformed terrain and unknown types alike', () => {
  const atlas = new Atlas();
  for (const terrain of [null, 'desert', 1, [], {}, { type: 'sky' }, { type: 'air', outdoors: 'false' },
    ...['cave', 'unknown', '__proto__', 'constructor', ['hills'], 2].map((type) => ({ type, outdoors: true }))]) {
    const room = atlas.enter({ num: 1, name: 'A street', terrain }, null);
    assert.equal(room.terrain, null);
    const data = atlas.toJSON();
    assert.equal(data.rooms[0].length, 8);
    data.rooms[0].push({ terrain });
    const saved = Atlas.fromJSON(data).rooms.get(1);
    assert.equal(saved.terrain, null);
    assert.equal(landscape(saved), 'city');
  }
});

test('one pattern at most fits between rooms, including where landscapes meet', () => {
  const rooms = [
    { name: 'Forest', x: -1, y: -1 }, { name: 'Beach', x: -1, y: 0 },
    { name: 'Beach', x: 0, y: -1 }, { name: 'Town', x: 0, y: 0 },
    { name: 'Unknown', x: 5, y: 5 },
  ];
  const all = [...corners(rooms)];
  assert.equal(all.length, 9);
  assert.equal(new Set(all.map(({ x, y }) => `${x},${y}`)).size, 9);
  assert.deepEqual(all.slice(0, 4), [...corners(rooms.slice(0, 1))], 'the first room keeps its tree');
  assert.deepEqual(new Set(all.map(({ scene }) => scene)), new Set(['forest', 'water', 'city']));
});

// Each character with its style, and line ends: what the page shows of some pieces.
const shown = (pieces) =>
  pieces.flatMap((p) => (p.end ? ['\n'] : [...p.text].map((c) => `${JSON.stringify(p.style)}${c}`))).join('|');

// A small generator, so that a failure can be run again.
function generator(seed) {
  return (n) => {
    seed = (seed * 1103515245 + 12345) & 0x7fffffff;
    return seed % n;
  };
}

test('game text shows the same however it is split into messages', () => {
  const random = generator(7);
  const bits = ['a', ' ', '\x1b', '[', '1', ';', '3', 'm', 'H', '\n', '\r', '\x07', '\xe9', '\x9b', '\xff'];
  const codes = ['\x1b[31m', '\x1b[0m', '\x1b[33;1m', '\n\r', '\x1b[2J', '\x1b[7m', '\x1b[x'];
  for (let t = 0; t < 2000; t++) {
    let text = '';
    for (let i = random(40); i > 0; i--) text += random(4) === 0 ? codes[random(codes.length)] : bits[random(bits.length)];
    const whole = parse(text, PLAIN, '');
    for (let cut = 0; cut <= text.length; cut++) {
      const first = parse(text.slice(0, cut), PLAIN, '');
      const second = parse(text.slice(cut), first.style, first.pending);
      assert.equal(shown([...first.pieces, ...second.pieces]), shown(whole.pieces), JSON.stringify([text, cut]));
      assert.equal(second.pending, whole.pending);
    }
    for (const piece of whole.pieces) {
      if (!piece.end) assert.doesNotMatch(piece.text, /[\x00-\x08\x0a-\x1f\x7f-\x9f]/, JSON.stringify(text));
    }
  }
});

test('colours, line ends and escape sequences', () => {
  const { pieces, style } = parse('\x1b[31;1mred\x1b[0m x\n\r\x1b[2Jy\x1b[3', PLAIN, '');
  assert.deepEqual(pieces.map((p) => p.text ?? 'end'), ['red', ' x', 'end', 'y']);
  assert.deepEqual([pieces[0].style.fg, pieces[0].style.bold], [1, true]);
  assert.deepEqual(style, PLAIN);
  assert.equal(select(PLAIN, '38;5;200;32').fg, 2, '256 colours are skipped whole');
  // An escape that never ends is dropped, not kept for ever.
  assert.equal(parse(`\x1b[${'1;'.repeat(40)}`, PLAIN, '').pending, '');
});

test('the login screens get colour, and lose no text', () => {
  const marked = (text, whole = true) => dress(text, whole).filter(([, c]) => c !== '');
  assert.deepEqual(marked('       @@       @!!!!!  ##  !!!!.com  ').map(([t, c]) => t + c),
    ['@@f3', '@f3', '!!!!!f1', '##f11 bold', '!!!!f1']);
  assert.deepEqual(marked('1) Human            2) Elf   ').map(([t]) => t), ['1)', '2)']);
  assert.deepEqual(marked('0] Exit from Thieves World.').map(([t]) => t), ['0]']);
  assert.deepEqual(marked('What is your sex? M)ale F)emale').map(([t]) => t), ['M)', 'F)']);
  assert.deepEqual(marked('  STR=14,  INT=9').map(([t]) => t), ['14', '9']);
  assert.deepEqual(marked('Wrong password.'), [['Wrong password.', 'f9 bold']]);
  for (const ask of ['Password: ', 'Did I get that right, X (Y/N)? ', '*** PRESS RETURN: ', 'Behavior:']) {
    assert.deepEqual(marked(ask, false), [[ask, 'ask']]);
  }
  // The rest of a line that is still coming may change what it is.
  for (const part of ['  ####', '1) Hum', 'Welcome to ', 'Wrong']) assert.deepEqual(marked(part, false), []);
  for (const plain of ['8/06/10 - Death no longer costs a level!', 'Hi there!!', '', '#']) assert.deepEqual(marked(plain), []);

  const random = generator(11);
  const bits = ['#', '@@', '!', ' ', '  ', '1)', '0]', 'M)', 'a', ':', '? ', '.com', "'?'", 'STR=', '7', '---', '<b>'];
  for (let t = 0; t < 5000; t++) {
    let text = '';
    for (let i = random(12); i > 0; i--) text += bits[random(bits.length)];
    for (const whole of [true, false]) assert.equal(dress(text, whole).map(([part]) => part).join(''), text);
  }
});

test('a change of size keeps the end in view, and a player who scrolled back where they are', () => {
  // Only what Screen asks of the page: a browser tells of the scroll before the new size.
  let scrolled;
  let resized;
  globalThis.ResizeObserver = class {
    constructor(call) { resized = call; }
    observe() {}
  };
  const output = {
    clientWidth: 800, clientHeight: 600, scrollHeight: 2000, scrollTop: 1400,
    addEventListener(_, call) { scrolled = call; },
  };
  const told = [];
  const screen = new Screen(output, { onScroll: (atEnd) => told.push(atEnd) });
  resized();
  const shrink = (height) => {
    output.clientHeight = height;
    scrolled();
    resized();
  };
  shrink(300);
  assert.equal(screen.following, true);
  assert.equal(output.scrollTop, output.scrollHeight, 'the end is in view');
  assert.deepEqual(told, [], 'the player did not scroll');
  output.scrollTop = 500;
  scrolled();
  assert.equal(screen.following, false);
  assert.deepEqual(told, [false]);
  shrink(200);
  assert.equal(output.scrollTop, 500, 'stays where the player scrolled to');
});

const info = (num, exits, name = `R${num}`) => ({ num, name, zone: { num: 1, name: 'Z' }, exits });

test('rooms are placed by the way they were reached', () => {
  const atlas = new Atlas();
  const at = (room) => [room.part, room.x, room.y, room.z];
  assert.deepEqual(at(atlas.enter(info(1, { e: { to: 2 }, s: { to: 3 } }), null)), [0, 0, 0, 0]);
  assert.deepEqual(at(atlas.enter(info(2, { w: { to: 1 }, u: { to: 5 } }), 1)), [0, 1, 0, 0]);
  assert.deepEqual(at(atlas.enter(info(5, { d: { to: 2 } }), 2)), [0, 1, 0, 1]);
  assert.deepEqual(at(atlas.enter(info(3, { n: { to: 1 }, e: { to: 4 } }), 1)), [0, 0, 1, 0]);
  assert.deepEqual(at(atlas.enter(info(4, { w: { to: 3 }, n: { to: 2 } }), 3)), [0, 1, 1, 0]);
  // East of room 1 is taken by room 2: room 7 goes one further.
  assert.deepEqual(at(atlas.enter(info(7, { w: { to: 1 } }), 1)), [0, 2, 0, 0]);
  // Reached with no known way: a part of its own; joined to it, its neighbour too.
  assert.deepEqual(at(atlas.enter(info(9, {}), 7)), [1, 0, 0, 0]);
  assert.deepEqual(at(atlas.enter(info(20, { s: { to: 9 } }), 9)), [1, 0, -1, 0]);
  // A room seen again keeps its place, and what is new about it.
  assert.deepEqual(at(atlas.enter(info(1, { e: { to: 2 }, s: { to: 3 }, n: { to: 6 } }), 20)), [0, 0, 0, 0]);
  assert.deepEqual(Object.keys(atlas.rooms.get(1).exits), ['n', 'e', 's']);
  // No number: not placed.
  assert.equal(atlas.enter({ num: null, name: 'A maze of side Streets' }, 1), null);
});

// The directions and lines of a path.
const taken = (steps) => steps && steps.map(({ dir, line }) => dir ?? line);

test('walking takes known exits only', () => {
  const atlas = new Atlas();
  atlas.enter(info(1, { e: { to: 2 }, s: { to: 3 } }), null);
  atlas.enter(info(2, { w: { to: 1 } }), 1);
  atlas.enter(info(3, { n: { to: 1 }, e: { to: 4 } }), 1);
  atlas.enter(info(4, { w: { to: 3 }, n: { to: 2, closed: true }, e: { to: 99 } }), 3);
  assert.deepEqual(taken(atlas.path(1, 4)), ['s', 'e']);
  assert.deepEqual(taken(atlas.path(4, 2)), ['w', 'n', 'e'], 'a closed exit without a door to open');
  assert.equal(atlas.path(4, 99), null, 'never been there');
  assert.equal(atlas.path(1, 1), null);
});

// 1 -e- 2 -e- 3 -e- 4, and the long way round from 1 to 4: 5, 6, 7, 8, 9, 10.
function ring() {
  const atlas = new Atlas();
  const row = [1, 2, 3, 4];
  const round = [1, 5, 6, 7, 8, 9, 10, 4];
  const exits = new Map();
  const join = (from, dir, to, back) => {
    exits.set(from, { ...exits.get(from), [dir]: { to } });
    exits.set(to, { ...exits.get(to), [back]: { to: from } });
  };
  row.slice(1).forEach((num, i) => join(row[i], 'e', num, 'w'));
  round.slice(1).forEach((num, i) => join(round[i], i < 4 ? 's' : 'u', num, i < 4 ? 'n' : 'd'));
  for (const [num, all] of exits) atlas.enter(info(num, all), null);
  return atlas;
}
const SHORT = ['e', 'e', 'e'];
const LONG = ['s', 's', 's', 's', 'u', 'u', 'u'];

test('no path goes through a dangerous room', () => {
  const atlas = ring();
  assert.deepEqual(taken(atlas.path(1, 4)), SHORT);
  atlas.rooms.get(2).danger = true;
  assert.deepEqual(taken(atlas.path(1, 4)), LONG);
  atlas.rooms.get(7).danger = true;
  assert.equal(atlas.path(1, 4), null);
  assert.deepEqual(taken(atlas.path(1, 4, { dangers: true })), SHORT);
  assert.deepEqual(taken(atlas.path(2, 4)), ['e', 'e'], 'out of one');
});

test('a closed door is opened when that is shorter, and a stuck one only when it must be', () => {
  const atlas = ring();
  // The game does not say where a closed door leads: the map remembers.
  atlas.enter(info(2, { w: { to: 1 }, e: { door: 'gate', closed: true } }), 1);
  assert.equal(atlas.rooms.get(2).exits.e.to, 3);
  assert.deepEqual(taken(atlas.path(1, 4)), SHORT);
  const stuck = new Set(['2e']);
  assert.deepEqual(taken(atlas.path(1, 4, { stuck })), LONG);
  atlas.rooms.get(7).danger = true;
  assert.deepEqual(taken(atlas.path(1, 4, { stuck })), SHORT);
  // What goes into a command is one word.
  atlas.enter(info(2, { w: { to: 1 }, e: { door: 'gate\nquit', closed: true } }), 1);
  assert.equal(atlas.path(1, 4, { stuck }), null);
});

test('a way that is no exit is taken when it is shorter', () => {
  const atlas = ring();
  assert.ok(atlas.addWay(1, 'touch mirror', 10));
  assert.deepEqual(taken(atlas.path(1, 10)), ['touch mirror']);
  assert.deepEqual(taken(atlas.path(1, 2)), ['e']);
  // A ride takes long: six steps are quicker.
  atlas.dropWay(1, 'touch mirror');
  atlas.addWay(1, '', 10);
  assert.equal(taken(atlas.path(1, 10)).length, 4);
  atlas.enter(info(50, {}), null);
  atlas.addWay(4, '', 50);
  assert.deepEqual(taken(atlas.path(1, 50)), [...SHORT, '']);
  assert.equal(atlas.path(50, 1), null, 'no way back');
  // One line leads to one room, a room has few ways, and a line is one line.
  atlas.addWay(4, '', 7);
  assert.deepEqual(atlas.rooms.get(4).ways, [{ line: '', to: 7 }]);
  for (let n = 0; n < WAYS_MAX + 3; n++) atlas.addWay(3, `say ${n}`, 7);
  assert.equal(atlas.rooms.get(3).ways.length, WAYS_MAX);
  for (const bad of ['a\nquit', 'a\r', 'x'.repeat(81), ' look', null, 5]) assert.equal(atlas.addWay(2, bad, 7), false);
  assert.deepEqual(atlas.rooms.get(2).ways, []);
});

test('levels and parts can be looked through', () => {
  const atlas = ring();
  assert.deepEqual(atlas.levels(0), [-1, 0, 1]);
  atlas.enter(info(50, {}, 'Far'), null);
  assert.deepEqual(atlas.levels(1), [0]);
  assert.deepEqual(atlas.places().map(({ part, rooms, name }) => [part, rooms, name]), [[1, 1, 'Far'], [0, 10, 'R1']]);
  atlas.enter(info(3, atlas.rooms.get(3).exits), null);
  assert.deepEqual(atlas.places().map(({ part, name }) => [part, name]), [[0, 'R1'], [1, 'Far']]);
});

// A walk with its own clock: what it sent, what it said last, and how to let time pass.
function walking(t, atlas) {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const sent = [];
  const said = [];
  const forgot = [];
  const walker = new Walker({ send: (l) => sent.push(l), say: (s) => said.push(s), forgot: () => forgot.push(1) });
  const enter = (num, exits = atlas.rooms.get(num).exits) => {
    atlas.enter(info(num, exits), null);
    walker.arrived(num);
  };
  return { walker, sent, forgot, enter, said: () => said[said.length - 1], pass: (ms) => t.mock.timers.tick(ms) };
}

test('a walk takes a step when the last one has arrived', (t) => {
  const atlas = ring();
  const { walker, sent, said, enter, pass } = walking(t, atlas);
  walker.start(atlas, 1, 4);
  assert.deepEqual(sent, ['east']);
  assert.match(said(), /Walking to R4: 3 to go/);
  enter(1); // a light went out
  assert.deepEqual(sent, ['east']);
  enter(2);
  enter(3);
  assert.deepEqual(sent, ['east', 'east', 'east']);
  enter(4);
  assert.equal(walker.active, false);
  assert.equal(said(), '');
  pass(100000);
  assert.equal(said(), '', 'and that is all');
});

test('a walk stops where it does not know the way any more', (t) => {
  const atlas = ring();
  const { walker, sent, said, enter, pass } = walking(t, atlas);
  const stopped = (why) => {
    assert.equal(walker.active, false);
    assert.match(said(), why);
    const lines = sent.length;
    enter(2);
    pass(100000);
    assert.equal(sent.length, lines, 'nothing more is sent');
  };
  walker.start(atlas, 1, 4);
  enter(9);
  stopped(/not where that way led/);
  walker.start(atlas, 1, 4);
  walker.arrived(null);
  stopped(/not where that way led/);
  walker.start(atlas, 1, 4);
  pass(3999);
  assert.ok(walker.active);
  pass(1);
  stopped(/did not open/);
  walker.start(atlas, 1, 4);
  walker.stop('Stopped walking.');
  stopped(/^Stopped walking\.$/);
  atlas.rooms.get(4).danger = true;
  walker.start(atlas, 1, 4);
  stopped(/R4 is marked as dangerous/);
  atlas.rooms.get(4).danger = false;
  atlas.rooms.get(3).danger = true;
  atlas.rooms.get(7).danger = true;
  walker.start(atlas, 1, 4);
  stopped(/leads through a room marked as dangerous/);
  atlas.enter(info(50, {}), null);
  walker.start(atlas, 1, 50);
  stopped(/No exit that you have seen leads into R50/);
  atlas.enter(info(51, { e: { to: 50 } }), null);
  walker.start(atlas, 1, 50);
  stopped(/No way to R50 that you know of/);

  // The next room now reports that east goes to R7, marked above.
  atlas.rooms.get(3).danger = false;
  const before = sent.length;
  walker.start(atlas, 1, 4);
  enter(2, { w: { to: 1 }, e: { to: 7 } });
  assert.deepEqual(sent.slice(before), ['east'], 'no second move into R7');
  stopped(/east now leads somewhere else/);
});

test('a walk opens a door, and goes round one that does not open', (t) => {
  const atlas = ring();
  const shut = { w: { to: 1 }, e: { door: 'gate', closed: true } };
  const { walker, sent, said, enter, pass } = walking(t, atlas);
  enter(2, shut);
  walker.start(atlas, 1, 4);
  enter(2);
  assert.deepEqual(sent, ['east', 'open gate east']);
  enter(2, { ...shut, u: { to: 77 } });
  assert.equal(sent.length, 2, 'still closed');
  enter(2, { w: { to: 1 }, e: { door: 'gate', to: 3 } });
  assert.deepEqual(sent.slice(2), ['east']);
  enter(2, shut); // somebody closes it first
  assert.deepEqual(sent.slice(3), ['open gate east']);
  pass(4000);
  assert.match(said(), /the gate did not open/);
  walker.start(atlas, 1, 4);
  assert.deepEqual(sent.slice(4), ['south'], 'the long way round');

  // A different character on this page has a separate map of the same gate.
  const other = ring();
  other.enter(info(2, shut), 1);
  walker.start(other, 1, 4);
  walker.start(atlas, 1, 4);
  assert.deepEqual(sent.slice(5), ['east', 'south'], 'only the first map has tried the door');
});

test('a walk types a remembered line, and waits to be carried', (t) => {
  const atlas = ring();
  atlas.enter(info(50, {}), null);
  atlas.enter(info(51, {}), null);
  atlas.addWay(1, 'touch mirror', 50);
  atlas.addWay(50, '', 51);
  const { walker, sent, said, forgot, enter, pass } = walking(t, atlas);
  walker.start(atlas, 1, 51);
  assert.deepEqual(sent, ['touch mirror']);
  enter(50);
  assert.deepEqual(sent, ['touch mirror'], 'nothing to type');
  assert.match(said(), /Waiting to be carried on/);
  pass(35000);
  enter(51);
  assert.equal(walker.active, false);
  assert.equal(forgot.length, 0);
  // A ride that does not come was none. A line stays: the player said that it is one.
  walker.start(atlas, 50, 51);
  pass(40000);
  assert.match(said(), /nothing carried you on/);
  assert.deepEqual([atlas.rooms.get(50).ways, forgot.length], [[], 1]);
  walker.start(atlas, 1, 50);
  pass(4000);
  assert.equal(walker.active, false);
  assert.equal(atlas.rooms.get(1).ways.length, 1);

  // The player can change the map between the move and the remembered line.
  const before = sent.length;
  walker.start(atlas, 2, 50);
  enter(1);
  enter(50);
  assert.deepEqual(sent.slice(before), ['west', 'touch mirror']);
  for (const to of [51, null]) {
    atlas.addWay(1, 'touch mirror', 50);
    walker.start(atlas, 2, 50);
    if (to === null) atlas.dropWay(1, 'touch mirror');
    else atlas.addWay(1, 'touch mirror', to);
    enter(1);
    assert.equal(walker.active, false);
    assert.match(said(), /no longer on the map/);
  }
  assert.deepEqual(sent.slice(before + 2), ['west', 'west'], 'only the first step was still allowed');
});

test('directions are read as the game reads them', () => {
  assert.deepEqual(['n', 'NOR', ' south ', 'u', 'down'].map(direction), ['n', 'n', 's', 'u', 'd']);
  assert.deepEqual(['', ' ', 'northern', 'look', 'n e'].map(direction), [null, null, null, null, null]);
});

test('a way is found when it is clear what led there', () => {
  let time = 0;
  // Room 5 has an exit into the dark, north, and one to room 2, east.
  const moved = (typed, from, to) => {
    const atlas = new Atlas();
    atlas.enter(info(5, { n: {}, e: { to: 2 } }), null);
    const trail = new Trail(() => time);
    for (const [line, before] of typed) {
      time -= before;
      trail.typed(line);
      time += before;
    }
    return [trail.moved(atlas, from, to), atlas.rooms.get(5).exits.n.to];
  };
  const none = [null, undefined];
  assert.deepEqual(moved([], 5, 9), [{ from: 5, line: '', to: 9 }, undefined], 'carried');
  assert.deepEqual(moved([['look', 10001]], 5, 9), [{ from: 5, line: '', to: 9 }, undefined], 'long ago');
  assert.deepEqual(moved([['look', 2001]], 5, 9), none, 'did it, or the room did');
  assert.deepEqual(moved([['n', 2001]], 5, 9), none, 'the same of an exit');
  assert.deepEqual(moved([[' touch mirror ', 500]], 5, 9), [{ from: 5, line: 'touch mirror', to: 9 }, undefined]);
  assert.deepEqual(moved([['touch mirror', 500], ['look', 100]], 5, 9), none, 'which of them?');
  assert.deepEqual(moved([['n', 500]], 5, 9), [null, 9], 'the exit into the dark leads there');
  assert.deepEqual(moved([['e', 500]], 5, 9), none, 'an exit that led elsewhere');
  assert.deepEqual(moved([['w', 500]], 5, 9), [{ from: 5, line: 'w', to: 9 }, undefined], 'no such exit');
  for (const line of ['flee', 'FL', 'goto 9', 'go 9']) assert.deepEqual(moved([[line, 5]], 5, 9), none, line);
  assert.deepEqual(moved([['touch mirror', 5]], 5, 2), none, 'an exit leads there');
  assert.deepEqual(moved([['x'.repeat(81), 5]], 5, 9), none);
  assert.deepEqual(moved([], 5, null), none);
  assert.deepEqual(moved([], 7, 9), none);
  assert.deepEqual(moved([], 5, VOID), none, 'idle for long');
});

test('a death marks the room that the game names', () => {
  const atlas = ring();
  assert.equal(atlas.died(3), atlas.rooms.get(3));
  assert.deepEqual([atlas.rooms.get(3).danger, atlas.rooms.get(3).note], [true, 'You died here.']);
  assert.equal(atlas.died(3), null, 'known');
  for (const nowhere of [99, null, undefined]) assert.equal(atlas.died(nowhere), null);
  atlas.rooms.get(4).note = 'Shop';
  atlas.died(4);
  assert.equal(atlas.rooms.get(4).note, 'Shop');

  // The text keeps all the points even after a heavy hit. Only the
  // coloured bar stops at an end of the meter.
  const hurt = meters({ hp: -3, maxhp: 10, mana: 1, maxmana: 4, move: 5, maxmove: 0 });
  assert.deepEqual(hurt.map(({ id, text, words, top, part, low }) => [id, text, words, top, part, low]), [
    ['v-hp', '-3/10', '-3 of 10', 10, 0, true],
    ['v-mana', '1/4', '1 of 4', 4, 0.25, false],
    ['v-move', '5/0', '5 of 0', 1, 1, false],
  ]);

  const sent = [];
  let map = atlas;
  const page = new Panels({
    send: (text) => sent.push(text),
    playing() {},
    character(name, previous) {
      if (previous && previous !== name) map = new Atlas();
    },
    room: (info) => enter(map, null, info, null),
    died: (num) => map.died(num),
  });
  page.ask();
  assert.deepEqual(sent, [], 'no negotiation yet');
  page.receive('S');
  page.line('east');
  page.ask();
  const supports = 'GCore.Supports.Set ["Char 1","Room 1"]';
  assert.deepEqual(sent, ['GCore.Hello {"client":"tw web","version":"1"}', supports, 'Least', supports]);
  sent.length = 0;
  page.receive('GChar.Name {"name":"Propann"}');
  const shop = 'GRoom.Info {"num":99,"name":"Shop","exits":{}}';
  page.receive(shop);
  page.receive('GChar.Died {"num":99}');
  assert.equal(atlas.rooms.get(99).danger, true);
  page.receive('GRoom.Info {"num":null}');
  page.receive('GChar.Died {"num":100}');
  assert.equal(atlas.rooms.has(100), false, 'not seen');
  page.receive('GChar.Died {');

  // A god renames a player who has not moved. Only the name changed.
  page.receive(shop);
  assert.deepEqual(sent, []);
  page.receive('GChar.Name {"name":"Azalea"}');
  assert.deepEqual(sent, [supports]);
  page.receive('GChar.Name {"name":"Azalea"}');
  page.receive(shop);
  assert.deepEqual(sent, [supports], 'the answer should not start another refresh');
  assert.equal(map.rooms.get(99).name, 'Shop');
  assert.equal(map.rooms.get(99).danger, false);
  assert.equal(atlas.rooms.get(99).danger, true, 'the first map keeps its own marks');
});

test('the first connection end stops both late reports and writes', () => {
  for (const ending of ['before open', 'close', 'game']) {
    const sent = [], received = [];
    const socket = Object.assign(new EventTarget(), { send: text => sent.push(text) });
    const event = type => socket.dispatchEvent(new Event(type));
    const feed = data => socket.dispatchEvent(Object.assign(new Event('message'), { data }));
    const connection = connectPanels(socket, {
      open: () => received.push('open'),
      playing() {},
      character: name => received.push(name),
      end(reason) {
        assert.ok(connection.closed && !connection.open);
        received.push(reason);
      },
    });
    feed('GChar.Name {"name":"Early"}');
    connection.line('west');
    assert.deepEqual([received, sent], [[], []]);
    if (ending !== 'before open') {
      event('open');
      feed('S');
      feed('GChar.Name {"name":"Era"}');
      connection.line('east');
      assert.equal(sent.at(-1), 'Least');
      sent.length = 0;
    }
    if (ending === 'game') feed('XEnded');
    else event('close');
    connection.ask();
    connection.line('north');
    event('open');
    feed('GChar.Name {"name":"Late"}');
    feed('XToo late');
    event('close');
    assert.deepEqual(sent, []);
    assert.deepEqual(received, ending === 'before open' ? [''] : ['open', 'Era', ending === 'game' ? 'Ended' : '']);
    assert.equal(connection.name, ending === 'before open' ? null : 'Era', 'the map still has an owner');
  }
});

// A room that only leads out, as the Portal of Creation does, down to a street of three.
function portal() {
  const atlas = street(3);
  atlas.enter({ num: 9, name: 'Portal', zone: { num: 0, name: 'Town' }, exits: { d: { to: 1 } } }, null);
  atlas.enter(info(20, {}), null);
  return atlas;
}

test('a room that only leads out is out of reach, until a recall leads there', (t) => {
  const atlas = portal();
  const { walker, sent, said, enter } = walking(t, atlas);
  const reach = (from) => [...atlas.reach(from)].sort((a, b) => a - b);
  assert.deepEqual(reach(3), [1, 2]);
  assert.deepEqual(reach(9), [1, 2, 3], 'the way out is known');
  atlas.rooms.get(2).danger = true;
  assert.deepEqual([reach(9), reach(3)], [[1], []], 'not past a danger, nor into it');
  atlas.rooms.get(2).danger = false;
  walker.start(atlas, 3, 9);
  assert.match(said(), /^No exit that you have seen leads into Portal\. If a scroll/);
  walker.start(atlas, 9, 20);
  assert.match(said(), /leads into R20/);
  assert.ok(atlas.setRecall('recite recall', 9));
  assert.deepEqual(reach(3), [1, 2, 9]);
  assert.deepEqual(reach(20), [1, 2, 3, 9], 'and on from there');
  assert.deepEqual(taken(atlas.path(20, 2)), ['recite recall', 'd', 'e']);
  assert.deepEqual(taken(atlas.path(3, 1)), ['w', 'w'], 'it is the last resort');
  atlas.rooms.get(9).danger = true;
  assert.equal(atlas.path(3, 9), null);
  assert.deepEqual(reach(3), [1, 2]);
  atlas.rooms.get(9).danger = false;
  sent.length = 0;
  walker.start(atlas, 20, 1);
  assert.deepEqual(sent, ['recite recall']);
  enter(9);
  enter(1);
  assert.deepEqual([sent, walker.active], [['recite recall', 'down'], false]);
  atlas.dropRecall();
  assert.equal(atlas.path(3, 9), null);
});

test('a recall is one line to one room, and is stored', () => {
  const atlas = portal();
  for (const [line, to] of [['a\nquit', 9], ['', 9], [undefined, 9], ['recite recall', 'x'], ['recite recall', undefined]]) {
    assert.equal(atlas.setRecall(line, to), false);
  }
  assert.equal(atlas.recall, null);
  const stored = () => Atlas.fromJSON(JSON.parse(JSON.stringify(atlas)));
  assert.equal(stored().recall, null);
  atlas.setRecall('recite recall', 9);
  assert.deepEqual(stored().recall, { line: 'recite recall', to: 9 });
  assert.equal(Atlas.fromJSON({ v: 1, rooms: [], recall: { line: 'a\nquit', to: 9 } }).recall, null);
  // What the map may type already is not asked about again.
  const trail = new Trail(() => 0);
  trail.typed('recite recall');
  assert.equal(trail.moved(atlas, 3, 9), null);
  trail.typed('recite recall');
  assert.deepEqual(trail.moved(atlas, 3, 20), { from: 3, line: 'recite recall', to: 20 }, 'it leads elsewhere now');
});

test('a walk ends when a room on its way is marked as dangerous', (t) => {
  const atlas = ring();
  const { walker, said, enter } = walking(t, atlas);
  walker.start(atlas, 1, 4);
  enter(2);
  for (const num of [1, 2, 7]) atlas.rooms.get(num).danger = true;
  walker.marked();
  assert.ok(walker.active, 'not on the rest of the way');
  atlas.rooms.get(4).danger = true;
  walker.marked();
  assert.equal(walker.active, false);
  assert.match(said(), /R4 is marked as dangerous/);
  walker.marked();
});

test('a malformed room cannot teach a destination to the last exit', () => {
  for (const num of [-1, 1e7, 0.5, '8', undefined]) {
    const atlas = new Atlas();
    const trail = new Trail(() => 0);
    const origin = atlas.enter(info(2, { n: {} }), null);
    trail.typed('north');
    const { room, way } = enter(atlas, 2, info(num, {}), trail);
    assert.equal(room, null);
    assert.equal(way, null);
    assert.deepEqual(origin.exits.n, {});
    assert.equal(atlas.rooms.size, 1);
  }
});

test('lines typed ahead are not taken for a ride', () => {
  const atlas = new Atlas();
  atlas.enter(info(5, { e: { to: 2 } }), null);
  atlas.enter(info(2, { w: { to: 5 } }), 5);
  const trail = new Trail(() => 0);
  trail.typed('e');
  trail.typed('touch mirror');
  assert.equal(trail.moved(atlas, 5, 2), null);
  assert.deepEqual(trail.moved(atlas, 2, 9), { from: 2, line: 'touch mirror', to: 9 });
  trail.typed('leave');
  trail.typed('touch mirror');
  assert.equal(trail.moved(atlas, 5, 2), null, 'which line did it is not clear');
  assert.equal(trail.moved(atlas, 2, 9), null, 'nor is it here');
  atlas.addWay(2, 'touch mirror', 9);
  assert.equal(trail.moved(atlas, 2, 9), null, 'known already');

  // East came out of the dark. Being carried on immediately afterwards
  // says nothing about the east exit of the room we have just found.
  trail.typed('east');
  enter(atlas, null, info(6, { e: {} }), trail);
  assert.equal(enter(atlas, 6, info(7, {}), trail).way, null);
  const six = atlas.rooms.get(6);
  assert.equal(six.exits.e.to, undefined);
  assert.deepEqual(six.ways, [], 'an earlier line also rules out a certain ride');
  trail.typed('touch mirror');
  assert.deepEqual(enter(atlas, 7, info(8, {}), trail).way, { from: 7, line: 'touch mirror', to: 8 });

  // East did nothing. The map took us north before a room carried us on.
  atlas.enter(info(8, { n: { to: 9 } }), 7);
  trail.typed('east');
  assert.equal(enter(atlas, 8, info(9, { e: {} }), trail, true).way, null);
  assert.equal(enter(atlas, 9, info(10, {}), trail).way, null);
  assert.equal(atlas.rooms.get(9).exits.e.to, undefined);
  assert.deepEqual(atlas.rooms.get(9).ways, []);
});

const signsOf = (atlas, zone, taken) => signs(atlas, [...atlas.rooms.values()].filter((room) => room.z === 0), zone, taken);

test('a displaced exit leaves by its door, stays between rooms and reads the same in reverse', () => {
  // Path of Money can be three cells south of the tavern, with two other
  // rooms between them. Also try turns in every direction and self loops.
  const from = { x: -1, y: 1 };
  for (const [dir, back, dx, dy] of [['n', 's', 0, -1], ['e', 'w', 1, 0], ['s', 'n', 0, 1], ['w', 'e', -1, 0]]) {
    for (let x = -6; x <= 6; x++) {
      for (let y = -6; y <= 6; y++) {
        const to = { x, y };
        const path = turns(from, to, dir);
        assert.deepEqual(path, turns(to, from, back).reverse());
        if (x === from.x + dx && y === from.y + dy) {
          assert.deepEqual(path, []);
          continue;
        }
        assert.deepEqual(path[0], [from.x + dx / 2, from.y + dy / 2]);
        assert.deepEqual(path.at(-1), [x - dx / 2, y - dy / 2]);
        for (let i = 1; i < path.length; i++) {
          const [a, b] = path[i - 1];
          const [u, v] = path[i];
          assert.ok((a === u && !Number.isInteger(a)) || (b === v && !Number.isInteger(b)));
        }
      }
    }
  }
});

test('map styles share the same places, routes, marks and view', (t) => {
  const atlas = street(5, { 5: '' });
  const here = atlas.rooms.get(3);
  const shop = atlas.rooms.get(2);
  shop.name = 'The Old Shop';
  shop.note = 'Bread';
  shop.terrain = { type: 'inside', outdoors: false };
  here.terrain = { type: 'forest', outdoors: true };
  atlas.rooms.get(1).terrain = { type: 'river', outdoors: true };
  atlas.rooms.get(4).name = 'The Old Inn';
  atlas.rooms.get(4).danger = true;
  const { view, ink } = drawing(t);
  view.show(atlas, here);
  view.pan(10, -5);
  view.zoom(1.6);
  const state = () => [view.part, view.level, view.x, view.y, view.scale, view.following, JSON.stringify(atlas)];
  const before = state();
  const uses = () => ink.filter((n) => n.href).map((n) => n.href);
  const links = () => ink.filter((n) => n.class === 'link').map((n) => n.d);
  const lines = links();
  assert.equal(lines.length, 4);
  assert.deepEqual(uses(), ['#mark-shop']);
  assert.equal(view.container.dataset.scene, 'forest');
  for (const style of ['relief', 'plain', 'illustrated']) {
    view.setStyle(style);
    assert.deepEqual(state(), before);
    assert.deepEqual(links(), lines);
    assert.ok(ink.some((n) => n.class === 'note-mark'));
    assert.ok(ink.some((n) => n.class === 'danger-mark'));
    assert.ok(ink.some((n) => n.textContent?.includes('Forest · Outdoors')));
    assert.equal(ink.some((n) => n.fill === 'url(#tile-river)'), style === 'illustrated');
    if (style === 'relief') assert.deepEqual(uses(), ['#model-river', '#model-shop']);
    else assert.deepEqual(uses(), style === 'plain' ? [] : ['#mark-shop']);
  }
});

test('every registered style preserves the centre and the meaning of the map', (t) => {
  const { view, ink, room } = drawing(t);
  const atlas = street(5);
  const here = atlas.rooms.get(3);
  Object.assign(here, { danger: true, note: 'Trap', name: 'Old Inn' });
  here.exits.e = { to: 4, closed: true, door: 'gate' };
  here.exits.d = {};
  const stored = JSON.stringify(atlas);
  view.show(atlas, here);
  view.pan(10, -5);
  view.zoom(1.13);
  const focus = () => view.plane.cell((180 - view.x) / view.scale, (120 - view.y) / view.scale);
  const start = focus();
  assert.equal(new Set(mapStyles.map(s => s.id)).size, mapStyles.length);
  assert.equal(mapStyle(null, '0').id, 'plain');
  assert.equal(mapStyle('relief', '0').id, 'relief');
  for (const id of ['__proto__', 'constructor', 'unknown', '', null]) {
    assert.equal(mapStyle(id).id, 'illustrated');
  }
  for (const { id, plane } of mapStyles) {
    view.setStyle(id);
    assert.equal(view.plane, plane);
    assert.ok(Math.hypot(focus().x - start.x, focus().y - start.y) < 1e-8, id);
    assert.equal(view.following, false);
    assert.equal(JSON.stringify(atlas), stored);
    assert.deepEqual(ink.filter(n => n.dataset.num).map(n => n.dataset.num), ['1', '2', '3', '4', '5']);
    assert.equal(ink.filter(n => n.class === 'link').length, 4);
    assert.equal(ink.filter(n => n.class === 'door closed').length, 1);
    const marks = room(3).children;
    for (const name of ['target', 'box', 'danger-mark', 'note-mark', 'updown']) {
      assert.equal(marks.filter(n => n.class === name).length, 1, id + ' ' + name);
    }
    assert.ok(!marks.some(n => n.href || n.class === 'location'), id + ' covered the warning');
  }
});

test('ending or refreshing a visit revokes its walk, model and equipment together', t => {
  const { visit, map, atlas, sheet, scene, walker, lines, send, identify, arrive, dress } = visiting(t);
  const death = 'Char.Died {"num":1}';
  for (const end of [death, death, 'Char.Died {', 'Char.Died {"num":null}', 'Char.Name {',
    'Char.Name {"name":"Era"}', 'Char.Name {"name":"Sal"}', null]) {
    identify();
    arrive();
    dress();
    assert.ok(visit.walk(3));
    assert.ok(walker.active);
    visit.toggleExpanded();
    visit.toggleRoom();
    const plan = JSON.parse(scene.sceneKey);
    assert.equal(plan.appearance.gear.head, 'helmet');
    assert.equal(plan.sky.weather, 'rain');
    if (end) send(end);
    else visit.identify('', atlas);
    const count = lines.length;
    visit.toggleRoom();
    assert.equal(visit.walk(3), false);
    assert.equal(visit.expanded || visit.inRoom || visit.canInspect || walker.active, false);
    assert.deepEqual([visit.here, map.here, map.sky, scene.sceneKey, sheet.report], Array(5).fill(null));
    assert.ok(atlas.rooms.get(1).danger, 'the map keeps the mark');
    if (!visit.active) {
      arrive();
      dress();
      assert.equal(visit.here, null);
      assert.equal(sheet.report, null);
    }
    assert.equal(lines.length, count);
  }
});

test('losing sight clears the scene but the player can still inspect their outfit', t => {
  const { visit, map, sheet, scene, walker, send, identify, arrive, dress } = visiting(t);
  identify();
  for (const report of ['{', 'null', '{"num":null}', '{"num":null,"name":"Maze","exits":{}}',
    '{"num":1}', '{"num":1,"name":"Field","exits":[]}', '{"name":"Field","num":1}',
    '{"num":-1,"name":"Field","exits":{}}', '{"num":1e7,"name":"Field","exits":{}}']) {
    arrive();
    assert.ok(visit.walk(2));
    visit.toggleRoom();
    visit.toggleExpanded();
    send('Room.Info ' + report);
    assert.equal(visit.expanded, true);
    assert.equal(visit.inRoom || visit.canInspect || walker.active || visit.walk(2), false);
    assert.deepEqual([visit.here, map.here, map.sky, scene.sceneKey], Array(4).fill(null));
    dress();
    assert.equal(sheet.report.gear.head, 'helmet');
    visit.toggleExpanded();
  }
  arrive();
  visit.toggleRoom();
  visit.toggleMap();
  visit.toggleRoom();
  assert.equal(visit.shown || visit.inRoom || visit.walk(2), false);
  assert.equal(scene.sceneKey, null);
  assert.equal(sheet.report.gear.head, 'helmet');
  visit.toggleMap();
  scene.context = null;
  visit.toggleRoom();
  assert.ok(visit.shown && !visit.canInspect && !visit.inRoom);
  assert.ok(visit.walk(2));
});

test('only the current outdoor room has live weather and a change takes no step', (t) => {
  const { view } = drawing(t);
  const atlas = street(3, {}, { 2: { u: { to: 4 } } });
  const here = atlas.rooms.get(2);
  atlas.enter({ num: 4, name: 'Upstairs', exits: { d: { to: 2 } } }, 2);
  const forecast = { light: 'dusk', weather: 'snow', other: 42 };
  assert.equal(readSky(forecast, null), null);
  assert.equal(readSky(forecast, { type: 'city', outdoors: false }), null);
  here.terrain = { type: 'field', outdoors: true };
  for (const bad of [null, {}, 1, { weather: 'rain' }, { ...forecast, light: 'custom' }, { ...forecast, weather: ['snow'] }]) {
    assert.equal(readSky(bad, here.terrain), null);
  }
  const saved = JSON.stringify(atlas);
  view.show(atlas, here, forecast);
  assert.deepEqual(view.sky, { light: 'dusk', weather: 'snow' });
  assert.equal(describeSky(view.sky), 'Dusk · Snow');
  view.pan(31, -8);
  const [x, y] = [view.x, view.y];
  for (const light of ['dawn', 'day', 'dusk', 'night']) {
    for (const weather of ['clear', 'cloudy', 'rain', 'snow', 'storm', 'blizzard']) {
      view.show(atlas, here, { light, weather });
      assert.equal(view.container.dataset.weather, weather);
      assert.equal(view.container.dataset.light, light);
      assert.deepEqual([view.x, view.y, view.following], [x, y, false]);
    }
  }
  view.changeLevel(1);
  assert.equal(view.container.dataset.weather, undefined);
  view.follow();
  assert.equal(view.container.dataset.weather, 'blizzard');
  view.show(atlas, null, forecast);
  assert.equal(view.sky, null);
  assert.equal(view.container.dataset.light, undefined);
  view.show(atlas, here, forecast);
  view.show(atlas, atlas.rooms.get(1));
  assert.equal(view.sky, null);
  assert.equal(view.container.dataset.weather, undefined);
  assert.equal(JSON.stringify(atlas), saved);
});

test('a miniature uses just this room and its visible thresholds', () => {
  const sky = { light: 'dusk', weather: 'rain' };
  const room = {
    num: 25, name: 'Fountain Square', note: 'private', ways: [{ line: 'recall' }],
    terrain: { type: 'city', outdoors: true },
    exits: { n: { door: 'gate', to: 29 }, s: { to: 31 }, w: { closed: true }, u: {}, d: { closed: true } },
  };
  assert.deepEqual(roomPlan(room, sky), {
    seed: 25, land: 'city', feature: 'fountain', sky,
    exits: ['open', null, 'path', 'closed', 'path', 'closed'],
  });
  assert.equal(roomPlan(null, sky), null);
  assert.equal(roomPlan({ ...room, num: null }, sky), null);
});

test('the nearer face wins in either order and turns reveal what was behind it', () => {
  for (const order of [[1, -1], [-1, 1]]) {
    const mesh = new Mesh();
    for (const z of order) mesh.box(0, 0, z, 2, 2, 0.1, z === 1 ? -0xff0000 : -0x0000ff);
    const light = { azimuth: 0, elevation: 1, ambient: [0, 0, 0], key: [0, 0, 0] };
    const model = new Model(mesh, light, { target: [0, 1, 0], span: 4 });
    const pixels = frame(101);
    const centre = 4 * (50 * 101 + 50);
    for (const [yaw, colour] of [[0, [255, 0, 0]], [Math.PI, [0, 0, 255]], [0, [255, 0, 0]]]) {
      model.draw(pixels, { yaw, tilt: 0, zoom: 1 });
      assert.deepEqual([...pixels.data.slice(centre, centre + 4)], [...colour, 255]);
    }
    model.draw(pixels, { yaw: Math.PI / 2, tilt: 0, zoom: 1 });
    assert.deepEqual([...pixels.data.slice(centre, centre + 4)], [0, 0, 0, 0], 'no old face left behind');
  }
});

test('nested motion carries a lamp around its pivot and always returns to rest', () => {
  const mesh = new Mesh();
  const quarter = Math.PI / 2;
  mesh.at(5, 0, 0, quarter, () => {
    mesh.joint([0, 1, 0], t => ({ roll: t * quarter }), () => {
      mesh.at(1, 1, 0, 0, () => {
        mesh.joint([0, 0, 0], t => ({ pitch: t * quarter }), () => {
          mesh.light(0, 1, 0, 1, [1, 1, 1]);
          mesh.triangle([0, 1, 0], [1, 0, 0], [0, 0, 1], 0xffff00);
        });
      });
    });
  });
  mesh.light(8, 8, 8, 1, [1, 1, 1]);
  const [moving, fixed] = mesh.lights;
  const check = expected => {
    assert.ok(expected.every((n, i) => Math.abs(moving.at[i] - n) < 1e-10));
    assert.deepEqual(mesh.faces[0].a, moving.at);
    assert.deepEqual(fixed.at, [8, 8, 8]);
  };
  check([5, 2, 1]);
  for (const t of [1, 0, 1, 9.8, 1000, 1, null]) {
    mesh.pose(t);
    if (t === 1) check([4, 2, 0]);
    if (!t) check([5, 2, 1]);
  }
});

test('motion updates occlusion and light without rebuilding or leaving old frames', () => {
  const mesh = new Mesh();
  mesh.box(0, 0, 0, 2, 2, 0.1, 0xffffff);
  mesh.joint([0, 1, 0], t => ({ x: t * 2 }), () => {
    mesh.light(0, 1, 1, 1.8, [1, 0, 0]);
    mesh.box(0, 0, 1, 0.3, 2, 0.1, -0x0000ff);
  });
  const lamp = { azimuth: 0, elevation: 1, ambient: [0.1, 0.1, 0.1], key: [0, 0, 0] };
  const model = new Model(mesh, lamp, { target: [0, 1, 0], span: 5 });
  const pixels = frame(101);
  const draw = t => {
    model.draw(pixels, { yaw: 0, tilt: 0, zoom: 1 }, t);
    return pixels.data.slice();
  };
  const first = draw(null), moved = draw(1);
  const centre = 4 * (50 * 101 + 50);
  assert.deepEqual([...first.slice(centre, centre + 3)], [0, 0, 255]);
  assert.ok(moved[centre + 2] < 100);
  assert.ok(first.some((n, i) => i % 4 === 0 && n > moved[i]));
  assert.deepEqual(draw(0), first);
  assert.deepEqual(draw(1), moved);
  assert.deepEqual(draw(null), first);
});

test('the idle traveler keeps boots planted while glancing and blinking', () => {
  const mesh = new Mesh();
  traveler(mesh, 0, appearance({ 8: 'leather boots' }), true);
  // Only the eyes emit light in this outfit. The leather is above the plinth.
  const shoes = () => mesh.faces.map(face => face.a).filter(([, y]) => y > 0.19 && y < 0.43);
  const rest = shoes().map(p => [...p]);
  assert.ok(rest.length);
  const light = t => {
    mesh.pose(t);
    assert.deepEqual(shoes(), rest);
    const eyes = mesh.faces.filter(face => face.paint < 0).map(face => face.a);
    const y = eyes.map(p => p[1]);
    return { x: eyes.reduce((sum, p) => sum + p[0], 0) / eyes.length, height: Math.max(...y) - Math.min(...y) };
  };
  assert.ok(Math.abs(light(3).x - light(9).x) > 0.1);
  assert.ok(light(1.5).height < light(1.75).height / 4);
  const blind = new Mesh();
  traveler(blind, 0, appearance({}, ['BLIND']));
  blind.pose(1.75);
  assert.ok(blind.faces.every(face => face.paint >= 0));
});

test('each effect moves in the room and on the sheet without changing the still pose', () => {
  const outfit = appearance({ 6: 'a hat', 16: 'a spear' }, [
    'HASTE', 'FLYING', 'SANCTUARY', 'FIRESHIELD', 'COLDSHIELD', 'POISON', 'CURSE', 'INVISIBLE', 'REGENERATION',
  ], ['armor', 'unknown']);
  for (const grand of [false, true]) {
    const mesh = new Mesh();
    traveler(mesh, 0, outfit, grand);
    for (const { id, colour } of effectLayers(outfit)) {
      const points = () => mesh.faces.filter(f => f.paint === -colour).map(f => f.a);
      mesh.pose(0.125);
      const first = points().map(p => [...p]);
      mesh.pose(1.625);
      assert.notDeepEqual(points(), first, id);
      mesh.pose(12.125);
      assert.deepEqual(points(), first, id);
    }
  }
  const model = portrait(outfit);
  const pixels = frame(191, 131);
  const camera = { yaw: 1.04, tilt: 0.96, zoom: 1 };
  model.draw(pixels, camera);
  const still = pixels.data.slice();
  for (const t of [0.75, 1.125, 3.5, 4.75, 9]) {
    model.draw(pixels, camera, t);
    assertFramed(pixels, 'moving at ' + t);
    assert.notDeepEqual(pixels.data, still);
  }
  model.draw(pixels, camera);
  assert.deepEqual(pixels.data, still);
});

test('the scenery moves independently of the figure and returns to a still without drift', () => {
  const exits = ['open', 'closed', 'path', 'path', 'path', 'path'];
  for (const [land, feature] of [
    ['city', 'fountain'], ['water'], ['forest'], ['inside', 'inn'],
    ['sky', 'portal'], ['cave'], ['desert'], ['underwater'],
  ]) {
    const model = buildRoom({ seed: 3005, land, feature, exits });
    const pixels = frame(193, 149);
    const paint = seconds => {
      model.draw(pixels, camera, seconds);
      assertFramed(pixels, land);
      return pixels.data.slice();
    };
    const still = paint();
    const first = paint(0.31);
    const before = model.faces.map(face => face.a.slice());
    assert.ok(paint(1.37).some((n, i) => n !== first[i]), land);
    // Keep a moving character, its aura or a change of light from passing
    // this check by itself. A vertex in the scenery has to move too.
    assert.ok(model.faces.some(({ a }, i) => Math.hypot(a[0], a[2]) > 2 &&
      a.some((n, k) => Math.abs(n - before[i][k]) > 0.001)), land);
    assert.deepEqual(paint(0.31), first, land);
    assert.deepEqual(paint(), still, land);
    assert.equal(model.faces.length, before.length);
  }
});

test('the busiest landmarks leave space for fully equipped figures and active effects', () => {
  const gear = Object.fromEntries(slots.map((_, slot) => [slot, 'gold']));
  Object.assign(gear, { 6: 'a crown', 16: 'an axe', 17: 'an axe' });
  const look = appearance(gear, ['HASTE', 'FLYING', 'SANCTUARY', 'POISON']);
  for (const feature of ['fountain', 'portal']) {
    const model = buildRoom({ seed: 26, land: 'ruins', feature, exits: Array(6).fill('closed'), appearance: look });
    assert.ok(model.faces.length < 12000, feature);
  }
});

test('hills cannot bury a closed hatch beneath the moving scenery', () => {
  const view = { yaw: 0, tilt: Math.PI / 2, zoom: 1 };
  const pixels = frame(231);
  for (const land of ['hills', 'mountain']) {
    const model = buildRoom({ seed: 3005, land, exits: ['open', 'closed', 'path', 'path', 'closed', 'closed'] });
    model.draw(pixels, view, 0.6);
    const scale = model.framing.scale(pixels.width, pixels.height, view.tilt);
    const pixel = n => Math.round((pixels.width - 1) / 2 + scale * n);
    const paint = (x, z) => model.faces[model.visible[pixel(z) * pixels.width + pixel(x)]].paint;
    // In a view from above, the whole lid should show the same closed
    // marker as the bar across the stairs, even on the uphill side.
    for (const x of [-1.61, -1.3, -0.99]) for (const z of [1.01, 1.41, 1.8])
      assert.equal(paint(x, z), paint(1.38, -2.1), land);
  }
});

test('the device, the player and the visible dialog govern both animated views', t => {
  const page = new EventTarget(), document = new EventTarget();
  const reduced = Object.assign(new EventTarget(), { matches: false });
  const button = Object.assign(new EventTarget(), { setAttribute() {}, querySelector: () => button });
  const toggle = new EventTarget();
  const storage = { getItem: () => '1', setItem(key, value) { this[key] = value; } };
  let modal = null, intersect, dialogChanged;
  const dialog = { contains: canvas => canvas === 'hero' };
  Object.assign(document, {
    documentElement: { toggleAttribute(name, on) { this[name] = on; } },
    getElementById: id => id === 'animations' ? toggle : {},
    querySelectorAll: selector => selector === 'dialog' ? [dialog] : [button],
    querySelector: () => modal,
  });
  browser(t, {
    document, matchMedia: () => reduced,
    addEventListener: page.addEventListener.bind(page),
    MutationObserver: class { constructor(f) { dialogChanged = f; } observe() {} },
    IntersectionObserver: class { constructor(f) { intersect = f; } observe() {} },
  });
  const views = ['room', 'hero'].map(canvas => ({
    canvas, motion: { set(state) { this.state = state; } },
  }));
  const check = (visible, enabled) => {
    for (const { canvas, motion } of views) {
      assert.deepEqual(motion.state, { visible: visible.includes(canvas), enabled });
    }
    assert.equal(document.documentElement['data-still'], !enabled);
    assert.equal(toggle.checked, enabled);
  };
  const step = motionSettings(storage, ...views);
  const moves = [];
  const piece = {
    animate(frames) {
      const move = { frames, cancel() { this.cancelled = true; this.oncancel(); } };
      moves.push(move);
      return move;
    },
  };
  const path = {
    animate() { assert.fail('the road must never move'); },
    getClientRects: () => [{}],
    getTotalLength: () => 40,
    getPointAtLength: d => ({ x: d, y: d * (40 - d) / 100 }),
  };
  const arrive = reverse => step({
    querySelectorAll(selector) {
      assert.equal(selector, '.location, .miniature');
      return [piece];
    },
  }, { path, reverse });
  check([], true);
  intersect(views.map(view => ({ target: view.canvas, isIntersecting: true })));
  arrive(false);
  assert.deepEqual([0, 4, 8].map(i => moves[0].frames[i].transform),
    ['translate(-40px, 0px)', 'translate(-20px, 1px)', 'translate(0px, 0px)']);
  arrive(true);
  assert.ok(moves[0].cancelled);
  assert.equal(moves[1].frames[0].transform, 'translate(40px, 0px)');
  modal = dialog;
  dialogChanged();
  assert.ok(moves[1].cancelled);
  arrive(false);
  assert.equal(moves.length, 2);
  check(['hero'], true);
  button.dispatchEvent(new Event('click'));
  check(['hero'], false);
  assert.equal(storage['tw.animations'], '0');
  reduced.matches = true;
  reduced.dispatchEvent(new Event('change'));
  assert.ok(toggle.disabled && button.hidden);
  modal = null;
  dialogChanged();
  intersect([{ target: 'hero', isIntersecting: false }]);
  check(['room'], false);
  reduced.matches = false;
  reduced.dispatchEvent(new Event('change'));
  check(['room'], false);
  arrive(false);
  assert.equal(moves.length, 2);
  toggle.checked = true;
  toggle.dispatchEvent(new Event('change'));
  check(['room'], true);
  arrive(false);
  page.dispatchEvent(new Event('pagehide'));
  assert.ok(moves[2].cancelled);
  arrive(false);
  assert.equal(moves.length, 3);
  check([], true);
  document.hidden = true;
  page.dispatchEvent(new Event('pageshow'));
  check([], true);
  document.hidden = false;
  document.dispatchEvent(new Event('visibilitychange'));
  check(['room'], true);
});

test('arrivals follow the actual open road in both directions in every style', t => {
  const steps = [];
  const { view, room, ink } = drawing(t, {
    onStep: (to, { path, reverse }) => {
      assert.equal(room(view.here.num), to);
      assert.ok(ink.includes(path));
      assert.ok(to.children.some(p => p.class === 'location'));
      steps.push({ reverse, curve: path.d.includes('C') });
    },
  });
  for (const style of mapStyles) {
    const atlas = street(3);
    const show = n => view.show(atlas, atlas.rooms.get(n));
    const curve = style.id === 'tabletop';
    view.setStyle(style.id);
    show(1);
    show(2);
    show(2);
    show(1);
    assert.deepEqual(steps.splice(0), [{ reverse: false, curve }, { reverse: true, curve }]);
    // Jumping, looking around and entering blocked or dangerous rooms
    // must not suggest a route the game has never confirmed.
    show(3);
    view.locate(atlas.rooms.get(2));
    show(2);
    atlas.rooms.get(1).exits.e.closed = true;
    show(1);
    show(2);
    atlas.rooms.get(3).danger = true;
    show(3);
    show(2);
    assert.deepEqual(steps, []);
    delete atlas.rooms.get(1).exits.e;
    show(1);
    show(2);
    assert.deepEqual(steps.splice(0), [{ reverse: false, curve }], 'one-way road');
    view.container.inert = true;
    show(1);
    view.container.inert = false;
    assert.deepEqual(steps, []);
  }
});

// A zoom of one should leave a transparent margin on every side, even
// after turning a long weapon or a corner of the floor towards the camera.
function assertFramed({ width, height, data }, label) {
  const clear = index => data[4 * index + 3] === 0;
  for (let x = 0; x < width; x++) assert.ok(clear(x) && clear((height - 1) * width + x), label);
  for (let y = 0; y < height; y++) assert.ok(clear(y * width) && clear((y + 1) * width - 1), label);
}

test('each landscape builds a bounded solid and daylight changes the same scene', () => {
  const exits = { n: {}, e: { door: 'gate', closed: true }, w: {}, s: {}, u: {}, d: {} };
  const day = { light: 'day', weather: 'clear' };
  const render = (plan, view) => {
    const model = buildRoom(plan);
    assert.ok(model.faces.length < 12000);
    const pixels = frame();
    model.draw(pixels, view);
    const visible = pixels.data.filter((a, i) => i % 4 === 3 && a);
    assert.ok(visible.length > 1500 && visible.length < 8100, plan.land);
    const wide = frame(181, 95);
    model.draw(wide, view);
    const count = wide.data.filter((a, i) => i % 4 === 3 && a).length;
    assert.ok(count > visible.length * 1.15, plan.land + ' uses the space beside the room');
    for (const tilt of [0.12, camera.tilt, 1, Math.PI / 2]) {
      model.draw(wide, { ...view, tilt });
      assertFramed(wide, plan.land + ' fits at ' + tilt);
    }
    return pixels.data;
  };
  const lands = ['inside', 'city', 'field', 'forest', 'hills', 'mountain', 'water', 'river', 'air', 'underwater',
    'desert', 'sky', 'cave', 'ruins', 'plain'];
  const plans = lands.map((land, i) => roomPlan({
    num: i, exits, name: ['The Inn', 'The Market', 'A Gate', 'A Temple', 'A Fountain', 'A Portal'][i] ?? land,
    terrain: i < 12 ? { type: land, outdoors: i !== 0 } : null,
  }, day));
  assert.deepEqual(plans.map(plan => plan.land), lands);
  for (const plan of plans) render(plan, camera);
  const plan = plans[4];
  const initial = render(plan, camera);
  assert.notDeepEqual(render({ ...plan, sky: { ...day, light: 'night' } }, camera), initial);
  assert.notDeepEqual(render({ ...plan, sky: { ...day, weather: 'snow' } }, camera), initial);
  assert.notDeepEqual(render({ ...plan, seed: 3001 }, camera), initial);
  assert.notDeepEqual(render(plan, { ...camera, yaw: -1 }), initial);
  assert.deepEqual(render(plan, camera), initial);
});

test('motion draws a still on request and does not count suspended time', () => {
  const clock = new MotionClock();
  const frames = [];
  const motion = new Motion(seconds => { frames.push(seconds); return true; }, clock);
  const set = (visible, enabled) => motion.set({ visible, enabled });
  motion.redraw();
  assert.equal(clock.job, null);
  motion.show();
  clock.fire('Frame');
  assert.equal(clock.job, null);
  set(true, true);
  clock.fire('Frame');
  clock.now += 20;
  set(false, true);
  motion.show();
  motion.redraw();
  assert.equal(clock.job, null);
  clock.now += 5000;
  set(true, true);
  clock.fire('Frame');
  clock.now += 10;
  set(true, false);
  clock.fire('Frame');
  set(true, false);
  assert.equal(clock.job, null);
  clock.now += 8000;
  motion.redraw();
  clock.fire('Frame');
  set(true, true);
  clock.fire('Frame');
  motion.clear();
  motion.show();
  clock.fire('Frame');
  assert.deepEqual(frames, [null, 0, 0.02, null, null, 0.03, 0]);
});

test('software paint costs limit motion while camera input skips the wait', () => {
  const clock = new MotionClock();
  const frames = [];
  let cost = 4;
  const motion = new Motion(seconds => { frames.push(seconds); clock.now += cost; return cost > 0; }, clock);
  motion.set({ visible: true, enabled: true });
  motion.show();
  const first = clock.job;
  motion.show();
  motion.redraw();
  assert.equal(clock.job, first);
  clock.fire('Frame');
  assert.ok(clock.job.due >= 1000 / 24 && clock.job.due < 43);
  clock.fire('Timer');
  const second = clock.now;
  cost = 30;
  clock.fire('Frame');
  assert.ok(clock.job.due - second >= 3 * cost);
  motion.redraw();
  clock.late();
  clock.fire('Frame');
  motion.show();
  cost = 0;
  clock.fire('Frame');
  assert.equal(clock.job, null);
  assert.deepEqual(frames, [0, second / 1000, (second + 30) / 1000, (second + 60) / 1000]);
});

test('a stale paint cannot rearm a cleared or replaced scene', () => {
  const clock = new MotionClock();
  const frames = [];
  const motion = new Motion(seconds => {
    frames.push(seconds);
    if (frames.length === 1) motion.show();
    else if (frames.length === 2) motion.set({ visible: true, enabled: false });
    else motion.clear();
    return true;
  }, clock);
  motion.set({ visible: true, enabled: true });
  motion.show();
  motion.clear();
  motion.show();
  clock.late();
  assert.deepEqual(frames, []);
  clock.fire('Frame');
  clock.now += 50;
  clock.fire('Frame');
  clock.fire('Frame');
  clock.late();
  motion.redraw();
  assert.equal(clock.job, null);
  assert.deepEqual(frames, [0, 0.05, null]);
});

test('a moving camera limits pixels and closing a miniature cancels a pending frame', (t) => {
  for (const w of [120, 375, 1220, 8000]) for (const h of [90, 768, 2160]) for (const moving of [true, false]) {
    const { width, height } = resolution(w, h, 3, moving);
    assert.ok(width * height <= (moving ? 180000 : 1350000));
    assert.ok(width <= 2560 && height <= 2560);
  }
  const clock = frames(t);
  const { canvas, flush } = clock;
  let builds = 0, draws = 0;
  const view = new Miniature(canvas, camera);
  const build = () => { builds++; return { draw() { draws++; } }; };
  view.show({ seed: 1 }, build);
  view.show({ seed: 1 }, build);
  flush();
  view.show({ seed: 1 }, build);
  assert.equal(clock.pending, null);
  const key = key => canvas.dispatchEvent(Object.assign(new Event('keydown'), { key }));
  key('ArrowRight');
  key('+');
  flush();
  assert.ok(view.camera.yaw > camera.yaw && view.camera.zoom > 1);
  assert.equal(builds, 1);
  key('Home');
  assert.deepEqual(view.camera, camera);
  view.show({ seed: 2 }, build);
  view.clear();
  assert.equal(clock.pending, null);
  assert.equal(view.model, null);
  assert.equal(canvas.width, 0);
  assert.deepEqual([builds, draws], [1, 2]);
});

test('an appearance replaces all gear and spells or clears the previous report', () => {
  const reports = [];
  const page = new Panels({
    playing() {},
    appearance: data => reports.push(readAppearance(data)),
  });
  const gear = { 6: '$CyA dwarven mining helmet$CN', 16: null, 17: 'A\nbook', 18: 'An arrow' };
  const send = (equipment, states = [], effects = [], more = false) => {
    page.receive('GCHAR.APPEARANCE ' + JSON.stringify({ equipment, states, effects, more }));
  };
  send(gear, ['HASTE', 'FIRESHIELD', 'DETECT-INVISIBLE'], ['HASTE', 'fire shield', 'armor'], true);
  assert.deepEqual(reports[0].gear, {
    head: 'A dwarven mining helmet', weapon: null, held: 'A book', loaded: 'An arrow',
  });
  assert.deepEqual(effectNames(reports[0]), ['Haste', 'Fire shield', 'Detect invisible', 'Armor']);
  assert.ok(reports[0].more);
  send({});
  assert.deepEqual(reports[1], { gear: {}, effects: [], more: false });
  send(null);
  assert.equal(reports[2].gear, null, 'the entire list can be unavailable');
  page.receive('GChar.Appearance {');
  assert.equal(reports[3], null);
});

test('each of the nineteen equipment slots has one label and only a bounded name', () => {
  const item = 'É'.repeat(48) + '...';
  const all = { states: [], effects: [], more: false,
    equipment: Object.fromEntries(Array.from({ length: 19 }, (_, i) => [i, item])) };
  const report = readAppearance(all);
  assert.equal(Object.keys(report.gear).length, 19);
  assert.deepEqual(Object.keys(report.gear), slots.map(([key]) => key));
  const labels = slots.map(([, title]) => title);
  assert.equal(new Set(labels).size, 19);
  assert.deepEqual(labels.slice(3, 5), ['Neck [3]', 'Neck [4]']);
  assert.equal(report.gear.head, item);
  assert.equal(report.gear.weapon, item);
  for (const equipment of [false, [], { 0: 0 }, { '-1': item }, { 19: null }, { '06': item }, { 2: item + 'a' }]) {
    assert.equal(readAppearance({ ...all, equipment }), null);
  }
  for (const bad of [null, {}, { ...all, states: [4] }, { ...all, effects: item }, { ...all, more: 1 }]) {
    assert.equal(readAppearance(bad), null);
  }
});

const appearance = (equipment = {}, states = [], effects = []) =>
  readAppearance({ equipment, states, effects, more: false });

test('one visible effect keeps each reported source and rejects malformed reports', () => {
  const fire = { kind: 'spell', name: 'fireshield' };
  const report = appearance({}, ['FIRESHIELD', 'TRUESIGHT'], [
    fire, fire, { kind: 'skill', name: 'Fire Shield' }, 'true sight',
    { kind: 'spell', name: 'detect poison' }, { kind: 'skill', name: '$Cyblind fighting$CN' },
  ]);
  assert.deepEqual(report.effects, [
    { name: 'Fire shield', sources: ['condition', 'spell', 'skill'] },
    { name: 'True sight', sources: ['condition', 'effect'] },
    { name: 'Detect poison', sources: ['spell'] },
    { name: 'Blind fighting', sources: ['skill'] },
  ]);
  assert.deepEqual(effectLayers(report).map(layer => layer.id), ['fire', 'spark']);
  assert.match(effectCue(report), /^#[a-f0-9]{6}$/);
  assert.equal(effectCue(null), null);
  assert.equal(effectCue(appearance({}, ['FOLLOW'])), null);
  for (const bad of [false, null, {}, [], { kind: 'spell' }, { ...fire, name: null },
    { ...fire, kind: 'item' }, { ...fire, name: 'a'.repeat(52) }, { ...fire, name: '$Cy' }]) {
    assert.equal(appearance({}, [], [fire, bad]), null);
  }
  assert.equal(appearance({}, [], Array(1025).fill(fire)), null);
  for (const [flag, name] of [
    ['BLIND', 'blindness'], ['DETECT-INVISIBLE', 'detect invisibility'], ['INVISIBLE', 'invisibility'],
    ['FLYING', 'fly'], ['REGENERATION', 'regenerate'], ['POISONGAS-BREATH', 'poison gas breath'],
  ]) {
    const spell = { kind: 'spell', name };
    const both = appearance({}, [flag], [spell]);
    assert.deepEqual(both.effects.map(entry => entry.sources), [['condition', 'spell']], name);
    assert.deepEqual(effectChanges(both, appearance({}, [], [spell])), { began: [], ended: [] });
  }
  // The blindfold needs the condition even when the spell is still listed.
  const blindness = [{ kind: 'spell', name: 'blindness' }];
  assert.deepEqual(effectLayers(appearance({}, [], blindness)).map(layer => layer.id), ['spark']);
  assert.deepEqual(effectLayers(appearance({}, ['BLIND'], blindness)).map(layer => layer.id), ['blind']);
});

test('only known changes to active effects can be announced', () => {
  const empty = appearance();
  const spell = { kind: 'spell', name: 'haste' };
  const both = appearance({}, ['HASTE'], [spell]);
  const last = appearance({}, [], [spell]);
  const partial = { ...empty, more: true };
  const same = { began: [], ended: [] };
  for (const [before, after] of [[null, both], [both, last], [both, both], [last, null],
    [last, partial], [partial, last]]) {
    assert.deepEqual(effectChanges(before, after), same);
  }
  assert.deepEqual(effectChanges(empty, both), { began: ['Haste'], ended: [] });
  assert.deepEqual(effectChanges(last, empty), { began: [], ended: ['Haste'] });
  const poison = { ...appearance({}, ['POISON']), more: true };
  assert.deepEqual(effectChanges(last, poison), { began: ['Poison'], ended: [] });
  assert.deepEqual(effectChanges(poison, last), { began: [], ended: ['Poison'] });
});

test('the open character sheet names sources and announces confirmed changes once', t => {
  // No canvas support. A player can still read the entire report.
  const elements = new Map();
  const node = () => Object.assign(new EventTarget(), {
    classList: new Set(), style: { setProperty() {} }, getContext() { return null; },
    replaceChildren(...children) { this.children = children; },
    append(...children) { this.children = children; },
    showModal() { this.open = true; },
    close() { this.open = false; this.dispatchEvent(new Event('close')); },
  });
  const get = id => {
    if (!elements.has(id)) elements.set(id, node());
    return elements.get(id);
  };
  browser(t, {
    document: { getElementById: get, createElement: node },
    ResizeObserver: class { observe() {} }, cancelAnimationFrame() {},
  });
  const sheet = new CharacterSheet();
  const announce = () => get('effects-change').textContent;
  const empty = { equipment: {}, states: [], effects: [], more: false };
  const named = { ...empty, effects: [{ name: 'haste', kind: 'spell' }, { name: 'dodge', kind: 'skill' }] };
  sheet.identify('Mai');
  sheet.update({ ...named, states: ['HASTE'] });
  get('who').dispatchEvent(new Event('click'));
  assert.equal(announce(), '');
  const badges = get('effects').children;
  assert.deepEqual(badges.map(b => b.children.map(c => c.textContent)),
    [['Haste', 'Condition · Spell'], ['Dodge', 'Skill']]);
  const initialGear = get('equipment').children;
  sheet.update(named);
  assert.equal(announce(), '');
  assert.equal(get('equipment').children, initialGear);
  sheet.update({ ...empty, more: true });
  assert.match(announce(), /full list/);
  assert.doesNotMatch(announce(), /ended/);
  sheet.update(named);
  assert.equal(announce(), '');
  sheet.update(empty);
  assert.equal(announce(), 'Haste, Dodge ended.');
  sheet.update(named);
  assert.equal(announce(), 'Haste, Dodge began.');
  const current = get('effects').children;
  sheet.update(named);
  assert.equal(get('effects').children, current);
  sheet.identify('Lin');
  assert.equal(announce(), '');
  assert.equal(sheet.dialog.open, false);
  assert.deepEqual(get('effects').children, []);
});

const picture = (report, yaw = 0.23) => {
  const pixels = frame(107);
  portrait(report).draw(pixels, { yaw, tilt: 0.22, zoom: 1 });
  return pixels.data;
};

test('visible equipment changes the figure and an unidentified slot gives nothing away', () => {
  const bare = picture(appearance());
  assert.deepEqual(picture(appearance(null)), bare);
  assert.deepEqual(picture(appearance({ 6: null, 16: null })), bare);
  const pictures = [bare];
  for (const [slot, name] of [
    [6, 'a dwarven mining helmet'], [6, 'a steel helm'], [6, 'a wizard hat'], [11, 'a shield'],
    [16, 'a staff'], [16, 'a dagger'], [16, 'a sword'], [16, 'a bow'], [16, 'formed claws'],
    [16, 'a hammer'], [16, 'a spear'], [16, 'a wooden stick'], [17, 'a torch'], [17, 'a book'],
    [17, 'a bag'], [17, 'a cup'], [17, 'a dagger'], [17, 'an orb'],
  ]) {
    const next = picture(appearance({ [slot]: name }));
    assert.ok(!pictures.some(previous => previous.every((byte, i) => byte === next[i])), name);
    pictures.push(next);
  }
  const bow = { 16: 'a bow' };
  assert.notDeepEqual(picture(appearance(bow)), picture(appearance({ ...bow, 18: 'an arrow' })));
  assert.deepEqual(picture(appearance({ 16: 'a rainbow sword' })), picture(appearance({ 16: 'a sword' })));
  const shield = picture(appearance({ 11: 'a shield' }));
  for (const item of ['a bag', 'a cup', 'a torch']) {
    assert.notDeepEqual(picture(appearance({ 11: 'a shield', 17: item })), shield);
  }
  const cloak = appearance({ 12: 'a blue cloak' });
  assert.notDeepEqual(picture(cloak, Math.PI), picture(appearance(), Math.PI));
  assert.notDeepEqual(picture(cloak, Math.PI), picture(cloak));
});

test('effects reach the figure and a long list does not multiply the geometry', () => {
  const normal = picture(appearance());
  const states = ['HASTE', 'BLIND', 'SANCTUARY', 'FLYING', 'FIRESHIELD', 'COLDSHIELD', 'POISON', 'CURSE',
    'REGENERATION', 'INVISIBLE'];
  for (const state of states) assert.notDeepEqual(picture(appearance({}, [state])), normal, state);
  const spells = ['armor', 'unknown'];
  for (const name of spells) assert.notDeepEqual(picture(appearance({}, [], [name])), normal, name);
  const equipment = Object.fromEntries(slots.map((_, slot) => [slot, 'gold']));
  Object.assign(equipment, { 6: 'a crown', 16: 'an axe', 17: 'a lantern' });
  const few = portrait(appearance(equipment, states, spells));
  const many = portrait(appearance(equipment, states, Array(400).fill(spells).flat()));
  assert.equal(few.faces.length, many.faces.length);
  assert.ok(few.faces.length < 7000);
  const pixels = frame(191);
  many.draw(pixels, { yaw: 0.23, tilt: 0.22, zoom: 1 });
  assertFramed(pixels, 'fits in the initial view');
});

test('the whole figure fits through a turn with long equipment and effects', () => {
  for (const weapon of ['a spear', 'a staff', 'a longbow']) {
    const model = portrait(appearance({ 6: 'a hat', 16: weapon }, ['HASTE', 'SANCTUARY', 'FLYING']));
    for (const pixels of [frame(191, 131), frame(131, 191)]) {
      for (const tilt of [0.22, 0.42, 0.66, Math.PI / 2]) {
        for (const yaw of [0.23, 5 * Math.PI / 8, Math.PI, -Math.PI / 2]) {
          model.draw(pixels, { yaw, tilt, zoom: 1 });
          assertFramed(pixels, weapon + ' at tilt ' + tilt + ', yaw ' + yaw);
        }
      }
    }
  }
});

test('overlapping effects stay visible in both miniatures regardless of source order', () => {
  const states = ['FIRESHIELD', 'POISON', 'COLDSHIELD'];
  const report = appearance({}, states);
  const same = appearance({}, states.reverse(), [{ name: 'fire shield', kind: 'spell' }, 'poison']);
  assert.equal(effectCue(report), effectCue(same));
  const layers = effectLayers(report);
  assert.deepEqual(layers.map(layer => layer.id), ['venom', 'fire', 'frost']);
  const plan = roomPlan({ num: 25, name: 'Fountain Square', exits: {} }, null);
  const room = look => {
    const pixels = frame(175);
    buildRoom({ ...plan, appearance: look }).draw(pixels, camera);
    return pixels.data;
  };
  for (const draw of [picture, room]) {
    const pixels = draw(report);
    assert.deepEqual(pixels, draw(same));
    const seen = new Set();
    for (let i = 0; i < pixels.length; i += 4) {
      seen.add(pixels[i] << 16 | pixels[i + 1] << 8 | pixels[i + 2]);
    }
    for (const { id, colour } of layers) assert.ok(seen.has(colour), id);
  }
});

test('the miniature in the room wears the current outfit without storing it on the map', () => {
  const atlas = new Atlas();
  const report = appearance({ 6: 'a dwarven mining helmet', 16: 'a sword' }, ['HASTE']);
  const room = atlas.enter({ num: 15, exits: { w: {} }, name: 'Fountain Square', appearance: report }, null);
  const plan = roomPlan(room, null);
  const draw = look => {
    const pixels = frame(175);
    buildRoom({ ...plan, appearance: look }).draw(pixels, camera);
    return pixels.data;
  };
  assert.notDeepEqual(draw(report), draw(appearance()));
  assert.deepEqual(draw(appearance({ 6: null })), draw(null));
  assert.doesNotMatch(JSON.stringify([plan, atlas.toJSON()]), /helmet|HASTE|sword/);
});

test('tabletop bends both axes and keeps compass order and separate targets', () => {
  const at = (x, y) => board.at({ x, y });
  assert.notEqual(at(0, 0)[0], at(0, 1)[0]);
  assert.notEqual(at(0, 0)[1], at(1, 0)[1]);
  for (const origin of [-99990, -10, 99990]) {
    for (let x = origin; x < origin + 20; x++) {
      for (let y = -24; y <= 24; y++) {
        const [u, v] = at(x, y);
        const decoded = board.cell(u, v);
        assert.ok(Math.abs(decoded.x - x) < 1e-8 && Math.abs(decoded.y - y) < 1e-8);
        assert.ok(at(x + 1, y)[0] > u && at(x, y + 1)[1] > v);
        for (let i = -1; i <= 1; i++) for (let j = -1; j <= 1; j++) {
          if (!i && !j) continue;
          const [a, b] = at(x + i, y + j);
          assert.ok(Math.hypot(u - a, v - b) >= 44);
        }
      }
    }
  }
  const far = [[-100000, 0.5], [100000, 0.5]];
  const bounds = { left: -9, right: 12, top: -10, bottom: 10 };
  const path = bendTrail(far, bounds);
  assert.ok(path.length > 10 && path.length < 30);
  assert.deepEqual(bendTrail(far.reverse(), bounds).reverse(), path);
});

test('tabletop preserves a panned view and draws doors and marks on the same roads', (t) => {
  const { view, ink } = drawing(t);
  const atlas = street(40);
  const here = atlas.rooms.get(19);
  here.exits.e = { to: 20, closed: true, door: 'gate' };
  here.exits.d = {};
  here.terrain = { type: 'forest', outdoors: true };
  const next = atlas.rooms.get(20);
  next.danger = true;
  next.note = 'Trap';
  const saved = JSON.stringify(atlas);
  view.show(atlas, here);
  view.pan(31, -42);
  view.zoom(1.3);
  const [x, y, scale] = [view.x, view.y, view.scale];
  view.setStyle('tabletop');
  const [u, v] = board.at(here);
  const [a, b] = board.at(next);
  assert.ok(ink.some(n => n.href === '#traveler' && n.x === String(u - 14) && n.y === String(v - 19)));
  assert.ok(ink.some(n => n.class === 'link' && n.d.startsWith(`M${u} ${v}C`) && n.d.endsWith(` ${a} ${b}`)));
  assert.ok(ink.some(n => n.class === 'door closed' && n.d.startsWith(`M${(u + a) / 2} ${(v + b) / 2 - 5}`)));
  for (const name of ['ground', 'brush', 'updown', 'danger-mark', 'note-mark']) {
    assert.ok(ink.some(n => n.class === name), name);
  }
  assert.ok(!ink.some(n => /NaN|Infinity/.test(n.d)));
  view.setStyle('illustrated');
  assert.ok(Math.abs(view.x - x) < 1e-8 && Math.abs(view.y - y) < 1e-8);
  assert.equal(view.scale, scale);
  assert.equal(view.following, false);
  assert.equal(JSON.stringify(atlas), saved);
});

test('relief models resolve locally even when many rooms repeat the same tile', (t) => {
  const page = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8');
  const symbols = [...page.matchAll(/<symbol id="(model-[a-z]+)"/g)].map(([, id]) => '#' + id);
  const { view, ink } = drawing(t);
  view.setStyle('relief');
  const seen = new Set();
  // A row of three covers both silhouettes for ground that has variants.
  for (const name of ['inside', 'city', 'field', 'forest', 'hills', 'mountain', 'water', 'river',
    'air', 'underwater', 'desert', 'sky', 'cave', 'ruins', 'gate', 'inn', 'shop', 'temple', 'guild', 'fountain', 'portal']) {
    const atlas = street(4);
    for (const room of atlas.rooms.values()) {
      atlas.enter({ num: room.num, name, exits: room.exits, terrain: { type: name, outdoors: true } }, null);
    }
    view.show(atlas, atlas.rooms.get(1));
    for (const node of ink.filter((n) => n.class === 'miniature')) {
      assert.ok(symbols.includes(node.href), node.href);
      seen.add(node.href);
    }
    assert.ok(seen.has('#model-' + name), name);
  }
  assert.equal(seen.size, symbols.length);
});

test('panning and zooming a large map paint nearby rooms and roads crossing the view', (t) => {
  const atlas = street(101);
  atlas.rooms.get(1).exits.w = { to: 101 };
  const { view, ink, room } = drawing(t);
  view.show(atlas, atlas.rooms.get(51));
  assert.ok(room(51) && !room(1) && !room(101));
  assert.ok(ink.some((node) => node.class === 'link bent oneway'), 'neither end is on screen');
  assert.equal(ink.filter((node) => node.fill === 'url(#tile-city)').length, 1, 'one pattern for the street');
  view.pan(-50 * 44 * view.scale, 0);
  assert.ok(!room(51) && room(101), 'pan to the far end');
  view.pan(2 * 44 * view.scale, 0);
  assert.ok(!room(91), 'a small pan keeps the existing drawing');
  view.zoom(0.3);
  assert.ok(room(91) && room(101), 'zoom out past the old margin');
  view.follow();
  assert.ok(room(51) && !room(101), 'back at the player');
});

test('a finger inspects, the mouse walks, and a gesture or a redraw does neither', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const actions = [];
  const { view } = drawing(t, {
    onDetails: (num) => actions.push(['inspect', num]),
    onPick: (num) => actions.push(['walk', num]),
  }, 2);
  const atlas = street(3);
  view.show(atlas, atlas.rooms.get(1));
  const pointer = (kind, id = 1, x = 180, type = 'touch') => view.svg.dispatchEvent(
    Object.assign(new Event('pointer' + kind), { pointerId: id, clientX: x, clientY: 120, pointerType: type, button: 0 }));
  for (const type of ['touch', 'mouse']) {
    pointer('down', 1, 180, type);
    pointer('up', 1, 180, type);
  }
  pointer('down');
  t.mock.timers.tick(600);
  pointer('move', 1, 200);
  pointer('up');
  assert.deepEqual(actions.splice(0), [['inspect', 2], ['walk', 2], ['inspect', 2]]);
  assert.equal(view.x, 180, 'moving after the hold leaves the map still');
  pointer('down');
  pointer('cancel');
  pointer('down');
  view.draw();
  pointer('up');
  pointer('down');
  pointer('down', 2, 200);
  pointer('up', 2);
  pointer('up');
  const scale = view.scale;
  pointer('down', 1, 140);
  pointer('down', 2, 220);
  pointer('move', 1, 110);
  pointer('move', 2, 270);
  pointer('up', 1, 110);
  pointer('up', 2, 270);
  assert.equal(view.scale, scale * 2);
  assert.equal(view.x, 190, 'the point between two fingers travels with them');
  pointer('down');
  pointer('move', 1, 240);
  pointer('up');
  t.mock.timers.tick(600);
  assert.deepEqual(actions, []);
});

test('a late release, lost capture or second finger can never activate a room', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const actions = [];
  const { view } = drawing(t, {
    onDetails: num => actions.push(['inspect', num]),
    onPick: num => actions.push(['walk', num]),
  }, 2);
  const atlas = street(3);
  view.show(atlas, atlas.rooms.get(1));
  const emit = (kind, id, type, x) => view.svg.dispatchEvent(
    Object.assign(new Event(kind), { pointerId: id, clientX: x, clientY: 120, pointerType: type, button: 0 }));
  for (const type of ['touch', 'mouse', 'pen']) {
    // The browser may coalesce the last move into pointerup. Both
    // positions are on the same target, but this was a drag.
    emit('pointerdown', 1, type, 180);
    emit('pointerup', 1, type, 194);
    emit('pointerdown', 2, type, 180);
    emit('lostpointercapture', 2, type, 180);
    t.mock.timers.tick(600);
    emit('pointerup', 2, type, 180);
    for (const first of [1, 2]) {
      emit('pointerdown', 1, type, 180);
      emit('pointerdown', 2, type, 180);
      emit('pointerup', first, type, 180);
      t.mock.timers.tick(600);
      emit('pointerup', 3 - first, type, 180);
    }
    assert.deepEqual(actions, [], type);
    emit('pointerdown', 3, type, 180);
    emit('pointerup', 3, type, 182);
    assert.deepEqual(actions.splice(0), [[type === 'mouse' ? 'walk' : 'inspect', 2]], 'a fresh touch works');
  }
});

test('a map press cannot resume after another view or input takes over', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const { visit, map, identify, arrive, lines } = visiting(t, 3, 2);
  identify();
  arrive();
  map.onPick = num => visit.walk(num);
  map.onDetails = () => lines.push('inspect');
  const emit = (kind, type) => map.svg.dispatchEvent(Object.assign(new Event(kind), {
    pointerId: 1, pointerType: type, clientX: 180, clientY: 120, button: 0,
  }));
  for (const interrupt of [
    () => { visit.toggleRoom(); visit.toggleRoom(); },
    () => { visit.toggleExpanded(); visit.toggleExpanded(); },
    () => document.dispatchEvent(new Event('keydown')),
    () => document.dispatchEvent(new Event('click')),
    () => document.dispatchEvent(new Event('wheel')),
    () => map.container.dispatchEvent(new Event('blur')),
    () => {
      document.activeElement = new EventTarget();
      document.dispatchEvent(new Event('focusin'));
      document.activeElement = map.container;
      document.dispatchEvent(new Event('focusin'));
    },
    () => document.dispatchEvent(new Event('visibilitychange')),
    () => document.defaultView.dispatchEvent(new Event('blur')),
  ]) {
    for (const type of ['mouse', 'touch']) {
      emit('pointerdown', type);
      interrupt();
      t.mock.timers.tick(600);
      emit('pointerup', type);
      assert.deepEqual(lines, [], String(interrupt));
    }
  }
  emit('pointerdown', 'mouse');
  // The initial pointerdown can itself focus the map.
  document.activeElement = map.container;
  document.dispatchEvent(new Event('focusin'));
  emit('pointerup', 'mouse');
  assert.deepEqual(lines, ['east']);
});

test('a sign stands where a way leads into another zone', () => {
  const texts = (...from) => signsOf(...from).map(({ text }) => text);
  assert.deepEqual(texts(street(4), 'Town'), [], 'no other zone');
  const atlas = street(4, { 3: 'Forest', 4: 'Forest' });
  assert.deepEqual(texts(atlas, 'Town'), ['to Forest']);
  assert.deepEqual(texts(atlas, 'Forest'), ['to Town'], 'read from the other side');
  assert.deepEqual(texts(street(4, { 3: '' }), ''), [], 'from a room without a zone');
  assert.deepEqual(texts(street(4, { 3: '' }), 'Town'), [], 'a room from a map without zones');
  // Between the rows of rooms, over the way.
  const [sign] = signsOf(atlas, 'Town');
  assert.deepEqual([sign.x, sign.y, sign.anchor], [44 * 1.5, -22, 'middle']);
});

test('stairs into another zone have a sign too', () => {
  const atlas = street(2, {}, { 1: { d: { to: 9 } } });
  assert.deepEqual(signsOf(atlas, 'Town'), [], 'not been there');
  atlas.enter({ num: 9, name: 'Cellar', zone: { num: 1, name: 'Caves' }, exits: { u: { to: 1 } } }, 1);
  assert.deepEqual(signsOf(atlas, 'Town').map(({ text, y }) => [text, y]), [['down to Caves', 22]]);
});

test('one sign to a zone is enough in a neighbourhood', () => {
  const every = { 2: 'Forest', 4: 'Forest', 6: 'Forest' };
  assert.equal(signsOf(street(6, every), 'Town').length, 1);
  assert.equal(signsOf(street(12, { ...every, 10: 'Forest' }), 'Town').length, 2, 'far from the first');
  assert.equal(signsOf(street(6, { ...every, 4: 'Hills' }), 'Town').length, 2, 'to different zones');
});

test('signs keep off doors and each other', () => {
  const atlas = street(4, { 3: 'Forest', 4: 'Forest' });
  const over = [60, -28, 72, -16];
  const under = [60, 16, 72, 28];
  assert.deepEqual(signsOf(atlas, 'Town', [over]).map(({ y }) => y), [22], 'under the way instead');
  assert.deepEqual(signsOf(atlas, 'Town', [over, under]), [], 'no space');
  const both = signsOf(street(5, { 3: 'Mortal/Immortal Dwellings', 5: 'Cemetary & Haunted Castle' }), 'Town');
  const [a, b] = both.map(({ text, x, y }) => [x - text.length * 2.75, y, x + text.length * 2.75]);
  assert.equal(both.length, 2);
  assert.ok(a[1] !== b[1] || a[2] <= b[0] || b[2] <= a[0], 'they do not overlap');
});

test('a room comes to its zone when it is seen again', () => {
  const old = JSON.parse(JSON.stringify(street(2)));
  for (const room of old.rooms) room.length = 8;
  const atlas = Atlas.fromJSON(old);
  assert.deepEqual([...atlas.rooms.values()].map((room) => room.zone), ['', '']);
  atlas.enter(info(1, { e: { to: 2 } }), null);
  assert.equal(atlas.rooms.get(1).zone, 'Z');
  assert.equal(Atlas.fromJSON(JSON.parse(JSON.stringify(atlas))).rooms.get(1).zone, 'Z', 'and keeps it');
  atlas.enter({ num: 1, name: 'R1', zone: { name: `${'x'.repeat(500)}` }, exits: {} }, null);
  assert.equal(atlas.rooms.get(1).zone.length, 60);
  atlas.enter({ num: 1, name: 'R1', zone: 'Town', exits: {} }, null);
  assert.equal(atlas.rooms.get(1).zone, '');
});

test('a stored map is read back as it was, and nothing else is', () => {
  const atlas = new Atlas();
  atlas.enter(info(1, { e: { to: 2, door: 'gate' } }), null);
  atlas.enter(info(2, { w: { to: 1, door: 'gate', closed: true } }), 1);
  Object.assign(atlas.rooms.get(1), { note: 'Buy <b>bread</b>', danger: true });
  atlas.addWay(1, 'say friend', 2);
  atlas.addWay(1, '', 9);
  const back = Atlas.fromJSON(JSON.parse(JSON.stringify(atlas)));
  assert.deepEqual([...back.rooms.values()], [...atlas.rooms.values()]);
  assert.deepEqual(JSON.parse(JSON.stringify(back)), JSON.parse(JSON.stringify(atlas)));
  const odd = Atlas.fromJSON({
    v: 1,
    rooms: [
      [1, '<img src=x onerror=alert(1)>'.repeat(20), 0, 0, 0, 0, { n: { to: 'x', door: 5 }, q: {} }, 1],
      [2, 'the same cell', 0, 0, 0, 0, {}, 2],
      [3, 'far away', 0, 1e9, 0, 0, {}, 3],
      [4, 'no part', -1, 1, 0, 0, {}, 4],
      [5, 'odd marks', 0, 5, 0, 0, {}, 5, {
        note: 'x'.repeat(500),
        danger: 'yes',
        ways: [{ line: 'a\nquit', to: 1 }, { line: 'ok', to: 'x' }, { line: null, to: 1 }, null, 'b', { line: 'fine', to: 1, more: 1 }],
      }],
      [6, 'no marks', 0, 6, 0, 0, {}, 6, 'x'],
      ['5'],
      null,
    ],
  });
  assert.deepEqual([...odd.rooms.keys()], [1, 5, 6]);
  assert.equal(odd.rooms.get(5).note.length, 200);
  assert.equal(odd.rooms.get(5).danger, false);
  assert.deepEqual(odd.rooms.get(5).ways, [{ line: 'fine', to: 1 }]);
  assert.deepEqual([odd.rooms.get(6).note, odd.rooms.get(6).ways], ['', []]);
  assert.equal(odd.rooms.get(1).name.length, 160);
  assert.deepEqual(odd.rooms.get(1).exits, { n: {} });
  assert.equal(Atlas.fromJSON({ v: 2, rooms: [[1, 'a', 0, 0, 0, 0, {}, 1]] }).rooms.size, 0);
});

test('a map keeps at most ROOMS_MAX rooms, the last seen', () => {
  const atlas = new Atlas();
  atlas.enter(info(9000, {}), null).note = 'Mine';
  let from = null;
  for (let n = 0; n < ROOMS_MAX + 500; n++) {
    atlas.enter(info(n, { e: { to: n + 1 }, w: { to: n - 1 } }), from);
    from = n;
  }
  assert.ok(atlas.rooms.size <= ROOMS_MAX);
  assert.ok(atlas.rooms.has(ROOMS_MAX + 499));
  assert.ok(atlas.rooms.has(9000), 'the player marked it');
  assert.ok(!atlas.rooms.has(0));
  assert.equal(atlas.cells.size, atlas.rooms.size);
});
