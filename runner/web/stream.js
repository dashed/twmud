// One game, one ordered command queue per attachment. A lost response
// cannot tell us whether the game acted. Resume output, never resend input.
const storage = 'tw.session';
const valid = t => typeof t?.session === 'string' && /^[a-f0-9]{64}$/i.test(t.session)
  && Number.isSafeInteger(t.turn) && t.turn > 0;
const patience = 45000, silence = 30000, timeout = 12000;
const commandBytes = 4096, queueLimit = 64, eventLimit = 512 * 1024;
const refused = {
  403: 'Access to the game was refused. Sign in again.',
  409: 'This game is open in another page.',
  410: 'The previous game is no longer available.',
};

function saved() {
  try { return sessionStorage.getItem(storage); } catch { return undefined; }
}

function remember(ticket) {
  try {
    const text = ticket ? JSON.stringify(ticket) : null;
    if (ticket) sessionStorage.setItem(storage, text);
    else sessionStorage.removeItem(storage);
    return text;
  } catch { /* The same document can still reattach without storage. */ }
}

class InvalidStream extends Error {}

// A fetch can split an event, a CRLF or even a UTF-8 character. Only
// complete events count. Comments keep the connection alive without
// advancing the cursor, and an unfinished event is lost with its reader.
function records(receive) {
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let rest = '', cr = false;
  return bytes => {
    let text;
    try { text = decoder.decode(bytes, { stream: true }); } catch { throw new InvalidStream(); }
    if (!text) return;
    if (cr && text.startsWith('\n')) text = text.slice(1);
    cr = text.endsWith('\r');
    const blocks = (rest + text.replace(/\r\n?/g, '\n')).split('\n\n');
    rest = blocks.pop();
    for (const block of blocks) {
      if (block.length > eventLimit) throw new InvalidStream();
      const data = [];
      let event = 'message', id;
      for (const line of block.split('\n')) {
        const colon = line.indexOf(':');
        if (colon < 1) continue;
        const field = line.slice(0, colon);
        const value = line.slice(colon + 1).replace(/^ /, '');
        if (field === 'event') event = value;
        if (field === 'id') id = value;
        if (field === 'data') data.push(value);
      }
      if (data.length) {
        let payload;
        try { payload = JSON.parse(data.join('\n')); } catch { throw new InvalidStream(); }
        receive(event, id, payload);
      }
    }
    if (rest.length > eventLimit) throw new InvalidStream();
  };
}

export function gameStream(key) {
  const socket = new EventTarget();
  const lifetime = new AbortController();
  const emit = (type, reason = '', echo, restored = false) => {
    const event = Object.assign(new Event(type), { reason, restored });
    if (typeof echo === 'boolean') event.echo = echo;
    socket.dispatchEvent(event);
  };
  const message = data => socket.dispatchEvent(new MessageEvent('message', { data }));
  // A new tab can inherit a copy of sessionStorage from its opener.
  const reload = performance.getEntriesByType('navigation')[0]?.type === 'reload';
  let recorded = reload ? saved() : null;
  let ticket = null;
  // Another page in this tab may have taken over while we were cached.
  const displaced = () => recorded !== undefined && saved() !== recorded;
  let cursor = null; // No output has been opened in this document yet.
  let state = { kind: 'starting' };

  // Object identity fences every asynchronous completion, including
  // requests already in flight when cancellation wins the race.
  function replace(next) {
    const previous = state;
    state = next;
    clearTimeout(previous.timer);
    clearTimeout(previous.commandTimer);
    if (previous.queue) previous.queue.length = 0;
    previous.abort?.abort();
    previous.reader?.cancel().catch(() => {});
    if (next.kind === 'closed') lifetime.abort();
  }

  function reason(note) {
    if (!state.queue?.some(text => text.startsWith('L'))) return note;
    const line = state.queue[0].startsWith('L')
      ? 'The last command may have reached the game. It will not be repeated.'
      : 'Queued commands were discarded.';
    return [note, line].filter(Boolean).join(' ');
  }

  function finish(note, terminal) {
    if (state.kind === 'closed') return;
    const why = terminal ? terminal.slice(1) : reason(note);
    replace({ kind: 'closed' });
    if (!displaced()) remember(null);
    recorded = ticket = null;
    if (terminal) message(terminal);
    emit('close', why);
  }

  function pause(link, note = '', parked = false) {
    if (state !== link) return;
    if (!ticket) return finish(note || 'Could not connect to the game.');
    const why = reason(note);
    const next = { kind: parked ? 'parked' : 'waiting' };
    if (!parked) {
      const now = performance.now();
      next.until = link.until ?? now + patience;
      if (now >= next.until) return finish('The game could not be reached in time.');
      const delay = link.delay ?? 300;
      next.delay = Math.min(delay * 2, 5000);
      next.timer = setTimeout(() => { if (state === next) attach(); }, Math.min(delay, next.until - now));
    }
    replace(next);
    if (link.kind === 'open') emit('pause', why);
  }

  function failed(link, status) {
    if (state !== link) return;
    if (status && status < 500 && status !== 408 && status !== 429) {
      finish(refused[status] || 'The game refused the request.');
    } else pause(link);
  }

  function post(link, path, headers, body) {
    if (key) headers['X-Tw-Key'] = key;
    if (ticket) headers['X-Tw-Session'] = ticket.session;
    headers['X-Tw-Turn'] = String(link.turn);
    // A no-referrer document can otherwise send Origin: null on a
    // same-origin POST. Keep the explicit origin check on every request.
    return fetch(path, {
      method: 'POST', mode: 'same-origin', credentials: 'same-origin',
      referrerPolicy: 'same-origin', redirect: 'error', cache: 'no-store',
      signal: link.abort.signal, headers, body,
    });
  }

  async function drain(link) {
    while (state === link && link.queue.length) {
      if (!Number.isSafeInteger(++link.ordinal)) return finish('The command limit was reached.');
      link.commandTimer = setTimeout(() => pause(link), timeout);
      try {
        const response = await post(link, '/command', {
          'Content-Type': 'text/plain', 'X-Tw-Ordinal': String(link.ordinal),
        }, link.queue[0]);
        if (state !== link) return;
        if (response.status !== 204) return failed(link, response.status);
        clearTimeout(link.commandTimer);
        link.queue.shift();
      } catch { return pause(link); }
    }
  }

  function send(text) {
    if (state.kind !== 'open') return;
    if (typeof text !== 'string' || text.length > commandBytes || new TextEncoder().encode(text).length > commandBytes)
      return pause(state, 'The command was too long to send.');
    if (state.queue.length >= queueLimit) return pause(state, 'Too many commands were waiting.');
    if (state.queue.push(text) === 1) drain(state);
  }

  function watch(link, duration) {
    clearTimeout(link.timer);
    link.timer = setTimeout(() => pause(link), duration);
  }

  function receive(link, event, id, data) {
    if (state !== link) return;
    if (link.kind === 'attaching') {
      if (event !== 'ready' || id !== undefined || !valid(data) || data.turn !== link.turn
        || data.resumed !== !!ticket || (ticket && data.session !== ticket.session)
        || typeof data.reset !== 'boolean') throw new InvalidStream();
      if (displaced()) return finish(refused[409]);
      ticket = { session: data.session, turn: data.turn };
      recorded = remember(ticket);
      const first = cursor === null;
      if (first || data.reset) cursor = 0;
      link.snapshot = data.reset;
      link.kind = 'open';
      link.delay = link.until = undefined;
      watch(link, silence);
      if (!first && data.reset) emit('reset');
      if (state === link) emit(first ? 'open' : 'resume', '', data.echo, data.resumed);
      return;
    }
    if (event !== 'message' || typeof data !== 'string' || !/^(?:[TGX]|S$|E[01]$)/.test(data))
      throw new InvalidStream();
    // The terminal reason is outside replay. A snapshot groups recent
    // text and GMCP startup under its last echo record. A game with no
    // output yet has no cursor to advertise, even on an immediate reload.
    if (data.startsWith('X')) return finish('', data);
    if (id === undefined) {
      if (!link.snapshot) throw new InvalidStream();
      if (data.startsWith('E')) link.snapshot = false;
      else if (!data.startsWith('T') && data !== 'S') throw new InvalidStream();
    } else {
      const number = Number(id);
      if (!Number.isSafeInteger(number) || String(number) !== id || number <= cursor)
        throw new InvalidStream();
      link.snapshot = false;
      cursor = number;
    }
    message(data);
  }

  async function attach() {
    const now = performance.now(), until = state.until ?? now + patience;
    const remaining = until - now;
    if (remaining <= 0) return finish('The game could not be reached in time.');
    if (ticket && displaced()) return finish(refused[409]);
    const turn = ticket ? ticket.turn + 1 : 1;
    if (!Number.isSafeInteger(turn)) return finish('The connection limit was reached.');
    if (ticket) ticket = { session: ticket.session, turn };
    recorded = remember(ticket); // Reserve the turn even if the response is lost.
    const link = { kind: 'attaching', abort: new AbortController(), turn, ordinal: 0, queue: [],
      delay: state.delay, until };
    replace(link);
    watch(link, Math.min(remaining, timeout));
    try {
      const headers = { Accept: 'text/event-stream' };
      if (cursor > 0) headers['Last-Event-ID'] = String(cursor);
      const response = await post(link, '/events', headers, '');
      if (state !== link) return;
      if (response.status !== 200) return failed(link, response.status);
      if (!response.body || !/^text\/event-stream(?:;|$)/i.test(response.headers.get('Content-Type')))
        throw new InvalidStream();
      const accept = records((...args) => receive(link, ...args));
      link.reader = response.body.getReader();
      while (state === link) {
        const { done, value } = await link.reader.read();
        if (state !== link || done) break;
        if (link.kind === 'open') watch(link, silence);
        accept(value);
      }
      pause(link);
    } catch (error) {
      if (state !== link) return;
      if (error instanceof InvalidStream) finish('The game sent an invalid stream.');
      else pause(link);
    }
  }

  // Reload gets a new document and a refresh. A cached page keeps its
  // cursor but parks both directions until the browser restores it.
  window.addEventListener('pagehide', event => {
    if (event.persisted) pause(state, '', true);
    else replace({ kind: 'closed' });
  }, { signal: lifetime.signal });
  window.addEventListener('pageshow', event => {
    if (event.persisted && state.kind === 'parked') attach();
  }, { signal: lifetime.signal });
  queueMicrotask(() => {
    if (state.kind !== 'starting') return;
    if (recorded != null) {
      try { ticket = JSON.parse(recorded); } catch { /* invalid below */ }
      if (!valid(ticket)) return finish('The previous game could not be restored.');
    }
    attach();
  });
  return Object.assign(socket, { send, close: () => finish('') });
}
