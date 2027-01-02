#!/usr/bin/env node
// Real browser transport with a manual clock and a two-report game.
// Aborting a fetch does not prevent us from resolving its promise later.
import { createInterface } from 'node:readline';
import { gameStream } from '../web/stream.js';

const fault = process.argv[2];
const session = 'b'.repeat(64);
const flush = () => new Promise(resolve => setImmediate(resolve));
const timers = new Map(), commands = new Set();
let now, stored, turn, ordinal, request, output, socket;
let phase, reports, typed, posts, warned;

globalThis.window = new EventTarget();
globalThis.sessionStorage = {
  getItem: () => stored,
  setItem: (_, value) => { stored = value; },
  removeItem: () => { stored = null; },
};
Object.defineProperty(globalThis, 'performance', { value: { now: () => now, getEntriesByType: () => [] } });
globalThis.setTimeout = (run, ms) => { timers.set(run, now + ms); return run; };
globalThis.clearTimeout = run => timers.delete(run);

function tick(until = Infinity) {
  const [first] = [...timers].sort((a, b) => a[1] - b[1]);
  if (!first || first[1] > until) return false;
  const [run, at] = first;
  timers.delete(run);
  now = at;
  run();
  return true;
}

globalThis.fetch = (path, { signal, headers, body }) => new Promise(resolve => {
  const attach = path === '/events';
  if (attach) { ++turn; ordinal = 0; }
  const fresh = attach && turn === 1;
  if (headers['X-Tw-Turn'] !== String(turn) || headers['X-Tw-Session'] !== (fresh ? undefined : session)
      || (attach && !fresh && JSON.parse(stored)?.turn !== turn)) {
    return resolve(new Response(null, { status: 409 }));
  }
  if (attach) request = { signal, headers: { ...headers }, resolve };
  else {
    if (path !== '/command' || headers['X-Tw-Ordinal'] !== String(++ordinal))
      return resolve(new Response(null, { status: 409 }));
    posts.push(body.slice(1));
    commands.add({ signal, resolve });
  }
});

function accept() {
  if (request.signal.aborted) return;
  const cursor = Number(request.headers['Last-Event-ID'] || 0);
  const ready = { session, turn, resumed: turn > 1, reset: !cursor, echo: true };
  let events = 'event: ready\ndata: ' + JSON.stringify(ready) + '\n\n';
  const game = ['TBefore', 'TAfter'];
  for (let id = cursor + 1; id <= turn; ++id) {
    events += 'id: ' + id + '\ndata: ' + JSON.stringify(game[id - 1]) + '\n\n';
  }
  const stream = new ReadableStream({ start(c) { output = c; } });
  request.resolve(new Response(stream, { headers: { 'Content-Type': 'text/event-stream' } }));
  output.enqueue(new TextEncoder().encode(events));
}

function outstanding(aborted) {
  return [...commands].find(job => job.signal.aborted === aborted);
}

function reply(aborted, status) {
  const job = outstanding(aborted);
  commands.delete(job);
  job.resolve(new Response(null, { status }));
}

async function reset() {
  socket?.close();
  timers.clear();
  commands.clear();
  typed = now = turn = 0;
  stored = null;
  warned = false;
  posts = [];
  reports = [];
  socket = gameStream();
  socket.addEventListener('open', () => { phase = 'Live'; });
  socket.addEventListener('message', event => reports.push(event.data.slice(1)));
  socket.addEventListener('pause', event => {
    phase = timers.size ? 'Waiting' : 'Cached';
    warned = !!event.reason;
  });
  socket.addEventListener('resume', () => { phase = 'Resumed'; });
  socket.addEventListener('close', () => { phase = 'Ended'; });
  await flush();
  accept();
}

const cached = type => window.dispatchEvent(Object.assign(new Event(type), { persisted: true }));
const actions = {
  send() { socket.send(++typed === 1 ? 'LFirst' : 'LSecond'); },
  acknowledge() { reply(false, 204); },
  interrupt(park) { if (park) cached('pagehide'); else output.close(); },
  offline_input() { socket.send('LFirst'); },
  async reconnect() {
    tick();
    if (fault === '--forget-cursor') delete request.headers['Last-Event-ID'];
    accept();
    await flush();
    if (fault === '--resend' && warned) socket.send('L' + posts.at(-1));
  },
  restore(replaced) {
    const old = stored;
    if (replaced) stored = JSON.stringify({ session: 'c'.repeat(64), turn: 1 });
    if (fault === '--overwrite-tab') stored = old;
    cached('pageshow');
    accept();
  },
  deadline() {
    // Let every retry go unanswered. Bound the harness too if a timer ever spins.
    for (let i = 0; i < 100 && tick(45000); ++i) {}
  },
  late_success() { reply(true, 204); },
  late_conflict() {
    reply(true, 409);
    if (fault === '--misroute-conflict') reply(false, 409);
  },
};

async function answer({ op, action, args }) {
  if (op === 'reset') await reset();
  else await actions[action.split('::').pop()](...args);
  await flush();
  const claim = !stored ? 'Vacant' : JSON.parse(stored).session === session ? 'Mine' : 'Another';
  const state = {
    phase, claim, retried: turn > 1, reports, typed, posts,
    pending: !!outstanding(false), late: !!outstanding(true), warned,
  };
  return op === 'reset' ? { state } : { outcome: 'took', state };
}

for await (const line of createInterface({ input: process.stdin })) {
  const request = JSON.parse(line);
  if (request.op === 'quit') break;
  process.stdout.write(JSON.stringify(await answer(request)) + '\n');
}
