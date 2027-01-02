// One game through tw web. Server-Sent Events bring the game to this page.
//
// Messages from tw web begin with one letter: T game text, G a GMCP message, S the game
// agreed to GMCP, E0 or E1 the game turned its echo off or on (off: a password is being
// typed), X the game ended and why. Messages to it: L a line typed, G a GMCP message.

import { keyed } from './access.js';
import { gameStream } from './stream.js';
import { Screen } from './text.js';
import { mapStyle, mapStyles } from './styles.js';
import { Atlas, Memory, MapView, NOTE_MAX } from './map.js';
import { describeSky, describeTerrain, showSky } from './scenery.js';
import { motionSettings } from './motion.js';
import { Miniature } from './miniature.js';
import { CharacterSheet } from './character.js';
import { effectCue } from './effects.js';
import { Visit } from './visit.js';
import { Trail, Walker } from './walk.js';
import { connectPanels, describeExits, describeRoom, meters } from './panels.js';
import { bindWikiLinks, configureWikiAnchor, topicHref, wikiSearchHref } from './wiki-links.js';

const HISTORY_MAX = 200;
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
  reconnect: $('reconnect'),
  theme: $('theme'),
  themeName: $('theme-name'),
  toggleMap: $('toggle-map'),
  vitals: $('vitals'),
  location: document.querySelector('.place'),
  zone: $('place-zone'),
  name: $('place-name'),
  exits: $('place-exits'),
  marks: $('place-marks'),
  edit: $('place-edit'),
  note: $('place-note'),
  stop: $('stop'),
  offer: $('offer'),
  offerText: $('offer-text'),
  offerThere: $('offer-there'),
  offerAnywhere: $('offer-anywhere'),
  offerNo: $('offer-no'),
  details: $('details'),
  detailsZone: $('details-zone'),
  detailsName: $('details-name'),
  detailsTerrain: $('details-terrain'),
  detailsSky: $('details-sky'),
  detailsExits: $('details-exits'),
  detailsClose: $('details-close'),
  detailsNote: $('details-note'),
  detailsDanger: $('details-danger'),
  detailsWays: $('details-ways'),
  detailsWikiZone: $('details-wiki-zone'),
  detailsWalk: $('details-walk'),
  map: $('map'),
  roomView: $('room-view'),
  diorama: $('diorama'),
  model: $('room-model'),
  north: $('north'),
  expand: $('expand'),
  svg: $('map-svg'),
  mapEmpty: $('map-empty'),
  tools: $('map-tools'),
  layers: $('layers'),
  options: $('options'),
  optionsClose: $('options-close'),
  optionsLevel: $('options-level'),
  parts: $('parts'),
  place: $('map-place'),
  room: $('map-room'),
  levels: $('levels'),
  level: $('map-level'),
  levelDown: $('level-down'),
  levelUp: $('level-up'),
  floorSetting: $('floor-setting'),
  floors: $('floors'),
  styles: $('map-styles'),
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
const THEME_WORDS = { auto: 'Auto', dark: 'Dark', light: 'Light' };
function setTheme(theme) {
  if (!THEMES.includes(theme)) theme = 'auto';
  if (theme === 'auto') delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
  ui.themeName.textContent = THEME_WORDS[theme];
  ui.theme.title = theme === 'auto' ? 'Auto colours follow the system' : THEME_WORDS[theme] + ' colours';
  ui.theme.setAttribute('aria-label', ui.theme.title);
  localStorage.setItem('tw.theme', theme);
}
setTheme(localStorage.getItem('tw.theme'));
ui.theme.addEventListener('click', () => {
  const now = localStorage.getItem('tw.theme') || 'auto';
  setTheme(THEMES[(THEMES.indexOf(now) + 1) % THEMES.length]);
});

// On phones the keyboard can cover the layout viewport. Keep the command line
// and the bottom of an open sheet in the visible area, without fighting page zoom.
const viewport = window.visualViewport;
function fitKeyboard() {
  const covered = viewport.scale === 1 && viewport.height < innerHeight;
  ui.app.style.setProperty('--play-height', covered ? `${viewport.height}px` : '');
}
if (viewport) {
  viewport.addEventListener('resize', fitKeyboard);
  fitKeyboard();
}

// The game text.
const screen = new Screen(ui.output, {
  onLine: (line) => {
    // tw's own line after a rewind: the game has moved, so ask it for everything again.
    if (/^\*\*\* (went back |undone: )/.test(line)) askAgain();
    // The first choice of the game's menu.
    if (line === '0] Exit from Thieves World.' && visit.active) identify();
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
let atlas = new Atlas();
let saveTimer = null;
const sheet = new CharacterSheet();
const roomView = new Miniature(ui.model, {
  yaw: 0.5,
  tilt: 0.64,
  onTurn: ({ yaw, tilt }) => {
    const angle = Math.atan2(Math.sin(yaw), Math.cos(yaw) * Math.sin(tilt));
    ui.north.querySelector('svg').style.transform = 'rotate(' + angle + 'rad)';
  },
});
const onStep = motionSettings(localStorage, roomView, sheet.view);
const view = new MapView(ui.map, ui.svg, {
  onPick: (num) => { if (!walk(num)) showDetails(num); },
  onDetails: showDetails,
  onStep,
  onView: showPlace,
});
const trail = new Trail();
const walker = new Walker({
  send: (line) => send(line, true),
  say: setNote,
  forgot: () => changed(),
});

const visit = new Visit({
  map: view, sheet, scene: roomView, walker, trail, renderView, onArrival, onIdentity,
}, localStorage.getItem('tw.map-shown') !== '0');

const activeView = () => visit.inRoom ? ui.model : ui.map;

// Keep the atlas in place under the room. These controls reflect the
// visit, including changes while a native dialog has focus.
function renderView(previous, plan) {
  const { shown, inRoom, expanded, here } = visit;
  const hadFocus = ui.diorama.contains(document.activeElement);
  const cue = here && effectCue(sheet.report);
  if (cue) ui.map.style.setProperty('--effect', cue);
  else ui.map.style.removeProperty('--effect');
  ui.app.classList.toggle('no-map', !shown);
  ui.toggleMap.setAttribute('aria-expanded', String(shown));
  ui.app.classList.toggle('expanded', expanded);
  ui.expand.setAttribute('aria-expanded', String(expanded));
  ui.expand.title = (expanded ? 'Done viewing ' : 'Expand ') + (inRoom ? '3D room' : 'map');
  ui.expand.setAttribute('aria-label', ui.expand.title);
  ui.expand.setAttribute('aria-controls', inRoom ? 'diorama' : 'map');
  ui.roomView.hidden = !visit.canInspect;
  ui.map.inert = inRoom;
  ui.diorama.hidden = !inRoom;
  ui.layers.hidden = inRoom;
  ui.roomView.querySelector('span').textContent = inRoom ? 'Map' : '3D';
  ui.roomView.title = inRoom ? 'Return to map' : 'View current room in 3D';
  ui.roomView.setAttribute('aria-label', ui.roomView.title);
  ui.centre.title = inRoom ? 'Reset camera' : 'Back to your character';
  ui.centre.setAttribute('aria-label', ui.centre.title);
  if (plan) {
    ui.diorama.dataset.scene = plan.land;
    showSky(ui.diorama, plan.sky);
    ui.model.setAttribute('aria-label', here.name + ' in 3D');
  } else if (previous.inRoom) {
    delete ui.diorama.dataset.scene;
    showSky(ui.diorama, null);
    ui.model.setAttribute('aria-label', 'Current room');
  }
  if (expanded !== previous.expanded) {
    (expanded ? activeView() : ui.expand).focus({ preventScroll: true });
  } else if (shown && inRoom !== previous.inRoom && (inRoom || hadFocus)) {
    activeView().focus({ preventScroll: true });
  }
}
ui.toggleMap.addEventListener('click', () => {
  visit.toggleMap();
  localStorage.setItem('tw.map-shown', visit.shown ? '1' : '0');
});
ui.expand.addEventListener('click', () => visit.toggleExpanded());

function save(character = panels?.name) {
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
  try { sessionStorage.setItem('tw.room', visit.inRoom ? '1' : '0'); } catch { /* Optional. */ }
});

// The stored map belongs to its owner across visits. Replace it on a
// change of character and always start with a clean live view.
function identify(character = '', previous = null) {
  if (character && character !== previous) {
    if (saveTimer) save(previous);
    refused.clear();
    atlas = memory.load(character);
  }
  visit.identify(character, atlas);
}

function onIdentity(character) {
  ui.vitals.hidden = true;
  closeOffer();
  ui.details.close();
  ui.options.close();
  roomLabel();
  showMarks();
  setNote('');
  document.title = character ? character + " · Thieves' World" : "Thieves' World";
}

function setNote(text) {
  ui.note.textContent = text;
  ui.stop.hidden = !walker.active;
}

function roomLabel(info) {
  const { zone, name, exits } = describeRoom(info);
  ui.zone.textContent = zone;
  ui.name.textContent = info === undefined && visit.active ? 'Waiting for room information…' : name;
  ui.exits.textContent = exits;
  ui.location.hidden = info === undefined && view.part === null;
}

function onArrival(info, before, way) {
  roomLabel(info);
  if (restoreRoom && visit.canInspect && visit.shown && !visit.inRoom) visit.toggleRoom();
  restoreRoom = false;
  if (visit.here) {
    if (visit.here !== before) setNote('');
    if (way) found(way);
    saveSoon();
  } else {
    setNote(info ? 'These rooms look alike: the map cannot place this one.' : '');
  }
  showMarks();
}

// The map was changed by the player, or by what the page found out.
function changed() {
  view.draw();
  showPlace();
  showMarks();
  saveSoon();
}

// What the map shows: which part of it, and which level.
function showPlace() {
  const shown = view.part !== null;
  ui.mapEmpty.hidden = shown;
  ui.tools.hidden = !shown;
  ui.expand.hidden = !shown;
  ui.centre.disabled = !visit.here;
  const levels = shown && atlas.levels(view.part).length > 1;
  ui.level.textContent = !levels ? '' : view.level === 0 ? 'Level 0' : `Level ${view.level > 0 ? '+' : '−'}${Math.abs(view.level)}`;
  ui.layers.setAttribute('aria-label', levels ? `Map options, ${ui.level.textContent}` : 'Map options');
  if (ui.details.open) fillDetails();
  if (ui.options.open) fillOptions(levels);
}

// Keep long lists out of both the map and its pan/zoom path.
function fillOptions(levels) {
  const { here } = visit;
  ui.levels.hidden = ui.floorSetting.hidden = !levels;
  ui.optionsLevel.textContent = ui.level.textContent;
  for (const [button, by] of [[ui.levelUp, 1], [ui.levelDown, -1]]) {
    button.disabled = view.next(by) === null;
  }
  // A coach's stops are a part each: one room is nothing to look at.
  const places = atlas.places().filter(({ part, rooms }) => rooms > 1 || part === here?.part || part === view.part);
  ui.parts.hidden = places.length < 2;
  const options = places.map(({ part, rooms, name }) => {
    const option = document.createElement('option');
    option.value = String(part);
    option.textContent = `${part === here?.part ? 'You are here: ' : ''}${name} (${rooms === 1 ? '1 room' : `${rooms} rooms`})`;
    return option;
  });
  ui.place.replaceChildren(...options);
  ui.place.value = String(view.part);
  const rooms = atlas.recent(view.part, view.level);
  ui.room.replaceChildren(new Option('Choose…', ''), ...rooms.map((room) =>
    new Option([room.name, room === here && 'Here', room.danger && 'Dangerous', room.note].filter(Boolean).join(' · '), room.num)));
}

// The player's marks on the room that the character is in.
function showMarks() {
  const { here } = visit;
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
  fillDetails();
  ui.details.showModal();
}
// A keystroke refreshes the map. Leave unchanged text in place so the
// sheet keeps its scroll position and the sky is announced only on change.
function detail(field, text) {
  if (field.textContent !== text) field.textContent = text;
}
function fillDetails() {
  const { here } = visit;
  const room = atlas.rooms.get(view.picked);
  if (!room) {
    ui.details.close();
    return;
  }
  detail(ui.detailsZone, room.zone);
  const zone = room.zone?.trim();
  configureWikiAnchor(ui.detailsWikiZone, zone ? wikiSearchHref(zone) : topicHref('zones'));
  detail(ui.detailsWikiZone, zone ? `Look up ${zone}` : 'Zones');
  detail(ui.detailsName, room.name);
  detail(ui.detailsTerrain, describeTerrain(room.terrain));
  detail(ui.detailsSky, room === here ? describeSky(view.sky) : '');
  detail(ui.detailsExits, describeExits(room.exits));
  if (ui.detailsNote.value !== room.note) ui.detailsNote.value = room.note;
  ui.detailsDanger.checked = room.danger;
  ui.detailsWalk.hidden = !here || room === here;
  ui.detailsWalk.disabled = room.danger || !panels?.open;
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
function mark(marks) {
  const room = atlas.rooms.get(view.picked);
  if (!room) return;
  Object.assign(room, marks);
  walker.marked();
  changed();
}

// The game says so of a death, and tells the room of it first. In a maze it has no number.
function died(num) {
  const room = visit.died(num);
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
  const bars = visit.active && v ? meters(v) : [];
  ui.vitals.hidden = bars.length !== 3;
  if (ui.vitals.hidden) return;
  for (const { id, now, top, part, low, words, text } of bars) {
    const meter = $(id);
    meter.setAttribute('aria-valuenow', String(now));
    meter.setAttribute('aria-valuemax', String(top));
    meter.setAttribute('aria-valuetext', words);
    meter.querySelector('.vital-fill').style.setProperty('--part', String(part));
    meter.querySelector('.vital-value').textContent = text;
    meter.classList.toggle('low', low);
  }
}

// The connection.
let panels = null;
let echo = true;
let restoreRoom = false;

function setStatus(text, state) {
  ui.status.textContent = text;
  ui.status.dataset.state = state;
}

function setConnected(on, placeholder = 'Not connected', focus = true) {
  ui.command.disabled = !on;
  ui.prompt.querySelector('.send').disabled = !on;
  ui.command.placeholder = on ? (echo ? '' : 'Password') : placeholder;
  if (ui.details.open) fillDetails();
  if (on && focus) ui.command.focus();
}

// A paused page may still inspect its last map, never start a delayed walk.
function walk(num) {
  return panels?.open && visit.walk(num);
}

function send(line, fromMap = false) {
  if (!panels?.open || (fromMap && !visit.here)) return;
  if (!fromMap) {
    walker.stop('');
    if (echo) trail.typed(line);
  }
  panels.line(line);
  screen.echo(echo ? line : '', echo ? 'echo' : 'echo hidden');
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
  panels?.ask();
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
  if (panels && !panels.closed) return;
  const key = token();
  if (keyed && !key) {
    setStatus('No key', 'ended');
    screen.note('Open the address that tw web printed: it ends with #k= and a key.');
    return;
  }
  ui.reconnect.hidden = true;
  if (saveTimer) save();
  panels = null;
  atlas = new Atlas();
  identify();
  screen.login = true;
  setStatus('Connecting…', 'connecting');
  setConnected(false, 'Connecting…');
  let hadFocus = false;
  panels = connectPanels(gameStream(key), {
    open({ restored, echo }) {
      if (restored) {
        try { restoreRoom = sessionStorage.getItem('tw.room') === '1'; } catch { /* Optional. */ }
      }
      setEcho(echo ?? true);
      setStatus('Connected', 'open');
      setConnected(true);
    },
    pause(reason) {
      hadFocus = document.activeElement === ui.command;
      clearTimeout(askTimer);
      askTimer = null;
      walker.stop('');
      trail.left();
      if (!echo) ui.command.value = '';
      setConnected(false, 'Reconnecting…');
      setStatus('Reconnecting…', 'connecting');
      if (reason) screen.note(reason);
    },
    reset() {
      if (saveTimer) save();
      restoreRoom = visit.inRoom;
      identify();
      screen.clear();
      ui.latest.hidden = true;
      screen.note('Some output was missed. Showing recent game text.');
    },
    resume(event) {
      if (event.echo !== undefined && event.echo !== echo) setEcho(event.echo);
      setStatus('Connected', 'open');
      setConnected(true, '', hadFocus);
    },
    end: disconnect,
    text: (text) => screen.write(text),
    echo: setEcho,
    playing: () => { screen.login = false; },
    character: identify,
    appearance: data => visit.appearance(data),
    room: info => visit.arrive(info),
    died,
    vitals,
  });
}

function disconnect(reason) {
  restoreRoom = false;
  clearTimeout(askTimer);
  askTimer = null;
  if (saveTimer) save();
  identify();
  setEcho(true);
  screen.note(reason || (keyed ? 'The connection to tw web closed.'
    : 'The connection closed. If it does not come back, reload the page to sign in again.'));
  setStatus('Not connected', 'ended');
  setConnected(false);
  ui.reconnect.hidden = false;
  ui.reconnect.focus();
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
  if (!panels?.open) return;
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
  if (event.key !== 'Escape' || sheet.dialog.open) return;
  if (walker.active) walker.stop('Stopped walking.');
  else if (ui.options.open || ui.details.open) return;
  else if (visit.expanded) visit.toggleExpanded();
  else if (visit.inRoom && event.target !== ui.command) visit.toggleRoom();
});

// Typing anywhere but in a field or the map goes to the command line.
document.addEventListener('keydown', (event) => {
  if (event.ctrlKey || event.metaKey || event.altKey || event.key.length !== 1) return;
  if (visit.expanded || ui.options.open || ui.details.open || sheet.dialog.open) return;
  const target = event.target;
  if (target === activeView() || target.closest?.('input, textarea, button, select, a')) return;
  ui.command.focus();
});

ui.roomView.addEventListener('click', () => visit.toggleRoom());
ui.north.addEventListener('click', () => roomView.turn(-roomView.camera.yaw));
$('turn-left').addEventListener('click', () => roomView.turn(-Math.PI / 4));
$('turn-right').addEventListener('click', () => roomView.turn(Math.PI / 4));
ui.zoomIn.addEventListener('click', () => (visit.inRoom ? roomView : view).zoomBy(1));
ui.zoomOut.addEventListener('click', () => (visit.inRoom ? roomView : view).zoomBy(-1));
ui.centre.addEventListener('click', () => visit.inRoom ? roomView.reset() : view.follow());
ui.stop.addEventListener('click', () => walker.stop('Stopped walking.'));
ui.layers.addEventListener('click', () => {
  ui.options.showModal();
  showPlace();
});
ui.optionsClose.addEventListener('click', () => ui.options.close());
ui.options.addEventListener('close', () => {
  if (ui.options.open) return;
  ui.place.replaceChildren();
  ui.room.replaceChildren();
});
ui.levelUp.addEventListener('click', () => view.changeLevel(1));
ui.levelDown.addEventListener('click', () => view.changeLevel(-1));
ui.place.addEventListener('change', () => view.look(Number(ui.place.value)));
ui.room.addEventListener('change', () => {
  if (ui.room.value === '') return;
  const room = atlas.rooms.get(Number(ui.room.value));
  if (!room) return;
  ui.options.close();
  view.locate(room);
  showDetails(room.num);
});

ui.floors.checked = localStorage.getItem('tw.map-floors') === '1';
view.showFloors(ui.floors.checked);
ui.floors.addEventListener('change', () => {
  localStorage.setItem('tw.map-floors', ui.floors.checked ? '1' : '0');
  view.showFloors(ui.floors.checked);
});

// The menu and the renderer draw from the same catalogue. An unknown
// stored choice can never select an unregistered painter or CSS class.
const selected = mapStyle(localStorage.getItem('tw.map-style'), localStorage.getItem('tw.map-scenery'));
for (const style of mapStyles) {
  const label = document.createElement('label');
  const input = document.createElement('input');
  input.type = 'radio';
  input.name = 'map-style';
  input.value = style.id;
  input.className = 'visually-hidden';
  input.checked = style === selected;
  input.addEventListener('change', () => {
    if (!input.checked) return;
    localStorage.setItem('tw.map-style', style.id);
    view.setStyle(style.id);
  });
  label.append(input, style.label);
  ui.styles.append(label);
}
view.setStyle(selected.id);

ui.edit.addEventListener('click', () => {
  if (!visit.here) return;
  showDetails(visit.here.num);
  ui.detailsNote.focus();
});
ui.detailsNote.maxLength = NOTE_MAX;
ui.detailsNote.addEventListener('input', () => mark({ note: ui.detailsNote.value }));
ui.detailsDanger.addEventListener('change', () => mark({ danger: ui.detailsDanger.checked }));
const sheetSize = new ResizeObserver(() => {
  if (!ui.details.open) return;
  view.keepSelectionVisible(ui.details.getBoundingClientRect());
  // The keyboard can shrink the sheet after focus. A new exit or weather
  // report can move the editor even when the sheet itself stays the same size.
  if (viewport?.scale === 1 && document.activeElement === ui.detailsNote) {
    ui.detailsNote.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
});
sheetSize.observe(ui.details);
for (const row of ui.details.children) sheetSize.observe(row);
sheetSize.observe(ui.svg);
ui.detailsWalk.addEventListener('click', () => {
  const num = view.picked;
  ui.details.close();
  walk(num);
});
ui.detailsClose.addEventListener('click', () => ui.details.close());
ui.details.addEventListener('close', () => {
  if (ui.details.open) return;
  view.pick(null);
  ui.detailsSky.textContent = '';
  ui.detailsWays.replaceChildren();
  ui.detailsNote.value = '';
  configureWikiAnchor(ui.detailsWikiZone, topicHref('zones'));
  detail(ui.detailsWikiZone, 'Zones');
});
ui.details.addEventListener('keydown', (event) => {
  if (event.key === 'Enter' && event.target === ui.detailsNote) {
    event.preventDefault();
    ui.details.close();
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

bindWikiLinks(document);
renderView({ inRoom: false, expanded: false }, null);
showPlace();
connect();
