// One gesture runs from the first press until release, cancellation or
// inspection. Only a press can activate a target. A pinch always leaves
// a drag behind, even if neither finger has moved.
const idle = { kind: 'idle' };
const point = event => ({ id: event.pointerId, x: event.clientX, y: event.clientY });
const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
const span = (a, b) => Math.max(8, distance(a, b));
const tapRadius = 6;
const holdDelay = 500;

// The surface owns the browser's capture. The returned cancellation also
// revokes any delayed inspection, for example when leaving the game.
export function gestures(surface, { enabled = () => true, drag, pinch, settle, hit, activate }) {
  let state = idle;
  function cancel() {
    const { first, second, timer } = state;
    state = idle;
    clearTimeout(timer);
    for (const p of [first, second]) {
      if (p && surface.hasPointerCapture?.(p.id)) surface.releasePointerCapture(p.id);
    }
  }

  surface.addEventListener('pointerdown', event => {
    if (event.button !== 0 || !enabled() || state.kind === 'pinch' || state.first?.id === event.pointerId) return;
    surface.setPointerCapture(event.pointerId);
    const first = point(event);
    if (state !== idle) {
      clearTimeout(state.timer);
      state = { kind: 'pinch', first: state.first, second: first };
    } else if (hit) {
      const target = hit(first);
      const mouse = event.pointerType === 'mouse';
      const press = { kind: 'press', first, target, mouse };
      state = press;
      if (target && !mouse) {
        press.timer = setTimeout(() => {
          if (state !== press || !enabled() || hit(first) !== target) return;
          cancel();
          activate(target, false);
        }, holdDelay);
      }
    } else state = { kind: 'drag', first };
  });

  surface.addEventListener('pointermove', event => {
    if (state === idle) return;
    const now = point(event);
    const { first, second } = state;
    if (now.id !== first.id && now.id !== second?.id) return;
    if (!enabled()) return cancel();
    if (state.kind === 'press') {
      if (distance(first, now) < tapRadius) return;
      clearTimeout(state.timer);
    }
    if (state.kind === 'pinch') {
      const [was, other] = first.id === now.id ? [first, second] : [second, first];
      state = { kind: 'pinch', first: now, second: other };
      // Browsers report one finger at a time. The midpoint moves half
      // the distance of that finger. Scale around the new midpoint.
      pinch({
        scale: span(now, other) / span(was, other),
        x: (now.x + other.x) / 2, y: (now.y + other.y) / 2,
        dx: (now.x - was.x) / 2, dy: (now.y - was.y) / 2,
      });
    } else {
      state = { kind: 'drag', first: now };
      drag(now.x - first.x, now.y - first.y);
    }
  });

  function release(event) {
    const { first, second, target, mouse, kind, timer } = state;
    const id = event.pointerId;
    if (id !== first?.id && id !== second?.id) return;
    if (kind === 'pinch') {
      state = { kind: 'drag', first: id === first.id ? second : first };
      return;
    }
    state = idle;
    clearTimeout(timer);
    if (!enabled()) return;
    settle?.();
    if (kind !== 'press' || event.type !== 'pointerup' || !target) return;
    const last = point(event);
    // A redraw can replace the room under a still finger. A browser
    // can also deliver the last movement only with pointerup.
    if (distance(first, last) < tapRadius && hit(last) === target) activate(target, mouse);
  }
  for (const name of ['pointerup', 'pointercancel', 'lostpointercapture']) surface.addEventListener(name, release);
  return cancel;
}

// Keyboard and wheel navigation use the same commands as the controls.
// Leave modified keys and browser zoom to the user agent.
export function navigation(target, { enabled = () => true, arrows, zoom, reset, level, wheel }) {
  target.addEventListener('keydown', event => {
    if (event.target !== target || event.altKey || event.metaKey || event.ctrlKey || !enabled()) return;
    switch (event.key) {
      case 'ArrowLeft': arrows(-1, 0); break;
      case 'ArrowRight': arrows(1, 0); break;
      case 'ArrowUp': arrows(0, 1); break;
      case 'ArrowDown': arrows(0, -1); break;
      case '+': case '=': zoom(1); break;
      case '-': zoom(-1); break;
      case 'c': case 'C': case 'Home': reset(); break;
      case 'PageUp': case 'PageDown':
        if (!level) return;
        level(event.key === 'PageUp' ? 1 : -1);
        break;
      default: return;
    }
    event.preventDefault();
  });
  target.addEventListener('wheel', event => {
    if (event.ctrlKey || !enabled()) return;
    event.preventDefault();
    const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? 400 : 1;
    wheel(event.deltaY * unit, point(event));
  }, { passive: false });
}
