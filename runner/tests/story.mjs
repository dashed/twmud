// The page in a synthetic story. Each line in is one delivery or one typed line.
// Replies to the game and observations for the comparison travel only on the pipes.
import assert from 'node:assert/strict';
import { createInterface } from 'node:readline';
import { Panels, enter, meters } from '../web/panels.js';
import { parse } from '../web/text.js';
import { Atlas, Memory } from '../web/map.js';
import { Trail } from '../web/walk.js';

const storage = new Map();
const memory = new Memory({
  getItem: (key) => storage.get(key) ?? null,
  setItem: (key, value) => storage.set(key, value),
  removeItem: (key) => storage.delete(key),
});
const trail = new Trail(() => 0);
let atlas = new Atlas();
let here = null;
let echo = true;

let style = { fg: -1, bg: -1, bold: false, underline: false, inverse: false };
let pending = '';
let line = '';
const sent = [];
const seen = [];

function note(kind, num) {
  const character = page.name;
  assert.ok(character, 'a character must be known first');
  const rooms = [...atlas.rooms.keys()];
  const marked = rooms.filter((n) => atlas.rooms.get(n).danger);
  // A new connection can load the same map, including the danger marks.
  assert.ok(memory.save(character, atlas));
  const later = memory.load(character);
  assert.deepEqual([...later.rooms.keys()], rooms);
  assert.deepEqual(rooms.filter((n) => later.rooms.get(n).danger), marked);
  seen.push({ kind, num, rooms, marked });
}

const page = new Panels({
  send: (text) => sent.push(text),
  text(text) {
    const next = parse(text, style, pending);
    ({ style, pending } = next);
    for (const piece of next.pieces) {
      if (!piece.end) {
        line += piece.text;
        continue;
      }
      if (line === '0] Exit from Thieves World.') {
        trail.left();
        here = null;
        seen.push({ kind: 'menu' });
      }
      const score = line.match(/You have: (-?\d+\(-?\d+\)) hit, (-?\d+\(-?\d+\)) mana and (-?\d+\(-?\d+\)) move points\./);
      if (score) seen.push({ kind: 'score', read: score.slice(1) });
      line = '';
    }
  },
  echo(on) { echo = on; },
  end() {},
  playing() {},
  character(name, previous) {
    assert.ok(typeof name === 'string' && name.length > 0);
    here = null;
    if (name !== previous) {
      trail.left();
      atlas = memory.load(name);
    }
    seen.push({ kind: 'character', name });
  },
  room(info) {
    here = typeof info?.name === 'string' ? enter(atlas, here, info, trail).room?.num ?? null : null;
    note('room', here);
  },
  died(num) {
    atlas.died(num);
    note('died', num);
  },
  vitals(v) {
    for (const key of ['hp', 'mana', 'move']) {
      assert.ok(Number.isInteger(v[key]) && Number.isInteger(v['max' + key]), key);
    }
    const pairs = new Map(meters(v).map(([id, now, max]) => [id, now + '(' + max + ')']));
    const shown = ['v-hp', 'v-mana', 'v-move'].map((id) => pairs.get(id));
    seen.push({ kind: 'vitals', points: v, shown });
  },
});

for await (const request of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  const action = JSON.parse(request);
  if ('line' in action) {
    if (echo) trail.typed(action.line);
    seen.push({ kind: 'typed', echo });
    page.line(action.line);
  } else {
    for (const message of action.messages) {
      page.receive(message);
      if (message === 'S') seen.push({ kind: 'offers', replies: [...sent] });
    }
  }
  process.stdout.write(JSON.stringify({ sent, seen }) + '\n');
  sent.length = seen.length = 0;
}
