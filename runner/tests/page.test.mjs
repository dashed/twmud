// The page's own logic, without a browser: the game text and the map. Run with Node:
//
//   node --test runner/tests/page.test.mjs
//
// The page itself is checked in a browser by hand (see "Play in a browser" in README.md).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dress, parse, select, Screen } from '../web/text.js';
import { Atlas, ROOMS_MAX } from '../web/map.js';

const PLAIN = Object.freeze({ fg: -1, bg: -1, bold: false, underline: false, inverse: false });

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

test('walking takes known open exits only', () => {
  const atlas = new Atlas();
  atlas.enter(info(1, { e: { to: 2 }, s: { to: 3 } }), null);
  atlas.enter(info(2, { w: { to: 1 } }), 1);
  atlas.enter(info(3, { n: { to: 1 }, e: { to: 4 } }), 1);
  atlas.enter(info(4, { w: { to: 3 }, n: { to: 2, closed: true }, e: { to: 99 } }), 3);
  assert.deepEqual(atlas.path(1, 4), ['s', 'e']);
  assert.deepEqual(atlas.path(4, 2), ['w', 'n', 'e']);
  assert.equal(atlas.path(4, 99), null, 'never been there');
  assert.equal(atlas.path(1, 1), null);
});

test('a stored map is read back as it was, and nothing else is', () => {
  const atlas = new Atlas();
  atlas.enter(info(1, { e: { to: 2, door: 'gate' } }), null);
  atlas.enter(info(2, { w: { to: 1, door: 'gate', closed: true } }), 1);
  const back = Atlas.fromJSON(JSON.parse(JSON.stringify(atlas)));
  assert.deepEqual(JSON.parse(JSON.stringify(back)), JSON.parse(JSON.stringify(atlas)));
  const odd = Atlas.fromJSON({
    v: 1,
    rooms: [
      [1, '<img src=x onerror=alert(1)>'.repeat(20), 0, 0, 0, 0, { n: { to: 'x', door: 5 }, q: {} }, 1],
      [2, 'the same cell', 0, 0, 0, 0, {}, 2],
      [3, 'far away', 0, 1e9, 0, 0, {}, 3],
      [4, 'no part', -1, 1, 0, 0, {}, 4],
      ['5'],
      null,
    ],
  });
  assert.deepEqual([...odd.rooms.keys()], [1]);
  assert.equal(odd.rooms.get(1).name.length, 160);
  assert.deepEqual(odd.rooms.get(1).exits, { n: {} });
  assert.equal(Atlas.fromJSON({ v: 2, rooms: [[1, 'a', 0, 0, 0, 0, {}, 1]] }).rooms.size, 0);
});

test('a map keeps at most ROOMS_MAX rooms, the last seen', () => {
  const atlas = new Atlas();
  let from = null;
  for (let n = 0; n < ROOMS_MAX + 500; n++) {
    atlas.enter(info(n, { e: { to: n + 1 }, w: { to: n - 1 } }), from);
    from = n;
  }
  assert.ok(atlas.rooms.size <= ROOMS_MAX);
  assert.ok(atlas.rooms.has(ROOMS_MAX + 499));
  assert.equal(atlas.cells.size, atlas.rooms.size);
});
