#!/usr/bin/env node
// Real gesture listeners on a surface with browser capture and a manual
// clock. No access to their private state. Spock observes map callbacks.
import { createInterface } from 'node:readline';
import { gestures } from '../web/gestures.js';

const ignoreRelease = process.argv.includes('--ignore-release');
const ignoreFocus = process.argv.includes('--ignore-focus');
const leakTimer = process.argv.includes('--leak-timer');
const pointers = ['Mouse', 'Thumb', 'Finger'];
const held = new Set(), timers = new Set();
let surface, cancel, input, sent, navigated;

globalThis.setTimeout = callback => { timers.add(callback); return callback; };
globalThis.clearTimeout = callback => {
  if (!leakTimer || input !== 'Clear') timers.delete(callback);
};

function reset() {
  held.clear();
  timers.clear();
  surface = Object.assign(new EventTarget(), {
    ownerDocument: new EventTarget(),
    setPointerCapture: id => held.add(id),
    hasPointerCapture: id => held.has(id),
    releasePointerCapture: id => held.delete(id),
  });
  cancel = gestures(surface, {
    hit: () => input === 'Replaced' ? 'new room' : 'room',
    drag: () => sent.push('Pan'),
    pinch: () => sent.push('Zoom'),
    activate: (_, mouse) => sent.push(mouse ? 'Walk' : 'Inspect'),
  });
}

function pointer(p, type, offset, button = 0) {
  const id = pointers.indexOf(p);
  surface.dispatchEvent(Object.assign(new Event(type), {
    pointerId: id, pointerType: p === 'Mouse' ? 'mouse' : 'touch',
    clientX: 100 + 50 * id + offset, clientY: 100, button,
  }));
}

const actions = {
  press(p, right) { input = 'Down'; pointer(p, 'pointerdown', 0, right ? 2 : 0); },
  motion(p, small) { input = 'Move'; pointer(p, 'pointermove', small ? 5 : 6); },
  release(p, end) {
    input = end;
    const type = { Lost: 'lostpointercapture', Abort: 'pointercancel' }[end] ?? 'pointerup';
    pointer(p, type, end === 'Far' && !ignoreRelease ? 6 : 5);
    held.delete(pointers.indexOf(p)); // implicit browser release
  },
  hold() {
    input = 'Hold';
    for (const fire of [...timers]) {
      timers.delete(fire);
      fire();
    }
  },
  focus(inside) {
    input = 'Focus';
    const page = surface.ownerDocument;
    page.activeElement = inside ? surface : null;
    if (!ignoreFocus || !held.has(0)) page.dispatchEvent(new Event('focusin'));
  },
  clear() { input = 'Clear'; cancel(); },
};

function answer({ op, action, args }) {
  input = 'Clear';
  sent = [];
  if (op === 'reset') reset();
  else actions[action.split('::').pop()](...args);
  navigated = held.size > 0 && (navigated || held.size === 2 || sent.includes('Pan'));
  const state = { held: [...held].map(id => pointers[id]), navigated, waiting: timers.size > 0, input, sent };
  return op === 'reset' ? { state } : { outcome: 'took', state };
}

for await (const line of createInterface({ input: process.stdin })) {
  const request = JSON.parse(line);
  if (request.op === 'quit') break;
  process.stdout.write(JSON.stringify(answer(request)) + '\n');
}
