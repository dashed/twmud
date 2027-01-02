// Messages of one connection to tw web. All display and input stay with the page.

import { DIRECTIONS, WORDS, isRoomNumber } from './map.js';

const SUPPORTS = 'GCore.Supports.Set ["Char 1","Room 1"]';

// One transport per connection. The game can end before the browser
// delivers close. Either event immediately revokes both directions. Keep
// the last name for saving edits to the disconnected character's map.
export function connectPanels(socket, page) {
  let state = 'connecting';
  const lifetime = new AbortController();
  const listen = (event, receive) => socket.addEventListener(event, receive, { signal: lifetime.signal });
  const end = reason => {
    state = 'closed';
    lifetime.abort();
    page.end(reason);
  };
  const panels = new Panels({
    ...page, end,
    send: text => { if (state === 'open') socket.send(text); },
  });
  listen('open', event => {
    if (state !== 'connecting') return;
    state = 'open';
    page.open(event);
  });
  listen('message', event => {
    if (state === 'open') panels.receive(event.data);
  });
  listen('pause', event => {
    if (state !== 'open') return;
    state = 'paused';
    page.pause(event.reason);
  });
  listen('reset', () => {
    if (state !== 'paused') return;
    page.reset(); // Save the old map while it still has an owner.
    panels.reset();
  });
  listen('resume', event => {
    if (state !== 'paused') return;
    state = 'open';
    page.resume(event);
    // If negotiation was interrupted before the first report, no new
    // change of room may be coming to complete it.
    if (!panels.name) panels.ask();
  });
  listen('close', event => end(event.reason || ''));
  return {
    get name() { return panels.name; },
    get open() { return state === 'open'; },
    get closed() { return state === 'closed'; },
    ask: () => panels.ask(),
    line: text => panels.line(text),
  };
}

export class Panels {
  constructor(page) {
    this.page = page;
    this.reset();
  }

  reset() {
    this.on = false;
    this.name = null;
  }

  line(text) {
    this.page.send('L' + text);
  }

  ask() {
    if (this.on) this.page.send(SUPPORTS);
  }

  receive(message) {
    if (typeof message !== 'string' || message === '') return;
    const body = message.slice(1);
    switch (message[0]) {
      case 'T': this.page.text(body); break;
      case 'G': this.gmcp(body); break;
      case 'S':
        this.on = true;
        this.page.send('GCore.Hello {"client":"tw web","version":"1"}');
        this.ask();
        break;
      case 'E': this.page.echo(body === '1'); break;
      case 'X': this.page.end(body); break;
      default: break;
    }
  }

  gmcp(body) {
    this.page.playing(); // the game sends these about a character in play only
    const space = body.indexOf(' ');
    const name = (space < 0 ? body : body.slice(0, space)).toLowerCase();
    let data = null;
    if (space >= 0) {
      try {
        data = JSON.parse(body.slice(space + 1));
      } catch {
        // A broken replacement cannot authorize the last room or outfit.
        // Deliver an unavailable panel just as for one with no payload.
      }
    }
    if (name === 'char.name') {
      if (typeof data?.name !== 'string' || !data.name.trim()) {
        this.page.character('', this.name);
        return;
      }
      const previous = this.name;
      this.name = data.name.slice(0, 40);
      this.page.character(this.name, previous);
      // A new name has its own map. The game skips an unchanged room.
      if (previous !== null && previous !== this.name) this.ask();
    } else if (name === 'room.info') this.page.room(data);
    else if (name === 'char.died') this.page.died(data?.num);
    else if (name === 'char.vitals') this.page.vitals(data);
    else if (name === 'char.appearance') this.page.appearance(data);
  }
}

// A line may explain how one got here, before the room has a place on the map.
// A line typed before a map step cannot explain the next move. Treat
// it as uncertain, as when coming out of the dark. Place the new room
// relative to the real origin in either case.
export function enter(atlas, origin, info, trail, walking = false) {
  // Validate before the trail can write a destination to the previous
  // room's exits. A maze has a name but no number. A broken report has
  // no more authority than darkness.
  if (typeof info?.name !== 'string' || !info.name.trim()
      || (info.num !== null && !isRoomNumber(info.num))
      || !info.exits || typeof info.exits !== 'object' || Array.isArray(info.exits)) info = null;
  const from = walking ? null : origin;
  const to = info?.num ?? null;
  const way = from === to || !trail ? null : trail.moved(atlas, from, to);
  const room = atlas.enter(info, origin);
  if (room && way?.line === '') atlas.addWay(way.from, '', way.to);
  return { info, room, way };
}

export function describeExits(exits) {
  const parts = [];
  for (const dir of DIRECTIONS) {
    const exit = exits?.[dir];
    if (!exit || typeof exit !== 'object') continue;
    const door = typeof exit.door === 'string' ? exit.door : exit.closed ? 'door' : '';
    const state = exit.closed ? 'closed' : '';
    const detail = [door, state].filter(Boolean).join(', ');
    parts.push(detail ? `${WORDS[dir]} (${detail})` : WORDS[dir]);
  }
  return parts.length ? `Exits: ${parts.join(', ')}` : 'No exits you can see';
}

// With no room the character is at the menu. A room without a name
// is a place the character cannot see. A maze can have a name but no number.
export function describeRoom(info) {
  if (info === undefined) return { zone: '', name: 'Not in the game', exits: '' };
  if (typeof info?.name !== 'string') return { zone: '', name: 'You cannot see where you are', exits: '' };
  const zone = typeof info.zone?.name === 'string' ? info.zone.name : '';
  return { zone, name: info.name, exits: describeExits(info.exits) };
}

// Keep the points the game reports, even when a meter itself is full or empty.
export function meters(v) {
  const values = [['v-hp', v.hp, v.maxhp], ['v-mana', v.mana, v.maxmana], ['v-move', v.move, v.maxmove]];
  return values.flatMap(([id, now, max]) => {
    if (!Number.isFinite(now) || !Number.isFinite(max)) return [];
    const top = Math.max(1, max);
    const part = Math.min(1, Math.max(0, now / top));
    return [{ id, now, top, part, low: part < 0.25, words: `${now} of ${max}`, text: `${now}/${max}` }];
  });
}
