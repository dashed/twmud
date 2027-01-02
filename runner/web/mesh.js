// Orthographic miniatures, +Y up, north along -Z. A room has a few
// thousand flat faces. Drawing those faces into an ImageData keeps the
// view available on phones and web views without a WebGL context.
// Build the solids once. Posing a joint carries everything attached to
// it, including lamps, without building any new triangles.

const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a, b) => [
  a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0],
];
const unit = a => {
  const size = Math.hypot(...a) || 1;
  return [a[0] / size, a[1] / size, a[2] / size];
};
const ring = (count, at) => Array.from({ length: count }, (_, i) => at(2 * Math.PI * i / count));
const origin = [0, 0, 0];
const identity = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];

// An affine frame, three rows of axes and an offset. Compose frames once
// per joint. All its vertices then share the same local-to-world transform.
function compose(a, b) {
  if (a === identity) return b;
  if (b === identity) return a;
  const c = [];
  for (let i = 0; i < 12; i += 4) {
    for (let j = 0; j < 4; j++) c.push(a[i] * b[j] + a[i + 1] * b[j + 4] + a[i + 2] * b[j + 8]);
    c[i + 3] += a[i + 3];
  }
  return c;
}

function place(a, p, out = []) {
  const x = p[0], y = p[1], z = p[2];
  out[0] = a[0] * x + a[1] * y + a[2] * z + a[3];
  out[1] = a[4] * x + a[5] * y + a[6] * z + a[7];
  out[2] = a[8] * x + a[9] * y + a[10] * z + a[11];
  return out;
}

// Scale and rotate around a local pivot, then translate. A positive yaw
// turns +X towards +Z, as it does when placing scenery on the board.
function transform({ x = 0, y = 0, z = 0, yaw = 0, pitch = 0, roll = 0, sx = 1, sy = 1, sz = 1 }, pivot = origin) {
  const c = Math.cos(yaw), s = Math.sin(yaw);
  let m = [c, 0, -s, x, 0, 1, 0, y, s, 0, c, z];
  if (pitch) {
    const u = Math.cos(pitch), v = Math.sin(pitch);
    m = compose(m, [1, 0, 0, 0, 0, u, -v, 0, 0, v, u, 0]);
  }
  if (roll) {
    const u = Math.cos(roll), v = Math.sin(roll);
    m = compose(m, [u, -v, 0, 0, v, u, 0, 0, 0, 0, 1, 0]);
  }
  for (let i = 0; i < 12; i += 4) {
    m[i] *= sx;
    m[i + 1] *= sy;
    m[i + 2] *= sz;
    m[i + 3] += pivot[i / 4] - (m[i] * pivot[0] + m[i + 1] * pivot[1] + m[i + 2] * pivot[2]);
  }
  return m;
}

// All solids take their base at y, except a round stone which takes its
// centre. Negative paint gives things like a candle their own light.
export class Mesh {
  faces = [];
  lights = [];
  wall = null;
  #frame = identity;
  #joint = null;
  #joints = [];
  #time = null;

  get animated() { return this.#joints.length !== 0; }

  #point(p) {
    const local = place(this.#frame, p);
    if (!this.#joint) return local;
    const world = place(this.#joint.world, local);
    this.#joint.points.push(local, world);
    return world;
  }

  // A local coordinate frame for a whole object, including its lights.
  at(x, y, z, turn, build) {
    const previous = this.#frame;
    this.#frame = compose(previous, transform({ x, y, z, yaw: turn }));
    try { build(); } finally { this.#frame = previous; }
  }

  // Sample time in seconds, independently of frame rate. Children are
  // bound to this joint even when the build places more scenery within it.
  animate(pivot, sample, build) {
    const parent = this.#joint, bind = this.#frame;
    const world = compose(parent?.world ?? identity, bind);
    this.#joint = { parent, bind, world, pivot, sample, points: [] };
    this.#joints.push(this.#joint);
    this.#frame = identity;
    try { build(); } finally {
      this.#frame = bind;
      this.#joint = parent;
    }
  }

  // Parents appear before children. Always work from rest coordinates,
  // so a skipped frame, a pause or going back to a still cannot drift.
  pose(seconds) {
    if (!this.animated || seconds === this.#time) return;
    for (const joint of this.#joints) {
      const { parent, bind, pivot, sample, points } = joint;
      const local = seconds === null ? bind : compose(bind, transform(sample(seconds), pivot));
      joint.world = compose(parent?.world ?? identity, local);
      for (let i = 0; i < points.length; i += 2) place(joint.world, points[i], points[i + 1]);
    }
    this.#time = seconds;
  }

  light(x, y, z, radius, colour) {
    this.lights.push({ at: this.#point([x, y, z]), reach: radius * radius, colour });
  }

  triangle(a, b, c, paint) {
    this.faces.push({ a: this.#point(a), b: this.#point(b), c: this.#point(c), paint, wall: this.wall });
  }

  quad(a, b, c, d, paint) {
    this.triangle(a, b, c, paint);
    this.triangle(a, c, d, paint);
  }

  // Two convex rings with corresponding vertices, clockwise from above.
  solid(base, top, paint, lid = paint) {
    for (let i = 0; i < base.length; i++) {
      const j = (i + 1) % base.length;
      this.quad(base[i], top[i], top[j], base[j], paint);
      if (i > 0 && j !== 0) {
        this.triangle(base[0], base[i], base[j], paint);
        this.triangle(top[0], top[j], top[i], lid);
      }
    }
  }

  box(x, y, z, width, height, depth, paint, lid) {
    const w = width / 2, d = depth / 2;
    const corners = h => [[x - w, h, z - d], [x + w, h, z - d], [x + w, h, z + d], [x - w, h, z + d]];
    this.solid(corners(y), corners(y + height), paint, lid);
  }

  round(x, y, z, radius, top, height, paint, sides = 8, lid) {
    const circle = (r, h) => ring(sides, a => [x + r * Math.cos(a), h, z + r * Math.sin(a)]);
    this.solid(circle(radius, y), circle(top, y + height), paint, lid);
  }

  stone(x, y, z, width, height, depth, paint, sides = 7) {
    const rim = (r, h, turn) => ring(sides, a =>
      [x + width * r * Math.cos(a + turn), y + h * height, z + depth * r * Math.sin(a + turn)]);
    this.solid(rim(0.61, -0.82, 0), rim(1, 0, 0.18), paint);
    this.solid(rim(1, 0, 0.18), rim(0.57, 0.87, 0.4), paint);
  }

  beam(from, to, radius, paint, sides = 5) {
    const axis = unit(sub(to, from));
    const u = unit(cross(axis, Math.abs(axis[1]) < 0.9 ? [0, 1, 0] : [0, 0, 1]));
    const v = cross(u, axis);
    const end = p => ring(sides, a => p.map((c, i) => c + radius * (u[i] * Math.cos(a) + v[i] * Math.sin(a))));
    this.solid(end(from), end(to), paint);
  }
}

// Orthonormal rows of the camera. The last row points back to the eye.
// Looking from the sun uses exactly the same projection and depth test.
function axes(yaw, tilt) {
  const x = Math.sin(yaw), z = Math.cos(yaw);
  const c = Math.cos(tilt), s = Math.sin(tilt);
  return [[z, 0, -x], [s * x, -c, s * z], [c * x, s, c * z]];
}

const shadowSize = 512;

// A depth buffer for a fixed light or for the player's camera. Pixel
// centres are integral. Each scan line includes its left edge only.
function project(faces, axes, target, width, height, scale, depth, visible) {
  depth.fill(-Infinity);
  const [right, down, eye] = axes;
  const cx = (width - 1) / 2 - dot(target, right) * scale;
  const cy = (height - 1) / 2 - dot(target, down) * scale;
  for (let i = 0; i < faces.length; i++) {
    const { a, b, c, wall } = faces[i];
    // Lift off the near walls of the cutaway as the viewer turns it.
    if (visible && wall && dot(wall, eye) > 0.04) continue;
    const ax = cx + dot(a, right) * scale, ay = cy + dot(a, down) * scale;
    const bx = cx + dot(b, right) * scale, by = cy + dot(b, down) * scale;
    const cx1 = cx + dot(c, right) * scale, cy1 = cy + dot(c, down) * scale;
    const area = (bx - ax) * (cy1 - ay) - (by - ay) * (cx1 - ax);
    if (area >= -1e-7) continue;
    const az = dot(a, eye), bz = dot(b, eye), cz = dot(c, eye);
    const dx = ((bz - az) * (cy1 - ay) - (cz - az) * (by - ay)) / area;
    const dy = ((bx - ax) * (cz - az) - (cx1 - ax) * (bz - az)) / area;
    let x0 = ax, y0 = ay, x1 = bx, y1 = by, x2 = cx1, y2 = cy1;
    if (y0 > y1) { [x0, x1] = [x1, x0]; [y0, y1] = [y1, y0]; }
    if (y1 > y2) { [x1, x2] = [x2, x1]; [y1, y2] = [y2, y1]; }
    if (y0 > y1) { [x0, x1] = [x1, x0]; [y0, y1] = [y1, y0]; }
    const long = (x2 - x0) / (y2 - y0);
    const upper = (x1 - x0) / (y1 - y0);
    const lower = (x2 - x1) / (y2 - y1);
    const end = Math.min(height, Math.ceil(y2));
    for (let y = Math.max(0, Math.ceil(y0)); y < end; y++) {
      const p = x0 + (y - y0) * long;
      const q = y < y1 ? x0 + (y - y0) * upper : x1 + (y - y1) * lower;
      const left = Math.max(0, Math.ceil(Math.min(p, q)));
      const stop = y * width + Math.min(width, Math.ceil(Math.max(p, q)));
      let z = az + (left - ax) * dx + (y - ay) * dy;
      for (let k = y * width + left; k < stop; k++, z += dx) {
        if (z <= depth[k]) continue;
        depth[k] = z;
        if (visible) visible[k] = i;
      }
    }
  }
}

// Reuse two RGB swatches per face. The sun and each lamp are evaluated
// at the new pose, without allocating a new palette on every frame.
function shade({ a, b, c, paint }, lamps, sun, ambient, key, colours, index) {
  const base = Math.abs(paint);
  const r = base >> 16 & 255, g = base >> 8 & 255, b0 = base & 255;
  if (paint < 0) {
    colours[index] = colours[index + 3] = r;
    colours[index + 1] = colours[index + 4] = g;
    colours[index + 2] = colours[index + 5] = b0;
    return;
  }
  const normal = unit(cross(sub(b, a), sub(c, a)));
  const sky = 0.78 + normal[1] * 0.22;
  const lit = Math.max(0, dot(normal, sun));
  let red = r * ambient[0] * sky, green = g * ambient[1] * sky, blue = b0 * ambient[2] * sky;
  const x = (a[0] + b[0] + c[0]) / 3;
  const y = (a[1] + b[1] + c[1]) / 3;
  const z = (a[2] + b[2] + c[2]) / 3;
  for (const { at, reach, colour } of lamps) {
    const dx = at[0] - x, dy = at[1] - y, dz = at[2] - z;
    const d = dx * dx + dy * dy + dz * dz;
    if (d >= reach) continue;
    const facing = dot(normal, unit([dx, dy, dz]));
    const power = (1 - d / reach) ** 2 * (0.18 + Math.max(0, facing));
    red += (r + 40) * power * colour[0];
    green += (g + 40) * power * colour[1];
    blue += (b0 + 40) * power * colour[2];
  }
  colours[index] = red;
  colours[index + 1] = green;
  colours[index + 2] = blue;
  colours[index + 3] = red + r * lit * key[0];
  colours[index + 4] = green + g * lit * key[1];
  colours[index + 5] = blue + b0 * lit * key[2];
}

// A scene sets the minimum field of view. A tall weapon, wings or a
// corner of a building may need more. Measure all the geometry once in
// concentric bands so a turn never clips the model or changes its size.
function framing(faces, [cx, cy, cz], span, minHeight) {
  const step = span / 96;
  const diameter = radius => 2 * radius * 1.05; // Leave a margin on both sides.
  const rise = [];
  function include([x, y, z]) {
    const r = Math.ceil(Math.hypot(x - cx, z - cz) / step);
    rise[r] = Math.max(rise[r] ?? 0, Math.abs(y - cy));
  }
  for (const { a, b, c } of faces) {
    include(a);
    include(b);
    include(c);
  }
  const width = Math.max(span, diameter((rise.length - 1) * step));
  return {
    width,
    scale(w, h, tilt) {
      const s = Math.abs(Math.sin(tilt)), c = Math.abs(Math.cos(tilt));
      let half = 0;
      rise.forEach((y, r) => { half = Math.max(half, y * c + r * step * s); });
      return Math.min(w / width, h / Math.max(minHeight, diameter(half)));
    },
  };
}

export class Model {
  #time = null;

  constructor(mesh, { azimuth, elevation, ambient, key }, { target, span, minHeight = span }) {
    this.mesh = mesh;
    this.ambient = ambient;
    this.key = key;
    mesh.pose(null);
    this.target = target;
    this.faces = mesh.faces;
    this.framing = framing(this.faces, target, span, minHeight);
    this.shadowScale = shadowSize / (this.framing.width * 1.21);
    this.sun = axes(azimuth, elevation);
    this.shadow = new Float32Array(shadowSize * shadowSize);
    this.colours = new Uint8ClampedArray(this.faces.length * 6);
    this.#light();
  }

  get animated() { return this.mesh.animated; }

  #light() {
    for (let i = 0; i < this.faces.length; i++) {
      shade(this.faces[i], this.mesh.lights, this.sun[2], this.ambient, this.key, this.colours, i * 6);
    }
    project(this.faces, this.sun, this.target, shadowSize, shadowSize, this.shadowScale, this.shadow);
  }

  // Reproject visible pixels into the light's view. The slight bias
  // keeps a triangle from casting a shadow on its own surface.
  draw({ width, height, data }, { yaw, tilt, zoom }, seconds = null) {
    if (this.animated) {
      this.mesh.pose(seconds);
      if (this.#time !== seconds) this.#light();
      this.#time = seconds;
    }
    const camera = axes(yaw, tilt);
    const scale = this.framing.scale(width, height, tilt) * zoom;
    if (this.depth?.length !== width * height) {
      this.depth = new Float32Array(width * height);
      this.visible = new Uint32Array(width * height);
    }
    const { depth, visible, shadow, shadowScale, target, colours } = this;
    data.fill(0);
    project(this.faces, camera, target, width, height, scale, depth, visible);
    const [u, v, w] = this.sun.map(axis => camera.map(c => dot(c, axis)));
    const tx = dot(target, camera[0]), ty = dot(target, camera[1]);
    const mid = (shadowSize - 1) / 2;
    const su = mid - dot(target, this.sun[0]) * shadowScale;
    const sv = mid - dot(target, this.sun[1]) * shadowScale;
    for (let row = 0, k = 0; row < height; row++) {
      const y = ty + (row - (height - 1) / 2) / scale;
      for (let column = 0; column < width; column++, k++) {
        const z = depth[k];
        if (z === -Infinity) continue;
        const x = tx + (column - (width - 1) / 2) / scale;
        const i = Math.round(su + shadowScale * (x * u[0] + y * u[1] + z * u[2]));
        const j = Math.round(sv + shadowScale * (x * v[0] + y * v[1] + z * v[2]));
        const d = x * w[0] + y * w[1] + z * w[2];
        const shade = i >= 0 && j >= 0 && i < shadowSize && j < shadowSize && shadow[j * shadowSize + i] > d + 1.85 / shadowScale;
        const start = visible[k] * 6 + (shade ? 0 : 3);
        data[4 * k] = colours[start];
        data[4 * k + 1] = colours[start + 1];
        data[4 * k + 2] = colours[start + 2];
        data[4 * k + 3] = 255;
      }
    }
  }
}
