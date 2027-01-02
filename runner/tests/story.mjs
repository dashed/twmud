// The page in a synthetic story. Each line in is one delivery or one typed line.
// Replies to the game and observations for the comparison travel only on the pipes.
import assert from 'node:assert/strict';
import { createInterface } from 'node:readline';
import { Panels, describeRoom, enter, meters } from '../web/panels.js';
import { effectNames, readAppearance } from '../web/appearance.js';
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

function note(kind, num, label) {
  const character = page.name;
  assert.ok(character, 'a character must be known first');
  const rooms = [...atlas.rooms.keys()];
  const marked = rooms.filter((n) => atlas.rooms.get(n).danger);
  // A new connection can load the same map, including the danger marks.
  assert.ok(memory.save(character, atlas));
  const later = memory.load(character);
  // Check all of a room, including its place, exits, annotations and
  // remembered ways. Record the copy, which later moves cannot change.
  assert.deepEqual([...later.rooms], [...atlas.rooms]);
  assert.deepEqual(later.recall, atlas.recall);
  assert.equal(later.clock, atlas.clock);
  seen.push({ kind, num, label, rooms, marked, map: [...later.rooms.values()] });
}

const display = {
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
        seen.push({ kind: 'menu', label: describeRoom() });
      }
      const score = line.match(/You have: (-?\d+\(-?\d+\)) hit, (-?\d+\(-?\d+\)) mana and (-?\d+\(-?\d+\)) move points\./);
      if (score) {
        const read = score.slice(1).map((pair) => pair.replace('(', '/').replace(')', ''));
        seen.push({ kind: 'score', read });
      }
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
    note('room', here, describeRoom(info));
  },
  died(num) {
    atlas.died(num);
    note('died', num);
  },
  appearance(data) {
    const report = readAppearance(data);
    assert.ok(report, 'the page must accept every appearance sent by the game');
    seen.push({ kind: 'appearance', gear: report.gear, effects: effectNames(report), more: report.more });
  },
  vitals(v) {
    for (const key of ['hp', 'mana', 'move']) {
      assert.ok(Number.isInteger(v[key]) && Number.isInteger(v['max' + key]), key);
    }
    const display = meters(v);
    const pairs = new Map(display.map(({ id, text }) => [id, text]));
    const shown = ['v-hp', 'v-mana', 'v-move'].map((id) => pairs.get(id));
    seen.push({ kind: 'vitals', points: v, display, shown });
  },
};
let page = new Panels(display);

for await (const request of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  const action = JSON.parse(request);
  if (action.reconnect) {
    // A new connection knows no character or position. The browser
    // still has the maps it saved on the previous connection.
    atlas = new Atlas();
    here = null;
    trail.left();
    page = new Panels(display);
  }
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
