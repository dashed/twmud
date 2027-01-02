// A browser that always reuses handle zero. Tests may deliver a callback
// after cancellation, or charge a paint for time spent drawing.
import assert from 'node:assert/strict';

export class MotionClock {
  now = 0;
  performance = { now: () => this.now };
  job = null;
  late = () => {};

  #post(kind, callback, delay) {
    assert.equal(this.job, null, 'more than one job outstanding');
    this.job = { kind, callback, due: this.now + delay };
    return 0;
  }

  #take(kind, id) {
    assert.equal(id, 0);
    assert.equal(this.job?.kind, kind);
    const job = this.job;
    this.job = null;
    this.late = job.callback;
    return job;
  }

  requestAnimationFrame(callback) { return this.#post('Frame', callback, 0); }
  cancelAnimationFrame(id) { this.#take('Frame', id); }
  setTimeout(callback, delay) { return this.#post('Timer', callback, delay); }
  clearTimeout(id) { this.#take('Timer', id); }

  fire(kind) {
    const job = this.#take(kind, 0);
    this.now = Math.max(this.now, job.due);
    job.callback();
  }
}
