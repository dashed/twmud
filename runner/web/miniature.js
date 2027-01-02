// Direct manipulation can preempt animation. Both render the same model.
import { Motion } from './motion.js';
import { gestures, navigation } from './gestures.js';

const clamp = (n, low, high) => Math.min(high, Math.max(low, n));

export function resolution(w, h, deviceScale, moving, animated = false) {
  const budget = moving ? 180000 : animated ? 430000 : 1350000;
  const scale = Math.min(moving ? 1 : Math.max(1.75, deviceScale), Math.sqrt(budget / (w * h)), 2560 / Math.max(w, h));
  return { width: Math.max(1, Math.floor(w * scale)), height: Math.max(1, Math.floor(h * scale)) };
}

export class Miniature {
  constructor(canvas, { yaw, tilt, onTurn = () => {} }) {
    this.canvas = canvas;
    this.motion = new Motion(seconds => this.#paint(seconds));
    this.context = canvas.getContext('2d');
    this.initial = { yaw, tilt, zoom: 1 };
    this.onTurn = onTurn;
    const enabled = () => !!this.build;
    this.cancelGesture = gestures(canvas, {
      enabled,
      drag: (dx, dy) => {
        const unit = Math.PI / Math.max(160, canvas.clientWidth * 0.7);
        this.turn(-dx * unit, dy * unit * 0.62, 1, true);
      },
      pinch: ({ scale }) => this.turn(0, 0, scale, true),
      settle: () => this.redraw(),
    });
    this.clear();
    new ResizeObserver(() => this.redraw()).observe(canvas);
    navigation(canvas, {
      enabled,
      arrows: (x, y) => this.turn(x * Math.PI / 8, y * 0.13),
      zoom: step => this.zoomBy(step),
      reset: () => this.reset(),
      wheel: delta => {
        this.turn(0, 0, Math.exp(clamp(-delta * 0.002, -0.5, 0.5)), true);
        clearTimeout(this.timer);
        this.timer = setTimeout(() => this.redraw(), 120);
      },
    });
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
    if (!this.context) return;
    const key = JSON.stringify(plan);
    if (this.sceneKey === key) return;
    this.sceneKey = key;
    this.build = () => build(plan);
    this.model = null;
    this.moving = false;
    this.motion.show();
  }

  clear() {
    this.build = this.model = this.frame = this.sceneKey = null;
    clearTimeout(this.timer);
    this.motion.clear();
    this.cancelGesture();
    this.canvas.width = this.canvas.height = 0;
    this.reset();
  }

  redraw(moving = false) {
    if (!this.build || !this.context) return;
    this.moving = moving;
    this.motion.redraw();
  }

  #paint(seconds) {
    const w = this.canvas.clientWidth, h = this.canvas.clientHeight;
    if (!w || !h || !this.context) return false;
    this.model ??= this.build();
    const live = seconds !== null && this.model.animated;
    const { width, height } = resolution(w, h, window.devicePixelRatio, this.moving, live);
    if (width !== this.frame?.width || height !== this.frame.height) {
      this.canvas.width = width;
      this.canvas.height = height;
      this.frame = this.context.createImageData(width, height);
    }
    this.model.draw(this.frame, this.camera, seconds);
    this.context.putImageData(this.frame, 0, 0);
    if (this.reported !== this.camera) {
      this.reported = this.camera;
      this.onTurn(this.camera);
    }
    return live;
  }
}
