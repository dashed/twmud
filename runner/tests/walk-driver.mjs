#!/usr/bin/env node
// The page's map and walker, one step at a time, for `spock test spec/walk.spock`: spock says
// what happens next, and compares what they come to with the model. It speaks JSON lines on
// stdin and stdout.
//
// `--trusts-old-plans` leaves out what stops a walk for a new danger: a defect for the test to
// find.

import { createInterface } from 'node:readline';
import { Atlas } from '../web/map.js';
import { Walker } from '../web/walk.js';

const FLAWED = process.argv.includes('--trusts-old-plans');
// The model's: `WORLDS` of `driven`, `HOME`, and any line that the game does not know as a way.
const WORLDS = [
  [[0, 1], [1, 2], [2, 1], [2, 3], [3, 2]], // a room that only leads out, and a street
  [[0, 1], [1, 2], [2, 3], [3, 0]], // round and round
  [[0, 1], [1, 0], [0, 2], [2, 0], [1, 3], [2, 3], [3, 1]], // two ways to one room
  [[1, 0], [2, 1], [3, 2]], // no way back at all
  [[0, 2], [2, 0], [1, 3], [3, 1]], // two places apart
];
const HOME = 0;
const RECALL = 'recite recall';
const DIRS = ['n', 'e', 's', 'w'];

// The walker's timers never go off by themselves here: `refused` says when time is up.
globalThis.setTimeout = () => 0;
globalThis.clearTimeout = () => {};

let world;
let atlas;
let walker;
let here;

// The model has no directions: a room's exits get the first ones.
function infoOf(num) {
  const exits = {};
  world.filter(([from]) => from === num).forEach(([, to], i) => { exits[DIRS[i]] = { to }; });
  return { num, name: `Room ${num}`, zone: { num: 1, name: 'World' }, exits };
}

function arrive(num, info = infoOf(num)) {
  const from = here;
  here = num;
  atlas.enter(info, from);
  walker.arrived(num);
}

function state() {
  const { steps = [], at = 0 } = walker.walk ?? {};
  const rooms = [...atlas.rooms.values()];
  return {
    exits: world,
    here,
    seen: rooms.map(({ num }) => num),
    danger: rooms.filter(({ danger }) => danger).map(({ num }) => num),
    recall: atlas.recall !== null,
    plan: steps.slice(at).map(({ to, line }) => (line === RECALL ? 'Recall' : { Go: to })),
    open: [...atlas.reach(here)],
  };
}

const ACTIONS = {
  explores(to) { walker.stop(''); arrive(to); },
  recalls() { walker.stop(''); arrive(HOME); },
  allows() { atlas.setRecall(RECALL, HOME); },
  forgets() { atlas.dropRecall(); },
  marks(room) {
    atlas.rooms.get(room).danger = true;
    if (!FLAWED) walker.marked();
  },
  unmarks(room) { atlas.rooms.get(room).danger = false; walker.marked(); },
  picks(to) { walker.start(atlas, here, to); },
  steps() {
    const { steps, at } = walker.walk;
    arrive(steps[at].to);
  },
  reroutes(room) {
    const { steps, at } = walker.walk;
    const { dir, to: old } = steps[at];
    // The closed gate hides its destination. On opening, the game tells us
    // where it leads. Keep the same direction in the room's list of exits.
    const closed = infoOf(here);
    closed.exits[dir] = { door: 'gate', closed: true };
    arrive(here, closed);
    world = world.map(([a, b]) => [a, a === here && b === old ? room : b]);
    const opened = infoOf(here);
    opened.exits[dir].door = 'gate';
    arrive(here, opened);
  },
  refused() { walker.late(); },
};

function answer({ op, seed, action, args }) {
  if (op === 'reset') {
    world = WORLDS[seed % WORLDS.length];
    atlas = new Atlas();
    walker = new Walker({ send: () => {}, say: () => {} });
    here = null;
    arrive(Math.floor(seed / WORLDS.length) % 4);
    return { state: state() };
  }
  ACTIONS[action.split('::').pop()](...args);
  return { outcome: 'took', state: state() };
}

for await (const line of createInterface({ input: process.stdin })) {
  const request = JSON.parse(line);
  if (request.op === 'quit') break;
  let reply;
  try {
    reply = answer(request);
  } catch (error) {
    reply = { error: String(error?.stack ?? error) };
  }
  process.stdout.write(`${JSON.stringify(reply)}\n`);
}
