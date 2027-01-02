// Browser boundaries shared by the page tests and the visit recording.
// Tests restore globals on exit. The recorder owns a process for one run.
import assert from 'node:assert/strict';
import { Atlas, MapView } from '../web/map.js';
import { Miniature } from '../web/miniature.js';
import { CharacterSheet } from '../web/character.js';
import { Trail, Walker } from '../web/walk.js';
import { Panels } from '../web/panels.js';
import { Visit } from '../web/visit.js';

class Observer { observe() {} }

export function browser(t, values) {
  for (const [key, stub] of Object.entries({ ResizeObserver: Observer, ...values })) {
    if (globalThis[key] === stub) continue;
    const previous = Object.getOwnPropertyDescriptor(globalThis, key);
    globalThis[key] = stub;
    t?.after(() => previous ? Object.defineProperty(globalThis, key, previous) : delete globalThis[key]);
  }
}

// A street of `length` rooms from west to east, from room 1 on, each in the zone that
// `zones` gives for its number, or in Town.
export function street(length, zones = {}, more = {}) {
  const atlas = new Atlas();
  for (let num = 1; num <= length; num++) {
    const exits = { ...(num > 1 && { w: { to: num - 1 } }), ...(num < length && { e: { to: num + 1 } }), ...more[num] };
    atlas.enter({ num, name: `R${num}`, zone: { num: 0, name: zones[num] ?? 'Town' }, exits }, num - 1 || null);
  }
  return atlas;
}

// Record what the real map paints, with the pointer over a chosen room. Only
// the browser supplies layout, hit testing and pointer capture.
export function drawing(t, callbacks, hit) {
  const ink = [];
  const room = (num) => ink.find((node) => node.dataset.num === String(num));
  const node = () => ({
    dataset: {}, style: {}, children: [], classList: { toggle() {} },
    setAttribute(name, value) {
      if (name === 'data-num') this.dataset.num = value;
      else this[name] = value;
    },
    append(child) { this.children.push(child); ink.push(child); },
    replaceChildren() { this.children.length = ink.length = 0; },
    closest() { return this; },
    querySelector() { return null; },
  });
  const svg = Object.assign(new EventTarget(), node(), {
    contains: (element) => ink.includes(element),
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 360, height: 240 }),
    setPointerCapture() {},
  });
  const page = Object.assign(new EventTarget(), {
    defaultView: new EventTarget(), createElementNS: node, elementFromPoint: () => room(hit),
  });
  svg.ownerDocument = page;
  browser(t, { document: page });
  const view = new MapView(Object.assign(new EventTarget(), node()), svg, callbacks);
  return { view, ink, room };
}

export const frame = (width = 95, height = width) => ({ width, height, data: new Uint8ClampedArray(width * height * 4) });
export const camera = { yaw: 0.5, tilt: 0.64, zoom: 1 };

// The browser delivers a queued frame only when the test asks for it.
export function frames(t) {
  let pending = null;
  browser(t, {
    window: { devicePixelRatio: 1 },
    requestAnimationFrame: draw => { assert.equal(pending, null); pending = draw; return 42; },
    cancelAnimationFrame: id => { if (id === 42) pending = null; },
  });
  const canvas = Object.assign(new EventTarget(), {
    clientWidth: 32, clientHeight: 32,
    getContext: () => ({ createImageData: frame, putImageData() {} }),
    setPointerCapture() {}, hasPointerCapture() { return false; },
  });
  const flush = () => { const draw = pending; pending = null; draw(); };
  return { canvas, flush, get pending() { return pending; } };
}

export function visiting(t, length = 3, hit) {
  const { view: map } = drawing(t, undefined, hit);
  const clock = frames(t);
  const scene = new Miniature(clock.canvas, camera);
  const elements = new Map();
  document.getElementById = id => {
    if (!elements.has(id)) elements.set(id, Object.assign(new EventTarget(), {
      close() {}, replaceChildren() {}, getContext() { return null; },
    }));
    return elements.get(id);
  };
  const sheet = new CharacterSheet();
  const lines = [];
  const walker = new Walker({ send: line => lines.push(line), say() {} });
  t?.after(() => walker.stop(''));
  let atlas = street(length);
  const visit = new Visit({
    map, sheet, scene, walker, trail: new Trail(),
    renderView() {}, onArrival() {}, onIdentity() {},
  });
  const page = new Panels({
    playing() {}, send() {},
    character(name, previous) {
      if (name && previous && name !== previous) atlas = street(length);
      visit.identify(name, atlas);
    },
    appearance: data => visit.appearance(data),
    room: data => visit.arrive(data),
    died: num => visit.died(num),
  });
  const send = line => page.receive('G' + line);
  const identify = (name = 'Era') => send('Char.Name ' + JSON.stringify({ name }));
  const arrive = (num = 1) => send('Room.Info ' + JSON.stringify({
    num, name: 'Field', exits: atlas.rooms.get(num).exits, terrain: { type: 'field', outdoors: true },
    sky: { light: 'dusk', weather: 'rain' },
  }));
  const dress = () => send('Char.Appearance {"equipment":{"6":"helmet"},"states":["HASTE"],"effects":[],"more":false}');
  return { visit, map, get atlas() { return atlas; }, sheet, scene, clock, walker, lines, send, identify, arrive, dress };
}
