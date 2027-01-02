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
