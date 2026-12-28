// Walking to a room picked on the map, and finding out how the player got somewhere by
// another way than an exit. Neither touches the page: app.js says what happens, and is told
// what to send and what to show.

import { DIRECTIONS, WORDS, doorWord, readLine } from './map.js';

const STEP_WAIT = 4000;
// The game carries players on after 32 seconds at most, but for a few rooms.
const RIDE_WAIT = 40000;

// Walks one step at a time, each checked on arrival. A walk is in one of three states:
// `opening` a door, `moving` after a direction or another command, and `riding` in a room
// that carries the player on by itself. Whatever else happens ends it.
export class Walker {
  // `send` sends a line to the game, `say` shows how the walk goes, and `forgot` is told that
  // a way was taken off the map.
  constructor({ send, say, forgot = () => {} }) {
    this.send = send;
    this.say = say;
    this.forgot = forgot;
    this.walk = null;
    this.stuck = new WeakMap(); // doors that did not open, for each map
  }

  get active() {
    return this.walk !== null;
  }

  start(atlas, from, to) {
    this.stop('');
    const room = atlas.rooms.get(to);
    if (!room || from === to) return;
    if (room.danger) {
      this.say(`${room.name} is marked as dangerous: the map does not walk there.`);
      return;
    }
    const stuck = this.stuck.get(atlas) ?? new Set();
    this.stuck.set(atlas, stuck);
    const steps = atlas.path(from, to, { stuck });
    if (!steps) {
      const barred = atlas.path(from, to, { stuck, dangers: true });
      this.say(barred ? `The only way to ${room.name} leads through a room marked as dangerous.`
        : atlas.entered(to) ? `No way to ${room.name} that you know of.`
          : `No exit that you have seen leads into ${room.name}.${atlas.recall ? '' : ' If a scroll or spell takes you there, the map can learn it.'}`);
      return;
    }
    this.walk = { atlas, stuck, name: room.name, steps, at: 0, state: null, timer: null };
    this.step();
  }

  step() {
    const { atlas, name, steps, at } = this.walk;
    const { from, to, dir, line } = steps[at];
    const going = `Walking to ${name}: ${steps.length - at} to go. Escape stops.`;
    if (dir !== undefined) {
      const exit = atlas.rooms.get(from)?.exits[dir];
      const door = exit?.closed ? doorWord(exit) : null;
      if (!exit || (exit.closed && door === null)) {
        this.stop(`Stopped walking: the way ${WORDS[dir]} is gone.`);
        return;
      }
      if (exit.to !== to) {
        this.stop(`Stopped walking: the way ${WORDS[dir]} now leads somewhere else.`);
        return;
      }
      this.say(going);
      this.wait(door === null ? 'moving' : 'opening', STEP_WAIT);
      this.send(door === null ? WORDS[dir] : `open ${door} ${WORDS[dir]}`);
    } else if (at > 0 && !atlas.rooms.get(from)?.ways.some((way) => way.line === line && way.to === to)) {
      // The first step, including a recall, is taken at once. The player
      // can forget or replace a later way while the walk is in progress.
      this.stop('Stopped walking: that way is no longer on the map.');
    } else if (line === '') {
      this.say(`${going} Waiting to be carried on.`);
      this.wait('riding', RIDE_WAIT);
    } else {
      this.say(going);
      this.wait('moving', STEP_WAIT);
      this.send(line);
    }
  }

  // The player marked a room, or took a mark off. What is typed cannot be taken back, but no
  // walk goes on into a danger.
  marked() {
    if (!this.walk) return;
    const { atlas, steps, at } = this.walk;
    const room = steps.slice(at).map(({ to }) => atlas.rooms.get(to)).find((next) => next?.danger);
    if (room) this.stop(`Stopped walking: ${room.name} is marked as dangerous.`);
  }

  wait(state, time) {
    clearTimeout(this.walk.timer);
    this.walk.state = state;
    this.walk.timer = setTimeout(() => this.late(), time);
  }

  // The game said which room the player is in, or, with null, that the map cannot place it.
  arrived(num) {
    if (!this.walk) return;
    const { atlas, steps, at, state } = this.walk;
    const step = steps[at];
    if (num === step.from) {
      // The same room again: a door, or a light.
      if (step.dir === undefined) return;
      const closed = atlas.rooms.get(num).exits[step.dir]?.closed === true;
      if (state === 'opening' && !closed) this.walk.stuck.delete(`${num}${step.dir}`);
      if ((state === 'opening') !== closed) this.step();
      return;
    }
    if (num !== step.to) {
      this.lost(step);
      this.stop('Stopped walking: this is not where that way led before.');
      return;
    }
    this.walk.at++;
    if (this.walk.at === steps.length) this.stop('');
    else this.step();
  }

  late() {
    const { steps, at, state, atlas } = this.walk;
    const step = steps[at];
    if (state === 'opening') {
      this.walk.stuck.add(`${step.from}${step.dir}`);
      const door = doorWord(atlas.rooms.get(step.from).exits[step.dir]) ?? 'door';
      this.stop(`Stopped walking: the ${door} did not open.`);
      return;
    }
    this.lost(step);
    this.stop(state === 'riding' ? 'Stopped walking: nothing carried you on.'
      : step.line ? `Stopped walking: “${step.line}” took you nowhere.`
        : 'Stopped walking: the way did not open.');
  }

  // The map found out by itself that a room carries the player on, so it also forgets it.
  lost({ from, line }) {
    if (line !== '') return;
    this.walk.atlas.dropWay(from, '');
    this.forgot();
  }

  stop(why) {
    if (!this.walk) return;
    clearTimeout(this.walk.timer);
    this.walk = null;
    this.say(why);
  }
}

// The direction that a typed line asks for, as the game reads it: any beginning of its name.
export function direction(line) {
  const word = line.trim().toLowerCase();
  return DIRECTIONS.find((dir) => word !== '' && WORDS[dir].startsWith(word)) ?? null;
}

// A command that ends somewhere else each time, or anywhere.
const NO_WAY = /^\s*(fle?e?|got?o?)(\s|$)/i;
// A command moves the player at once, or, when the character is not ready for it, later. So
// one typed just now did it; one typed a while ago may have, or the room carried them on.
const AT_ONCE = 2000;
const LATER = 10000;

// The game keeps those who type nothing for long in this room, and takes them back when they
// type again. No room leads there.
export const VOID = 1;

// Finds out how the player came to another room, when no exit that the map knows leads there.
export class Trail {
  constructor(now = () => performance.now()) {
    this.now = now;
    this.lines = [];
  }

  // The player sent a line to the game.
  typed(line) {
    if (line.trim() === '') return;
    this.lines.push({ line: line.trim(), at: this.now() });
  }

  // The character left the game: what they typed there leads nowhere now.
  left() {
    this.lines = [];
  }

  // The player is in room `to` now, and was in `from`. An exit that did not say where it
  // leads, and that they took, is told so. Returns the way, {from, line, to}, that they came
  // by if it is new, with '' for the line when nothing was typed, and only when that is clear.
  moved(atlas, from, to) {
    const room = atlas.rooms.get(from);
    const now = this.now();
    const lines = this.lines.filter(({ at }) => now - at <= LATER);
    if (from === null || to === null) {
      // A line typed before we could place the player cannot explain
      // the next move. It still makes a ride uncertain.
      this.lines = lines.map((entry) => ({ ...entry, unplaced: true }));
      return null;
    }
    this.lines = [];
    if (!room || !Number.isInteger(to) || from === to || from === VOID || to === VOID) return null;
    const exits = DIRECTIONS.filter((dir) => room.exits[dir]?.to === to);
    if (exits.length > 0) {
      // What was typed after the direction may be about to move the player again. When it is
      // not clear which line it was, all are kept, and the next arrival is not clear either.
      const taken = lines.findIndex(({ line }) => exits.includes(direction(line)));
      this.lines = lines.slice(taken + 1);
      return null;
    }
    if (lines.length > 1 || lines[0]?.unplaced || (lines.length === 1 && now - lines[0].at > AT_ONCE)) return null;
    const line = lines[0]?.line ?? '';
    const exit = room.exits[direction(line)];
    if (exit) {
      if (exit.to === undefined) exit.to = to;
      return null;
    }
    if (line !== '' && (readLine(line) === null || NO_WAY.test(line))) return null;
    if (room.ways.some((way) => way.to === to)) return null;
    if (atlas.recall?.to === to && atlas.recall.line === line) return null;
    return { from, line, to };
  }
}
