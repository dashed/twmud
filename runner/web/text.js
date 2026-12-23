// The game's text in the page. The game writes Latin-1 with ANSI colour codes and ends
// lines with "\n\r"; other players write much of it. It goes into the page as text nodes
// only, never as HTML, and only the last KEEP_LINES lines are kept.

export const KEEP_LINES = 3000;
const LINE_MAX = 16384; // a line longer than this is broken, so that one line stays cheap
const ESCAPE_MAX = 32; // the longest escape sequence waited for across messages

const RESET = Object.freeze({ fg: -1, bg: -1, bold: false, underline: false, inverse: false });

// The classes for a style: f0..f15 and b0..b7 pick the theme's ANSI colours.
function classes(style) {
  let fg = style.fg;
  let bg = style.bg;
  if (fg >= 0 && fg < 8 && style.bold) fg += 8;
  const names = [];
  if (style.inverse) {
    names.push(bg >= 0 ? `f${bg}` : 'fi', fg >= 0 ? `b${fg % 8}` : 'bi');
  } else {
    if (fg >= 0) names.push(`f${fg}`);
    if (bg >= 0) names.push(`b${bg}`);
  }
  if (style.bold) names.push('bold');
  if (style.underline) names.push('u');
  return names.join(' ');
}

// Apply the parameters of one SGR sequence ("ESC [ params m") to a style.
export function select(style, params) {
  const next = { ...style };
  const numbers = params === '' ? [0] : params.split(';').map((p) => (p === '' ? 0 : Number(p)));
  for (let i = 0; i < numbers.length; i++) {
    const n = numbers[i];
    if (n === 0) Object.assign(next, RESET);
    else if (n === 1) next.bold = true;
    else if (n === 22) next.bold = false;
    else if (n === 4) next.underline = true;
    else if (n === 24) next.underline = false;
    else if (n === 7) next.inverse = true;
    else if (n === 27) next.inverse = false;
    else if (n >= 30 && n <= 37) next.fg = n - 30;
    else if (n === 39) next.fg = -1;
    else if (n >= 40 && n <= 47) next.bg = n - 40;
    else if (n === 49) next.bg = -1;
    else if (n >= 90 && n <= 97) next.fg = n - 90 + 8;
    else if (n >= 100 && n <= 107) next.bg = n - 100;
    else if (n === 38 || n === 48) i += numbers[i + 1] === 5 ? 2 : numbers[i + 1] === 2 ? 4 : 1;
  }
  return next;
}

// Split game text into runs of one style and line ends. `pending` is an escape sequence
// cut off by the end of the previous message. Returns the pieces, the style after them and
// what is left pending.
export function parse(text, style, pending) {
  const pieces = [];
  let run = '';
  const flush = () => {
    if (run !== '') pieces.push({ text: run, style });
    run = '';
  };
  const input = pending + text;
  let i = 0;
  while (i < input.length) {
    const c = input.charCodeAt(i);
    if (c === 0x1b) {
      // ESC [ parameters final, or ESC and one character.
      let end = i + 1;
      if (input[end] === '[') {
        end++;
        while (end < input.length && end - i < ESCAPE_MAX) {
          const f = input.charCodeAt(end);
          if (f >= 0x40 && f <= 0x7e) break;
          end++;
        }
      }
      if (end >= input.length) {
        // Cut off: wait for the rest, unless it is already too long to be one.
        flush();
        return { pieces, style, pending: input.length - i < ESCAPE_MAX ? input.slice(i) : '' };
      }
      if (input[i + 1] === '[' && input[end] === 'm') {
        flush();
        style = select(style, input.slice(i + 2, end));
      }
      i = end + 1;
      continue;
    }
    if (c === 0x0a) {
      flush();
      pieces.push({ end: true });
    } else if (c === 0x09 || (c >= 0x20 && c !== 0x7f && !(c >= 0x80 && c < 0xa0))) {
      run += input[i];
    }
    // Carriage returns and other control characters show nothing.
    i++;
  }
  flush();
  return { pieces, style, pending: '' };
}

export class Screen {
  // `output` holds the lines; `onLine` is told the plain text of each finished line.
  constructor(output, { onLine = () => {}, onScroll = () => {} } = {}) {
    this.output = output;
    this.onLine = onLine;
    this.onScroll = onScroll;
    this.style = { ...RESET };
    this.pending = '';
    this.line = null;
    this.plain = '';
    this.length = 0;
    this.following = true; // the player is at the end, and stays there as text comes
    this.size = '';
    output.addEventListener('scroll', () => {
      // A change of size scrolls too, and is reported here first: that is not the player
      // leaving the end.
      if (this.sizeNow() !== this.size) return;
      this.following = this.atEnd();
      this.onScroll(this.following);
    }, { passive: true });
    // A change of size (a phone's keyboard, a turned screen) keeps the end in view.
    new ResizeObserver(() => {
      this.size = this.sizeNow();
      if (this.following) this.toEnd();
    }).observe(output);
  }

  sizeNow() {
    return `${this.output.clientWidth}x${this.output.clientHeight}`;
  }

  atEnd() {
    const o = this.output;
    return o.scrollHeight - o.scrollTop - o.clientHeight < 32;
  }

  toEnd() {
    this.output.scrollTop = this.output.scrollHeight;
    this.following = true;
  }

  write(text) {
    const follow = this.following;
    const result = parse(text, this.style, this.pending);
    this.style = result.style;
    this.pending = result.pending;
    for (const piece of result.pieces) {
      if (piece.end) this.endLine();
      else this.add(piece.text, classes(piece.style));
    }
    this.trim();
    if (follow) this.toEnd();
    else this.onScroll(false);
  }

  // What the player typed, shown where a terminal would have echoed it.
  echo(text, kind = 'echo') {
    const follow = this.following;
    this.add(text, kind);
    this.endLine();
    this.trim();
    if (follow) this.toEnd();
  }

  // A line from this page rather than the game.
  note(text) {
    if (this.length > 0) this.endLine();
    this.echo(text, 'note');
  }

  add(text, className) {
    if (!this.line) {
      this.line = document.createElement('div');
      this.line.className = 'line';
      this.output.append(this.line);
      this.length = 0;
    }
    const room = LINE_MAX - this.length;
    if (text.length > room) {
      this.add(text.slice(0, room), className);
      this.endLine();
      this.add(text.slice(room), className);
      return;
    }
    const last = this.line.lastChild;
    if (last && last.nodeType === Node.ELEMENT_NODE && last.className === className) {
      last.append(text);
    } else if (className === '') {
      if (last && last.nodeType === Node.TEXT_NODE) last.appendData(text);
      else this.line.append(text);
    } else {
      const span = document.createElement('span');
      span.className = className;
      span.textContent = text;
      this.line.append(span);
    }
    this.length += text.length;
    this.plain += text;
  }

  endLine() {
    if (!this.line) {
      // An empty line keeps its height.
      this.line = document.createElement('div');
      this.line.className = 'line';
      this.output.append(this.line);
    }
    const plain = this.plain;
    this.line = null;
    this.plain = '';
    this.length = 0;
    this.onLine(plain);
  }

  trim() {
    const extra = this.output.childElementCount - KEEP_LINES;
    if (extra <= 0) return;
    // Remove a tenth more than needed, so that trimming is rare.
    for (let n = extra + Math.floor(KEEP_LINES / 10); n > 0 && this.output.firstChild; n--) {
      if (this.output.firstChild === this.line) break;
      this.output.firstChild.remove();
    }
  }
}
