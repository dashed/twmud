// The page: one game through `tw web`'s WebSocket, the text, the points and the map.
//
// Messages from tw web begin with one letter: T game text, G a GMCP message, S the game
// agreed to GMCP, E0 or E1 the game turned its echo off or on (off: a password is being
// typed), X the game ended and why. Messages to it: L a line typed, G a GMCP message.

import { keyed } from './access.js';
import { Screen } from './text.js';
import { Atlas, Memory, MapView, WORDS, DIRECTIONS, NOTE_MAX } from './map.js';
import { Trail, Walker } from './walk.js';

const HISTORY_MAX = 200;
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
  marks: $('place-marks'),
  edit: $('place-edit'),
  note: $('place-note'),
  offer: $('offer'),
  offerText: $('offer-text'),
  offerThere: $('offer-there'),
  offerAnywhere: $('offer-anywhere'),
  offerNo: $('offer-no'),
  details: $('details'),
  detailsName: $('details-name'),
  detailsClose: $('details-close'),
  detailsNote: $('details-note'),
  detailsDanger: $('details-danger'),
  detailsWays: $('details-ways'),
  detailsWalk: $('details-walk'),
  map: $('map'),
  svg: $('map-svg'),
  mapEmpty: $('map-empty'),
  place: $('map-place'),
  level: $('map-level'),
  levelDown: $('level-down'),
  levelUp: $('level-up'),
  floors: $('floors'),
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
    // The first choice of the game's menu.
    if (line === '0] Exit from Thieves World.') outOfPlay();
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
const view = new MapView(ui.map, ui.svg, {
  onPick: (num) => walkTo(num),
  onDetails: (num) => showDetails(num),
  onView: () => showPlace(),
});
const trail = new Trail();
const walker = new Walker({
  send: (line) => send(line, true),
  say: setNote,
  forgot: () => changed(),
});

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
  closeDetails();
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
  closeOffer();
  closeDetails();
  document.title = "Thieves' World";
  atlas = new Atlas();
  view.clear();
  showPlace();
  showMarks();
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
    showPlace();
    showMarks();
    walker.arrived(null);
    return;
  }
  ui.zone.textContent = typeof info.zone?.name === 'string' ? info.zone.name : '';
  ui.name.textContent = info.name;
  ui.exits.textContent = describeExits(info.exits);
  // Before the room is placed: this can tell an exit where it leads.
  const way = from === null || from === info.num || walker.active ? null : trail.moved(atlas, from, info.num);
  const room = atlas.enter(info, from);
  if (room) {
    if (room !== here) setNote('');
    here = room;
    if (way) found(way);
    saveSoon();
  } else {
    here = null;
    setNote('These rooms look alike: the map cannot place this one.');
  }
  view.show(atlas, here);
  showPlace();
  showMarks();
  walker.arrived(room ? room.num : null);
}

// The map was changed by the player, or by what the page found out.
function changed() {
  view.draw();
  showPlace();
  showMarks();
  if (!ui.details.hidden) fillDetails();
  saveSoon();
}

// What the map shows: which part of it, and which level.
function showPlace() {
  const shown = view.part !== null;
  ui.mapEmpty.hidden = shown;
  ui.level.textContent = !shown ? '' : view.level === 0 ? 'Level 0' : `Level ${view.level > 0 ? '+' : '−'}${Math.abs(view.level)}`;
  const levels = shown && atlas.levels(view.part).length > 1;
  for (const [button, by] of [[ui.levelUp, 1], [ui.levelDown, -1]]) {
    button.hidden = !levels;
    button.disabled = view.next(by) === null;
  }
  ui.floors.hidden = !levels;
  // A coach's stops are a part each: one room is nothing to look at.
  const places = shown ? atlas.places().filter(({ part, rooms }) => rooms > 1 || part === here?.part || part === view.part) : [];
  ui.place.hidden = places.length < 2;
  if (ui.place.hidden) return;
  const options = places.map(({ part, rooms, name }) => {
    const option = document.createElement('option');
    option.value = String(part);
    option.textContent = `${part === here?.part ? 'You are here: ' : ''}${name} (${rooms === 1 ? '1 room' : `${rooms} rooms`})`;
    return option;
  });
  ui.place.replaceChildren(...options);
  ui.place.value = String(view.part);
}

// The player's marks on the room that the character is in.
function showMarks() {
  ui.edit.hidden = !here;
  ui.marks.hidden = !here || (!here.danger && here.note === '');
  ui.marks.replaceChildren();
  if (ui.marks.hidden) return;
  if (here.danger) {
    const danger = document.createElement('span');
    danger.className = 'place-danger';
    danger.textContent = here.note === '' ? 'Dangerous' : 'Dangerous: ';
    ui.marks.append(danger);
  }
  ui.marks.append(here.note);
}

// The details of a room on the map: the player's marks, and its ways.
function showDetails(num) {
  if (!atlas.rooms.has(num)) return;
  view.pick(num);
  ui.details.hidden = false;
  fillDetails();
}
function fillDetails() {
  const room = atlas.rooms.get(view.picked);
  if (!room) {
    closeDetails();
    return;
  }
  ui.detailsName.textContent = room.name;
  if (ui.detailsNote.value !== room.note) ui.detailsNote.value = room.note;
  ui.detailsDanger.checked = room.danger;
  ui.detailsWalk.hidden = room === here;
  const forget = (text, drop) => {
    const item = document.createElement('li');
    const words = document.createElement('span');
    words.textContent = text;
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'button';
    button.textContent = 'Forget';
    button.addEventListener('click', () => {
      drop();
      changed();
      ui.detailsClose.focus();
    });
    item.append(words, button);
    return item;
  };
  const ways = room.ways.map(({ line, to }) => {
    const there = atlas.rooms.get(to)?.name ?? 'a room that is not on the map';
    return forget(line === '' ? `Carries you on to ${there}` : `“${line}” leads to ${there}`, () => atlas.dropWay(room.num, line));
  });
  if (atlas.recall?.to === room.num) ways.push(forget(`“${atlas.recall.line}” leads here from anywhere`, () => atlas.dropRecall()));
  ui.detailsWays.replaceChildren(...ways);
}
function closeDetails() {
  if (ui.details.hidden) return;
  ui.details.hidden = true;
  view.pick(null);
}
function mark(marks) {
  const room = atlas.rooms.get(view.picked);
  if (!room) return;
  Object.assign(room, marks);
  walker.marked();
  changed();
}

// The character left the game.
function outOfPlay() {
  walker.stop('');
  trail.left();
  here = null;
}

// The game says so of a death, and tells the room of it first. In a maze it has no number.
function died(num) {
  const room = atlas.died(num);
  if (!room) return;
  changed();
  setNote(`${room.name} is marked as dangerous: you died there.`);
}

// The player came to a room by a way that the map did not know. A room that carries them on
// is remembered; a command may cost something, or lead elsewhere next time, so the player
// says whether the map may type it again.
let offered = null;
const refused = new Set();
function found(way) {
  if (way.line === '') {
    atlas.addWay(way.from, way.line, way.to);
    setNote(`${atlas.rooms.get(way.from).name} carried you here: the map remembers.`);
    return;
  }
  if (refused.has(`${way.from} ${way.line}`)) return;
  offered = way;
  ui.offerText.textContent = `“${way.line}” brought you here from ${atlas.rooms.get(way.from).name}. May the map use it to walk?`;
  ui.offer.hidden = false;
}
function closeOffer() {
  offered = null;
  ui.offer.hidden = true;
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

function walkTo(num) {
  if (here && open) walker.start(atlas, here.num, num);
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
  if (!fromMap) {
    walker.stop('');
    if (echo) trail.typed(line);
  }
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
  if (name === 'char.name') {
    // The first message about a character who enters the game, perhaps in another room.
    here = null;
    setCharacter(data?.name);
  }
  else if (name === 'room.info') roomInfo(data);
  else if (name === 'char.died') died(data?.num);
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
    walker.stop('');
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
  } else if (event.key === 'Escape' && !walker.active) {
    ui.command.value = '';
  }
});
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') walker.stop('Stopped walking.');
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
ui.centre.addEventListener('click', () => view.follow());
ui.levelUp.addEventListener('click', () => view.look(view.part, view.next(1)));
ui.levelDown.addEventListener('click', () => view.look(view.part, view.next(-1)));
function showFloors(shown) {
  ui.floors.setAttribute('aria-pressed', String(shown));
  localStorage.setItem('tw.map-floors', shown ? '1' : '0');
  view.showFloors(shown);
}
ui.floors.addEventListener('click', () => showFloors(!view.floors));
showFloors(localStorage.getItem('tw.map-floors') !== '0');
ui.place.addEventListener('change', () => view.look(Number(ui.place.value)));

ui.edit.addEventListener('click', () => {
  if (!here) return;
  showDetails(here.num);
  ui.detailsNote.focus();
});
ui.detailsNote.maxLength = NOTE_MAX;
ui.detailsNote.addEventListener('input', () => mark({ note: ui.detailsNote.value }));
ui.detailsDanger.addEventListener('change', () => mark({ danger: ui.detailsDanger.checked }));
ui.detailsWalk.addEventListener('click', () => walkTo(view.picked));
function leaveDetails() {
  closeDetails();
  (ui.edit.hidden ? ui.map : ui.edit).focus();
}
ui.detailsClose.addEventListener('click', leaveDetails);
ui.details.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && !walker.active) leaveDetails();
  if (event.key === 'Enter' && event.target === ui.detailsNote) {
    event.preventDefault(); // or it presses the button that gets the focus
    leaveDetails();
  }
});

ui.offerThere.addEventListener('click', () => {
  if (offered && atlas.addWay(offered.from, offered.line, offered.to)) changed();
  closeOffer();
});
ui.offerAnywhere.addEventListener('click', () => {
  if (offered && atlas.setRecall(offered.line, offered.to)) {
    setNote(`From now on the map types “${offered.line}” when no other way leads somewhere.`);
    changed();
  }
  closeOffer();
});
ui.offerNo.addEventListener('click', () => {
  if (offered) refused.add(`${offered.from} ${offered.line}`);
  closeOffer();
});

showMap(localStorage.getItem('tw.map-shown') !== '0');
showPlace();
connect();
