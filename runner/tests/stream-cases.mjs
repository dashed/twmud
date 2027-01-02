import assert from 'node:assert/strict';
import { test } from 'node:test';
import { connectPanels } from '../web/panels.js';
import { gameStream } from '../web/stream.js';

const ticket = { session: 'b'.repeat(64), turn: 1 };
const storage = 'tw.session';
const ready = (turn, reset = false, change = {}) =>
  'event: ready\ndata: ' + JSON.stringify({ ...ticket, turn, resumed: turn > 1, reset, ...change }) + '\n\n';
const packet = (id, data) => (id === null ? '' : 'id: ' + id + '\n') + 'data: ' + JSON.stringify(data) + '\n\n';
const flush = () => new Promise(resolve => setImmediate(resolve));

// Controlled HTTP replies ignore abort. A stale completion therefore
// still has a chance to cross the page's attachment boundary.
function transport(t, navigation = 'navigate', saved = null, key = 'a'.repeat(64)) {
  const values = new Map(), pending = new Map(), requests = [], events = [];
  if (saved) values.set(storage, typeof saved === 'string' ? saved : JSON.stringify(saved));
  let now = 0, seq = 0;
  const window = new EventTarget();
  const current = () => JSON.parse(values.get(storage) ?? 'null');
  const stubs = {
    window, performance: { now: () => now, getEntriesByType: () => [{ type: navigation }] },
    sessionStorage: {
      getItem: name => values.get(name) ?? null,
      setItem: (name, value) => values.set(name, value),
      removeItem: name => values.delete(name),
    },
    setTimeout(run, delay) { pending.set(++seq, { at: now + delay, run }); return seq; },
    clearTimeout(id) { pending.delete(id); },
    fetch(path, options) {
      return new Promise((resolve, reject) => {
        let writer;
        const request = {
          path, ...options, stored: current(), reject,
          answer(status) { resolve(new Response(null, { status })); },
          start(mime = 'text/event-stream; charset=utf-8') {
            const stream = new ReadableStream({ start(c) { writer = c; } });
            resolve(new Response(stream, { headers: { 'Content-Type': mime } }));
            return request;
          },
          write(text) { writer.enqueue(typeof text === 'string' ? new TextEncoder().encode(text) : text); },
          end() { writer.close(); },
        };
        requests.push(request);
      });
    },
  };
  for (const [name, value] of Object.entries(stubs)) {
    const before = Object.getOwnPropertyDescriptor(globalThis, name);
    Object.defineProperty(globalThis, name, { value, writable: true, configurable: true });
    t.after(() => before ? Object.defineProperty(globalThis, name, before) : delete globalThis[name]);
  }
  async function tick(milliseconds) {
    await flush();
    const until = now + milliseconds;
    for (;;) {
      const first = [...pending.entries()].sort((a, b) => a[1].at - b[1].at)[0];
      if (!first || first[1].at > until) break;
      pending.delete(first[0]);
      now = first[1].at;
      first[1].run();
      await flush();
    }
    now = until;
  }
  const socket = gameStream(key);
  for (const type of ['open', 'message', 'close', 'pause', 'resume', 'reset']) {
    socket.addEventListener(type, event => events.push([type, event.data ?? event.echo ?? event.reason ?? '']));
  }
  const life = (type, persisted) => window.dispatchEvent(Object.assign(new Event(type), { persisted }));
  return { requests, events, socket, current, tick, pending, values, life };
}

test('stream reads fragmented UTF-8, ends once and ignores an inherited game on fresh navigation', async t => {
  const { requests, events, socket, current, tick, pending, values } = transport(t, 'navigate', ticket);
  await flush();
  const [first] = requests;
  assert.equal(first.path, '/events');
  assert.equal(first.body, '', 'empty POST is explicitly framed');
  assert.deepEqual([first.mode, first.referrerPolicy], ['same-origin', 'same-origin']);
  assert.deepEqual([first.method, first.credentials, first.cache, first.redirect], ['POST', 'same-origin', 'no-store', 'error']);
  assert.equal(first.headers['X-Tw-Key'], 'a'.repeat(64));
  assert.equal(first.headers['X-Tw-Turn'], '1');
  assert.equal(first.headers['X-Tw-Session'], undefined);
  const text = ready(1, true, { echo: false }) + ':ping\n\n' + packet(null, 'TÉowyn\n雪') + packet(null, 'S') + packet(null, 'E0');
  first.start();
  for (const byte of new TextEncoder().encode(text.replaceAll('\n', '\r\n'))) first.write(Uint8Array.of(byte));
  await flush();
  assert.deepEqual(current(), ticket);
  assert.deepEqual(events, [['open', false], ['message', 'TÉowyn\n雪'], ['message', 'S'], ['message', 'E0']]);
  first.write(packet(null, 'XGoodbye') + packet(2, 'Tlate'));
  await tick(90000);
  assert.deepEqual(events.slice(4), [['message', 'XGoodbye'], ['close', 'Goodbye']]);
  assert.equal(values.size, 0);
  socket.send('Lstale');
  socket.close();
  assert.equal(pending.size, 0);
  assert.equal(requests.length, 1);
});

test('one ordered command at a time, no resend or stale completion on a new turn', async t => {
  const { requests, events, socket, current, tick, values } = transport(t);
  await flush();
  requests[0].start().write(ready(1, true) + packet(1, 'Tprompt'));
  await flush();
  for (const text of ['Lone', 'Ltwo', 'Ldiscarded']) socket.send(text);
  assert.equal(requests.length, 2);
  assert.equal(requests[1].path, '/command');
  assert.equal(requests[1].headers['Content-Type'], 'text/plain');
  assert.equal(requests[1].headers['X-Tw-Ordinal'], '1');
  assert.equal(requests[1].body, 'Lone');
  requests[1].answer(204);
  await flush();
  assert.equal(requests[2].body, 'Ltwo');
  assert.equal(requests[2].headers['X-Tw-Ordinal'], '2');
  requests[0].end();
  await tick(500);
  assert.ok(requests[2].signal.aborted);
  assert.match(events[2][1], /may have reached/i);
  assert.equal(requests.length, 4);
  const resume = requests[3];
  assert.equal(resume.path, '/events');
  assert.equal(resume.headers['Last-Event-ID'], '1');
  assert.equal(resume.headers['X-Tw-Session'], ticket.session);
  assert.equal(resume.headers['X-Tw-Turn'], '2');
  assert.deepEqual(resume.stored, { ...ticket, turn: 2 });
  socket.send('Loffline');
  resume.start().write(ready(2) + packet(2, 'Tnext'));
  await flush();
  requests[2].answer(409);
  await flush();
  assert.deepEqual(events.map(([e]) => e), ['open', 'message', 'pause', 'resume', 'message']);
  assert.deepEqual(current(), { ...ticket, turn: 2 });
  assert.equal(values.size, 1);
  socket.send('Lnew');
  assert.deepEqual(requests.map(r => r.body), ['', 'Lone', 'Ltwo', '', 'Lnew']);
  assert.equal(requests[4].headers['X-Tw-Turn'], '2');
  assert.equal(requests[4].headers['X-Tw-Ordinal'], '1');
  requests[4].answer(204);
  await flush();
  socket.close();
});

test('reload reserves a new turn before every attempt and only a live gap resets the page', async t => {
  const { requests, events, tick, socket } = transport(t, 'reload', ticket, null);
  await flush();
  requests[0].reject(new Error('No link'));
  await tick(500);
  requests[1].answer(503);
  await tick(700);
  for (const [i, r] of requests.entries()) {
    assert.equal(r.headers['X-Tw-Key'], undefined);
    assert.equal(r.headers['X-Tw-Session'], ticket.session);
    assert.equal(r.headers['Last-Event-ID'], undefined);
    assert.equal(r.headers['X-Tw-Turn'], String(i + 2));
    assert.deepEqual(r.stored, { ...ticket, turn: i + 2 });
  }
  requests[2].start().write(ready(4, true) + packet(8, 'Trestored'));
  await flush();
  requests[2].end();
  await tick(500);
  assert.equal(requests[3].headers['Last-Event-ID'], '8');
  requests[3].start().write(ready(5, true, { echo: true }) + packet(null, 'Tafter gap') + packet(null, 'E1'));
  await flush();
  assert.deepEqual(events.slice(2), [['pause', ''], ['reset', ''], ['resume', true], ['message', 'Tafter gap'], ['message', 'E1']]);
  requests[3].end();
  await tick(500);
  assert.equal(requests[4].headers['Last-Event-ID'], undefined);
  socket.close();
});

test('heartbeat comments keep the stream live and a silent link has a bounded recovery budget', async t => {
  const { requests, events, current, tick, pending } = transport(t);
  await flush();
  requests[0].start().write(ready(1, true));
  for (let i = 0; i < 6; i++) {
    await tick(10000);
    requests[0].write(':ping\n\n');
  }
  assert.equal(requests.length, 1);
  await tick(31000);
  assert.deepEqual(events.map(([e]) => e), ['open', 'pause']);
  await tick(45000);
  assert.deepEqual(events.map(([e]) => e), ['open', 'pause', 'close']);
  assert.ok(requests.length > 2 && requests.length < 10);
  assert.equal(current(), null);
  assert.equal(pending.size, 0);
});

for (const status of [403, 409, 410]) {
  test('a refused attachment ' + status + ' never opens a fresh game', async t => {
    const { requests, events, current, tick } = transport(t, 'reload', ticket);
    await flush();
    requests[0].answer(status);
    await tick(120000);
    assert.deepEqual(events.map(([e]) => e), ['close']);
    assert.ok(events[0][1].length);
    assert.equal(current(), null);
    assert.equal(requests.length, 1);
  });
}

test('a bfcache restore parks both ways, then reattaches once without replaying input', async t => {
  const { requests, events, socket, life, tick, pending } = transport(t);
  await flush();
  requests[0].start().write(ready(1) + packet(1, 'Troom'));
  await flush();
  socket.send('Llook');
  life('pagehide', true);
  await tick(120000);
  assert.ok(requests.every(r => r.signal.aborted));
  assert.equal(pending.size, 0);
  assert.equal(requests.length, 2);
  life('pageshow', true);
  life('pageshow', true);
  assert.equal(requests.length, 3);
  assert.equal(requests[2].headers['Last-Event-ID'], '1');
  requests[2].start().write(ready(2));
  requests[1].answer(204);
  await flush();
  assert.deepEqual(events.map(([e]) => e), ['open', 'message', 'pause', 'resume']);
  socket.close();
});

test('a parked page cannot displace or erase a newer claim in the tab', async t => {
  const { requests, events, current, tick, life, values } = transport(t);
  await flush();
  requests[0].start().write(ready(1));
  await flush();
  life('pagehide', true);
  const newer = { ...ticket, turn: 8 };
  values.set(storage, JSON.stringify(newer));
  life('pageshow', true);
  await tick(60000);
  assert.equal(requests.length, 1);
  assert.deepEqual(current(), newer);
  assert.deepEqual(events.map(([e]) => e), ['open', 'pause', 'close']);
  assert.match(events.at(-1)[1], /another page/);
});

test('the first reload attempt counts towards the retry deadline and late replies are inert', async t => {
  const { requests, events, current, tick, pending } = transport(t, 'reload', ticket);
  await tick(45000);
  assert.deepEqual(events.map(([e]) => e), ['close']);
  assert.equal(pending.size, 0);
  assert.equal(current(), null);
  for (const [i, request] of requests.entries()) {
    assert.ok(request.signal.aborted);
    request.start().write(ready(i + 2, true));
  }
  await tick(60000);
  assert.equal(events.length, 1);
  assert.equal(current(), null);
});

test('a malformed reload record cannot silently create a fresh game', async t => {
  const { requests, events, tick } = transport(t, 'reload', 'bad');
  await tick(1000);
  assert.deepEqual(events.map(([e]) => e), ['close']);
  assert.equal(requests.length, 0);
});

test('a failed first connection never creates another game', async t => {
  const { requests, tick, events, pending } = transport(t);
  await flush();
  requests[0].reject(new Error('offline'));
  await tick(120000);
  assert.deepEqual(events.map(([e]) => e), ['close']);
  assert.equal(requests.length, 1);
  assert.equal(pending.size, 0);
});

test('a timed-out command is never repeated, even when storage is disabled', async t => {
  const { requests, events, socket, current, tick } = transport(t);
  Object.defineProperty(globalThis, 'sessionStorage', { get() { throw new Error('disabled'); }, configurable: true });
  await flush();
  requests[0].start().write(ready(1));
  await flush();
  socket.send('Llook');
  socket.send('Lqueued');
  await tick(12500);
  assert.equal(requests.length, 3);
  assert.ok(requests[1].signal.aborted);
  assert.match(events[1][1], /may have reached/);
  assert.equal(requests[2].headers['X-Tw-Session'], ticket.session);
  requests[2].start().write(ready(2));
  requests[1].answer(204);
  await tick(5000);
  assert.equal(requests.length, 3);
  assert.equal(current(), null);
  socket.close();
});

test('queue and UTF-8 limits include the in-flight command and its channel prefix', async t => {
  const { requests, events, socket, tick } = transport(t);
  await flush();
  requests[0].start().write(ready(1));
  await flush();
  const full = 'L' + '雪'.repeat(1365);
  socket.send(full);
  assert.equal(requests[1].body, full);
  requests[1].answer(204);
  await flush();
  socket.send(full + 'a');
  assert.match(events.at(-1)[1], /too long/);
  await tick(400);
  requests[2].start().write(ready(2));
  await flush();
  for (let i = 0; i < 64; ++i) socket.send('Llook');
  assert.equal(requests.length, 4);
  assert.equal(events.at(-1)[0], 'resume');
  socket.send('Loverflow');
  assert.match(events.at(-1)[1], /Too many/);
  assert.ok(requests[3].signal.aborted);
  socket.close();
});

test('leaving for a reload aborts both directions but keeps only the claim', async t => {
  const { requests, socket, tick, events, current, values, life } = transport(t);
  await flush();
  requests[0].start().write(ready(1));
  await flush();
  socket.send('Lsecret');
  life('pagehide', false);
  life('pageshow', true);
  requests[1].answer(409);
  await tick(120000);
  assert.ok(requests.every(r => r.signal.aborted));
  assert.deepEqual(events, [['open', '']]);
  assert.equal(values.size, 1);
  assert.deepEqual(current(), ticket);
});

for (const [label, invalid] of [
  ['a changed game', ready(2, false, { session: 'c'.repeat(64) })],
  ['a mismatched turn', ready(3)],
  ['an early message', packet(3, 'Tearly')],
  ['a repeated id', ready(2) + packet(3, 'Tone') + packet(3, 'Tduplicate')],
  ['an unnumbered live event', ready(2) + packet(null, 'Tlive')],
]) {
  test('the stream refuses ' + label + ' without retrying', async t => {
    const { requests, events, tick, current } = transport(t, 'reload', ticket);
    await flush();
    requests[0].start().write(invalid);
    await tick(120000);
    assert.deepEqual(events.at(-1), ['close', 'The game sent an invalid stream.']);
    assert.equal(requests.length, 1);
    assert.equal(current(), null);
    assert.ok(events.every(([kind, data]) => kind !== 'message' || data === 'Tone'));
  });
}

test('connection recovery parks both panel directions and drops old ownership only on a gap', async t => {
  const { requests, tick, socket } = transport(t);
  const changes = [];
  const panels = connectPanels(socket, {
    open: event => changes.push(['open', event.echo]),
    playing() {},
    character: name => changes.push(name),
    pause: () => changes.push('pause'),
    reset: () => changes.push(['reset', panels.name]),
    resume: event => changes.push(['resume', event.echo]),
    echo: on => changes.push(['echo', on]),
    text: text => changes.push(text),
    end: reason => changes.push(['end', reason]),
  });
  await flush();
  requests[0].start().write(ready(1, true, { echo: true }) + packet(1, 'GChar.Name {"name":"Era"}'));
  await flush();
  assert.ok(panels.open);
  requests[0].end();
  await flush();
  assert.ok(!panels.open && !panels.closed);
  panels.line('west');
  assert.equal(requests.length, 1);
  assert.equal(panels.name, 'Era');
  await tick(500);
  requests[1].start().write(ready(2, false, { echo: true }) + packet(2, 'Tback'));
  await flush();
  assert.ok(panels.open);
  assert.equal(panels.name, 'Era');
  requests[1].end();
  await tick(500);
  requests[2].start().write(ready(3, true, { echo: false }) + packet(2000, 'E0') + packet(null, 'XGoodbye'));
  await flush();
  assert.deepEqual(changes, [
    ['open', true], 'Era', 'pause', ['resume', true], 'back', 'pause',
    ['reset', 'Era'], ['resume', false], ['echo', false], ['end', 'Goodbye'],
  ]);
  assert.equal(panels.name, null);
  assert.ok(panels.closed);
  assert.equal(requests.length, 3);
});
