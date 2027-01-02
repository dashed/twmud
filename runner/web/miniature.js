// One camera per canvas. No animation clock. Movement is direct manipulation,
// with a cheaper frame during a gesture and a sharp one when it finishes.
const clamp = (n, low, high) => Math.min(high, Math.max(low, n));
const separation = (a, b) => Math.max(8, Math.hypot(a.x - b.x, a.y - b.y));

export function resolution(w, h, deviceScale, moving) {
  const budget = moving ? 180000 : 1350000;
  const scale = Math.min(moving ? 1 : Math.max(1.75, deviceScale), Math.sqrt(budget / (w * h)), 2560 / Math.max(w, h));
  return { width: Math.max(1, Math.floor(w * scale)), height: Math.max(1, Math.floor(h * scale)) };
}

export class Miniature {
  constructor(canvas, { yaw, tilt, onTurn = () => {} }) {
    this.canvas = canvas;
    this.context = canvas.getContext('2d');
    this.initial = { yaw, tilt, zoom: 1 };
    this.onTurn = onTurn;
    this.pointers = new Map();
    this.clear();
    new ResizeObserver(() => this.redraw()).observe(canvas);
    canvas.addEventListener('keydown', event => this.key(event));
    canvas.addEventListener('wheel', event => {
      if (!this.build || event.ctrlKey) return;
      event.preventDefault();
      const delta = event.deltaY * (event.deltaMode ? 16 : 1);
      this.turn(0, 0, Math.exp(clamp(-delta * 0.002, -0.5, 0.5)), true);
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.redraw(), 120);
    }, { passive: false });
    canvas.addEventListener('pointerdown', event => {
      if (!this.build || event.button !== 0 || this.pointers.size >= 2) return;
      canvas.setPointerCapture(event.pointerId);
      this.pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    });
    canvas.addEventListener('pointermove', event => {
      const was = this.pointers.get(event.pointerId);
      if (!was) return;
      const now = { x: event.clientX, y: event.clientY };
      if (this.pointers.size === 1) {
        const unit = Math.PI / Math.max(160, canvas.clientWidth * 0.7);
        this.turn((was.x - now.x) * unit, (now.y - was.y) * unit * 0.62, 1, true);
      } else {
        const [a, b] = this.pointers.values();
        const other = was === a ? b : a;
        this.turn(0, 0, separation(now, other) / separation(was, other), true);
      }
      this.pointers.set(event.pointerId, now);
    });
    const release = event => {
      if (this.pointers.delete(event.pointerId) && !this.pointers.size) this.redraw();
    };
    for (const name of ['pointerup', 'pointercancel', 'lostpointercapture']) canvas.addEventListener(name, release);
  }

  key(event) {
    if (!this.build || event.altKey || event.metaKey || event.ctrlKey) return;
    switch (event.key) {
      case 'ArrowLeft': this.turn(-Math.PI / 8); break;
      case 'ArrowRight': this.turn(Math.PI / 8); break;
      case 'ArrowUp': this.turn(0, 0.13); break;
      case 'ArrowDown': this.turn(0, -0.13); break;
      case '+': case '=': this.zoomBy(1); break;
      case '-': this.zoomBy(-1); break;
      case 'c': case 'C': case 'Home': this.reset(); break;
      default: return;
    }
    event.preventDefault();
  }

  zoomBy(step) { this.turn(0, 0, 1.23 ** step); }

  turn(horizontal, vertical = 0, scale = 1, moving = false) {
    const { yaw, tilt, zoom } = this.camera;
    this.camera = {
      yaw: (yaw + horizontal) % (2 * Math.PI),
      tilt: clamp(tilt + vertical, 0.12, Math.PI / 2),
      zoom: clamp(zoom * scale, 0.68, 3.2),
    };
    this.redraw(moving);
  }

  reset() {
    this.camera = this.initial;
    this.redraw();
  }

  // A repeated room report or a new note shouldn't rebuild a scene.
  show(plan, build) {
    const key = JSON.stringify(plan);
    if (this.sceneKey === key) return;
    this.sceneKey = key;
    this.build = () => build(plan);
    this.model = null;
    this.redraw();
  }

  clear() {
    this.build = this.model = this.frame = this.sceneKey = null;
    clearTimeout(this.timer);
    cancelAnimationFrame(this.pending);
    this.pending = null;
    for (const id of this.pointers.keys()) {
      if (this.canvas.hasPointerCapture(id)) this.canvas.releasePointerCapture(id);
    }
    this.pointers.clear();
    this.canvas.width = this.canvas.height = 0;
    this.reset();
  }

  redraw(moving = false) {
    if (!this.build || !this.context) return;
    this.moving = moving;
    if (this.pending !== null) return;
    this.pending = requestAnimationFrame(() => {
      this.pending = null;
      const w = this.canvas.clientWidth, h = this.canvas.clientHeight;
      if (!w || !h) return;
      const { width, height } = resolution(w, h, window.devicePixelRatio, this.moving);
      if (width !== this.frame?.width || height !== this.frame.height) {
        this.canvas.width = width;
        this.canvas.height = height;
        this.frame = this.context.createImageData(width, height);
      }
      this.model ??= this.build();
      this.model.draw(this.frame, this.camera);
      this.context.putImageData(this.frame, 0, 0);
      this.onTurn(this.camera);
    });
  }
}
