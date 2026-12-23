// The page: one game through `tw web`'s WebSocket, the text, the points and the map.
//
// Messages from tw web begin with one letter: T game text, G a GMCP message, S the game
// agreed to GMCP, E0 or E1 the game turned its echo off or on (off: a password is being
// typed), X the game ended and why. Messages to it: L a line typed, G a GMCP message.

import { keyed } from './access.js';
import { Screen } from './text.js';
import { Atlas, Memory, MapView, WORDS, DIRECTIONS } from './map.js';

const HISTORY_MAX = 200;
const WALK_STEP_WAIT = 4000;
const WALK_MAX = 60;
const SUPPORTS = 'Core.Supports.Set ["Char 1","Room 1"]';
const ASK_AGAIN = 10000; // between two requests for everything, in milliseconds

const $ = (id) => document.getElementById(id);
const ui = {
  app: document.querySelector('.app'),
  output: $('output'),
  latest: $('latest'),
  prompt: $('prompt'),
  command: $('command'),
  commandLabel: $('command-label'),
  status: $('status'),
  who: $('who'),
  reconnect: $('reconnect'),
  theme: $('theme'),
  toggleMap: $('toggle-map'),
  vitals: $('vitals'),
  zone: $('place-zone'),
  name: $('place-name'),
  exits: $('place-exits'),
  note: $('place-note'),
  map: $('map'),
  svg: $('map-svg'),
  mapEmpty: $('map-empty'),
  level: $('map-level'),
  zoomIn: $('zoom-in'),
  zoomOut: $('zoom-out'),
  centre: $('centre'),
};

// The key that `tw web` printed, from the address's fragment; kept for reloads of this tab
// and taken out of the address bar.
function token() {
  const match = /(?:^#|&)k=([0-9a-f]{64})(?:&|$)/.exec(location.hash);
  if (match) {
    sessionStorage.setItem('tw.key', match[1]);
    history.replaceState(null, '', location.pathname);
    return match[1];
  }
  return sessionStorage.getItem('tw.key');
}

// Colours: follow the system, or the choice made here.
const THEMES = ['auto', 'dark', 'light'];
const THEME_WORDS = { auto: '◐ Auto', dark: '◐ Dark', light: '◐ Light' };
function setTheme(theme) {
  if (!THEMES.includes(theme)) theme = 'auto';
  if (theme === 'auto') delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
  ui.theme.textContent = THEME_WORDS[theme];
  ui.theme.setAttribute('aria-label', theme === 'auto' ? 'Colours: follow the system' : `Colours: ${theme}`);
  localStorage.setItem('tw.theme', theme);
}
setTheme(localStorage.getItem('tw.theme'));
ui.theme.addEventListener('click', () => {
  const now = localStorage.getItem('tw.theme') || 'auto';
  setTheme(THEMES[(THEMES.indexOf(now) + 1) % THEMES.length]);
});

function showMap(shown) {
  ui.app.classList.toggle('no-map', !shown);
  ui.toggleMap.setAttribute('aria-expanded', String(shown));
  localStorage.setItem('tw.map-shown', shown ? '1' : '0');
  if (shown) view.centre(false);
}
ui.toggleMap.addEventListener('click', () => showMap(ui.app.classList.contains('no-map')));

// The game text.
const screen = new Screen(ui.output, {
  onLine: (line) => {
    // tw's own line after a rewind: the game has moved, so ask it for everything again.
    if (/^\*\*\* (went back |undone: )/.test(line)) askAgain();
  },
  onScroll: (atEnd) => {
    ui.latest.hidden = atEnd;
  },
});
ui.latest.addEventListener('click', () => {
  screen.toEnd();
  ui.latest.hidden = true;
  ui.command.focus();
});

// The map, and where the character is.
const memory = new Memory(localStorage);
let character = null;
let atlas = new Atlas();
let here = null; // the room on the map the character is in, or null
let saveTimer = null;
const view = new MapView(ui.map, ui.svg, { onPick: (num) => walkTo(num) });

function save() {
  clearTimeout(saveTimer);
  saveTimer = null;
  if (character && !memory.save(character, atlas)) {
    setNote('This browser has no room left to keep the map.');
  }
}
function saveSoon() {
  if (!saveTimer) saveTimer = setTimeout(save, 1000);
}
addEventListener('pagehide', () => {
  if (saveTimer) save();
});

function setCharacter(name) {
  if (typeof name !== 'string' || name === '' || name === character) return;
  if (saveTimer) save();
  character = name.slice(0, 40);
  atlas = memory.load(character);
  here = null;
  ui.who.textContent = character;
  ui.who.hidden = false;
  document.title = `${character} · Thieves' World`;
  view.show(atlas, null);
}

// A new connection starts outside the game, with no character yet.
function leaveGame() {
  if (saveTimer) save();
  character = null;
  here = null;
  ui.who.hidden = true;
  ui.vitals.hidden = true;
  ui.zone.textContent = '';
  ui.name.textContent = 'Not in the game';
  ui.exits.textContent = '';
  setNote('');
  document.title = "Thieves' World";
  atlas = new Atlas();
  view.clear();
  showLevel();
}

function setNote(text) {
  ui.note.textContent = text;
}

function describeExits(exits) {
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

function roomInfo(info) {
  if (!info || typeof info !== 'object') return;
  const from = here ? here.num : null;
  if (typeof info.name !== 'string') {
    // The game shows this character nothing of the room.
    here = null;
    ui.zone.textContent = '';
    ui.name.textContent = 'You cannot see where you are';
    ui.exits.textContent = '';
    setNote('');
    view.show(atlas, null);
    walked(null);
    return;
  }
  ui.zone.textContent = typeof info.zone?.name === 'string' ? info.zone.name : '';
  ui.name.textContent = info.name;
  ui.exits.textContent = describeExits(info.exits);
  const room = atlas.enter(info, from);
  if (room) {
    here = room;
    setNote('');
    saveSoon();
  } else {
    here = null;
    setNote('These rooms look alike: the map cannot place this one.');
  }
  view.show(atlas, here);
  showLevel();
  walked(room ? room.num : null);
}

function showLevel() {
  ui.mapEmpty.hidden = view.part !== null;
  ui.level.textContent = '';
  if (here) {
    ui.level.textContent = here.z === 0 ? 'Level 0' : `Level ${here.z > 0 ? '+' : '−'}${Math.abs(here.z)}`;
  }
}

function vitals(v) {
  if (!v || typeof v !== 'object') return;
  ui.vitals.hidden = false;
  for (const [id, now, max] of [['v-hp', v.hp, v.maxhp], ['v-mana', v.mana, v.maxmana], ['v-move', v.move, v.maxmove]]) {
    if (!Number.isFinite(now) || !Number.isFinite(max)) continue;
    const meter = $(id);
    const top = Math.max(1, max);
    const part = Math.min(1, Math.max(0, now / top));
    meter.setAttribute('aria-valuenow', String(now));
    meter.setAttribute('aria-valuemax', String(top));
    meter.setAttribute('aria-valuetext', `${now} of ${max}`);
    meter.querySelector('.vital-fill').style.setProperty('--part', String(part));
    meter.querySelector('.vital-value').textContent = `${now}/${max}`;
    meter.classList.toggle('low', part < 0.25);
  }
}

// Walking to a room picked on the map: one step at a time, each checked on arrival.
let walk = null;
function walkTo(target) {
  stopWalking('');
  if (!here || !open) return;
  if (target === here.num) return;
  const steps = atlas.path(here.num, target, WALK_MAX);
  const room = atlas.rooms.get(target);
  if (!steps) {
    setNote(`No way to ${room ? room.name : 'there'} that you know of.`);
    return;
  }
  walk = { target, name: room.name, steps, at: 0, from: null, expect: null, timer: null };
  step();
}
function step() {
  const dir = walk.steps[walk.at];
  const from = atlas.rooms.get(here.num);
  walk.from = from.num;
  walk.expect = from.exits[dir]?.to;
  setNote(`Walking to ${walk.name}: ${walk.steps.length - walk.at} to go. Escape stops.`);
  send(WORDS[dir], true);
  clearTimeout(walk.timer);
  walk.timer = setTimeout(() => stopWalking('Stopped walking: the way did not open.'), WALK_STEP_WAIT);
}
function walked(num) {
  if (!walk || num === walk.from) return; // the same room again: a door, a light
  if (num === null || num !== walk.expect) {
    stopWalking('Stopped walking: this is not where that exit led before.');
    return;
  }
  walk.at++;
  if (num === walk.target || walk.at >= walk.steps.length) stopWalking('');
  else step();
}
function stopWalking(why) {
  if (!walk) return;
  clearTimeout(walk.timer);
  walk = null;
  setNote(why);
}

// The connection.
let socket = null;
let open = false;
let gmcpOn = false; // the game agreed to GMCP on this connection
let echo = true;

function setStatus(text, state) {
  ui.status.textContent = text;
  ui.status.dataset.state = state;
}

function setConnected(on) {
  ui.command.disabled = !on;
  ui.prompt.querySelector('.send').disabled = !on;
  ui.command.placeholder = on ? '' : 'Not connected';
  if (on) ui.command.focus();
}

function send(line, fromMap = false) {
  if (!open) return;
  if (!fromMap) stopWalking('');
  socket.send(`L${line}`);
  screen.echo(echo ? line : '', echo ? 'echo' : 'echo hidden');
}

function sendGmcp(message) {
  if (open && gmcpOn) socket.send(`G${message}`);
}

// Ask the game for everything again, now or once ASK_AGAIN has passed since the last time:
// a player can write tw's line too, and must not make this page ask without end.
let asked = -Infinity;
let askTimer = null;
function askAgain() {
  if (askTimer) return;
  const wait = asked + ASK_AGAIN - performance.now();
  if (wait > 0) {
    askTimer = setTimeout(() => {
      askTimer = null;
      askAgain();
    }, wait);
    return;
  }
  asked = performance.now();
  sendGmcp(SUPPORTS);
}

function gmcp(body) {
  screen.login = false; // the game sends these about a character in play only
  const space = body.indexOf(' ');
  const name = (space < 0 ? body : body.slice(0, space)).toLowerCase();
  let data = null;
  if (space >= 0) {
    try {
      data = JSON.parse(body.slice(space + 1));
    } catch {
      return;
    }
  }
  if (name === 'char.name') setCharacter(data?.name);
  else if (name === 'room.info') roomInfo(data);
  else if (name === 'char.vitals') vitals(data);
}

function setEcho(on) {
  echo = on;
  ui.command.type = on ? 'text' : 'password';
  ui.command.value = '';
  ui.prompt.classList.toggle('secret', !on);
  ui.commandLabel.textContent = on ? 'Command' : 'Password (not shown, not kept)';
  ui.command.placeholder = on ? '' : 'Password';
  typed.reset();
}

function connect() {
  const key = token();
  if (keyed && !key) {
    setStatus('No key', 'ended');
    screen.note('Open the address that tw web printed: it ends with #k= and a key.');
    return;
  }
  ui.reconnect.hidden = true;
  leaveGame();
  screen.login = true;
  gmcpOn = false;
  setStatus('Connecting…', 'connecting');
  // A public page is https, and who may play was settled before it was served.
  socket = new WebSocket(keyed ? `ws://${location.host}/ws?k=${key}` : `wss://${location.host}/ws`);
  let ended = '';
  socket.addEventListener('open', () => {
    open = true;
    setStatus('Connected', 'open');
    setConnected(true);
  });
  socket.addEventListener('message', (event) => {
    if (typeof event.data !== 'string' || event.data === '') return;
    const body = event.data.slice(1);
    switch (event.data[0]) {
      case 'T': screen.write(body); break;
      case 'G': gmcp(body); break;
      case 'S':
        gmcpOn = true;
        sendGmcp('Core.Hello {"client":"tw web","version":"1"}');
        sendGmcp(SUPPORTS);
        break;
      case 'E': setEcho(body === '1'); break;
      case 'X': ended = body; break;
      default: break;
    }
  });
  socket.addEventListener('close', () => {
    open = false;
    stopWalking('');
    if (saveTimer) save();
    setEcho(true);
    const why = ended || (keyed ? 'The connection to tw web closed.'
      : 'The connection closed. If it does not come back, reload the page to sign in again.');
    screen.note(why);
    setStatus('Not connected', 'ended');
    setConnected(false);
    ui.reconnect.hidden = false;
    ui.reconnect.focus();
  });
}
ui.reconnect.addEventListener('click', () => {
  screen.note('Connecting again…');
  connect();
});

// The command line, with its history (passwords are never kept).
const typed = {
  lines: [],
  at: 0,
  draft: '',
  reset() {
    this.at = this.lines.length;
    this.draft = '';
  },
  add(line) {
    if (line.trim() !== '' && this.lines[this.lines.length - 1] !== line) {
      this.lines.push(line);
      if (this.lines.length > HISTORY_MAX) this.lines.shift();
    }
    this.reset();
  },
  move(by, current) {
    if (this.at === this.lines.length) this.draft = current;
    this.at = Math.min(this.lines.length, Math.max(0, this.at + by));
    return this.at === this.lines.length ? this.draft : this.lines[this.at];
  },
};

ui.prompt.addEventListener('submit', (event) => {
  event.preventDefault();
  const line = ui.command.value;
  if (echo) typed.add(line);
  ui.command.value = '';
  send(line);
  screen.toEnd();
});
ui.command.addEventListener('keydown', (event) => {
  if (!echo) return;
  if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
    event.preventDefault();
    ui.command.value = typed.move(event.key === 'ArrowUp' ? -1 : 1, ui.command.value);
    const end = ui.command.value.length;
    ui.command.setSelectionRange(end, end);
  } else if (event.key === 'Escape') {
    if (walk) stopWalking('Stopped walking.');
    else ui.command.value = '';
  }
});

// Typing anywhere but in a field or the map goes to the command line.
document.addEventListener('keydown', (event) => {
  if (event.ctrlKey || event.metaKey || event.altKey || event.key.length !== 1) return;
  const target = event.target;
  if (target === ui.map || target.closest?.('input, textarea, button, select, a')) return;
  ui.command.focus();
});

ui.zoomIn.addEventListener('click', () => view.zoom(1.25));
ui.zoomOut.addEventListener('click', () => view.zoom(0.8));
ui.centre.addEventListener('click', () => view.centre(true));

showMap(localStorage.getItem('tw.map-shown') !== '0');
showLevel();
connect();
