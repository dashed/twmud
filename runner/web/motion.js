// One canvas can have one outstanding job. User input asks for the next
// browser frame. Only a painting that asks to continue pays for a timer.
const interval = 1000 / 24;

export class Motion {
  #paint;
  #host;
  #active = false;
  #visible = true;
  #enabled = false;
  #job = null;
  #elapsed = 0;
  #since = null;

  constructor(paint, host = globalThis) {
    this.#paint = paint;
    this.#host = host;
  }

  show() {
    this.#active = true;
    this.redraw();
  }

  clear() {
    this.#active = false;
    this.#cancel();
    this.#elapsed = 0;
    this.#since = null;
  }

  set({ visible, enabled }) {
    if (this.#visible === visible && this.#enabled === enabled) return;
    this.#visible = visible;
    this.#enabled = enabled;
    if (!visible || !enabled) this.#pause(this.#host.performance.now());
    if (!visible) this.#cancel();
    else this.redraw();
  }

  redraw() {
    if (!this.#active || !this.#visible || this.#job?.kind === 'frame') return;
    this.#cancel();
    const job = this.#job = { kind: 'frame' };
    job.id = this.#host.requestAnimationFrame(() => {
      if (this.#job === job) this.#draw();
    });
  }

  #cancel() {
    const job = this.#job;
    this.#job = null;
    if (job?.kind === 'frame') this.#host.cancelAnimationFrame(job.id);
    if (job?.kind === 'timer') this.#host.clearTimeout(job.id);
  }

  #pause(now) {
    if (this.#since === null) return;
    this.#elapsed += now - this.#since;
    this.#since = null;
  }

  #draw() {
    const job = this.#job = { kind: 'paint' };
    const start = this.#host.performance.now();
    if (this.#enabled) this.#since ??= start;
    const seconds = this.#enabled ? (this.#elapsed + start - this.#since) / 1000 : null;
    const more = this.#paint(seconds);
    // The paint itself may replace or clear the scene, change preferences
    // or request another frame. Only its own job can schedule a follow-up.
    if (this.#job !== job) return;
    this.#job = null;
    if (!more || seconds === null) return this.#pause(start);

    // Leave at least twice the measured raster time free on slow devices.
    // A turn or a replacement skips this wait, even for an expensive frame.
    const cost = this.#host.performance.now() - start;
    const delay = Math.ceil(Math.max(interval - cost, 2 * cost));
    const timer = this.#job = { kind: 'timer' };
    timer.id = this.#host.setTimeout(() => {
      if (this.#job !== timer) return;
      this.#job = null;
      this.redraw();
    }, delay);
  }
}

// Use the very path the style drew, including its curves. Only move
// the decoration. The destination, warnings and hit areas never shift.
function stepFrames({ path, reverse }) {
  const length = path.getTotalLength();
  const at = t => path.getPointAtLength(length * (reverse ? 1 - t : t));
  const end = at(1);
  return Array.from({ length: 9 }, (_, i) => {
    const t = i / 8;
    const { x, y } = at(t);
    const lift = t === 1 ? 0 : 3 * Math.sin(Math.PI * t);
    return { transform: `translate(${x - end.x}px, ${y - end.y - lift}px)` };
  });
}

// One choice for the map and both 3D views. Visibility suspends time.
// A preference for stills draws the resting pose and keeps camera input.
export function motionSettings(storage, ...views) {
  const root = document.documentElement;
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const toggle = document.getElementById('animations');
  const label = document.getElementById('animations-label');
  const buttons = document.querySelectorAll('.motion-toggle');
  const preference = 'tw.animations';
  const visible = new Set();
  let paused = storage.getItem(preference) === '0';
  let away = false;
  const allowed = () => !paused && !reduced.matches;

  const steps = new Set();
  function stopSteps() {
    for (const animation of steps) animation.cancel();
    steps.clear();
  }

  const uncovered = () => !away && !document.hidden && !document.querySelector('dialog[open]');
  function onStep(room, step) {
    stopSteps();
    if (!allowed() || !uncovered() || !step.path.animate || !step.path.getClientRects().length) return;
    const frames = stepFrames(step);
    for (const piece of room.querySelectorAll('.location, .miniature')) {
      const animation = piece.animate(frames, { duration: 280, easing: 'ease-out' });
      steps.add(animation);
      animation.onfinish = animation.oncancel = () => steps.delete(animation);
    }
  }

  function present() {
    const dialog = document.querySelector('dialog[open]');
    const shown = !away && !document.hidden;
    root.toggleAttribute('data-covered', !shown || !!dialog);
    if (!shown || dialog || !allowed()) stopSteps();
    for (const { canvas, motion } of views) {
      motion.set({
        visible: shown && visible.has(canvas) && (!dialog || dialog.contains(canvas)),
        enabled: allowed(),
      });
    }
  }

  function apply() {
    const enabled = allowed();
    root.toggleAttribute('data-still', !enabled);
    toggle.disabled = reduced.matches;
    toggle.checked = enabled;
    label.textContent = reduced.matches ? 'Animations off · Reduce Motion' : 'Animations';
    for (const button of buttons) {
      button.hidden = reduced.matches;
      button.title = enabled ? 'Pause animations' : 'Resume animations';
      button.setAttribute('aria-label', button.title);
      button.querySelector('path').setAttribute('d', enabled ? 'M8 5v14M16 5v14' : 'M7 4v16l12-8z');
    }
    present();
  }

  function change(enabled) {
    paused = !enabled;
    storage.setItem(preference, paused ? '0' : '1');
    apply();
  }

  for (const button of buttons) button.addEventListener('click', () => change(paused));
  toggle.addEventListener('change', () => change(toggle.checked));
  reduced.addEventListener('change', apply);
  addEventListener('storage', event => {
    if (event.key === preference || event.key === null) {
      paused = storage.getItem(preference) === '0';
      apply();
    }
  });
  document.addEventListener('visibilitychange', present);
  addEventListener('pagehide', () => { away = true; present(); });
  addEventListener('pageshow', () => { away = false; present(); });
  const dialogs = new MutationObserver(present);
  for (const dialog of document.querySelectorAll('dialog')) {
    dialogs.observe(dialog, { attributes: true, attributeFilter: ['open'] });
  }
  if ('IntersectionObserver' in globalThis) {
    const observer = new IntersectionObserver(entries => {
      for (const entry of entries) {
        if (entry.isIntersecting) visible.add(entry.target);
        else visible.delete(entry.target);
      }
      present();
    });
    for (const { canvas } of views) observer.observe(canvas);
  } else {
    for (const { canvas } of views) visible.add(canvas);
  }
  apply();
  return onStep;
}
