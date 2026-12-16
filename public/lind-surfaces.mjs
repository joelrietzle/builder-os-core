// Local preview only. Pixels never represent lengths, room geometry or cost.
// 0 original, 1 wall, 2 floor. The built-in example has hand-drawn outlines,
// independent of model availability. Uploaded images always take a separate path.
export function exampleMask(w, h) {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const g = c.getContext("2d");
  g.scale(w / 1000, h / 666);
  function poly(points) {
    g.beginPath();
    for (let i = 0; i < points.length; i += 2)
      g.lineTo(points[i], points[i + 1]);
    g.closePath();
    g.fill();
  }
  g.fillStyle = "red";
  poly([0, 44, 159, 153, 155, 350, 137, 348, 0, 357]);
  poly([
    158, 153, 403, 156, 394, 209, 398, 212, 400, 339, 464, 339, 464, 214, 479,
    208, 470, 156, 671, 153, 677, 178, 697, 181, 696, 207, 670, 222, 665, 157,
    641, 158, 640, 208, 549, 208, 550, 157, 511, 157, 513, 345, 465, 349, 408,
    344, 358, 341, 342, 344, 343, 157, 306, 157, 305, 207, 209, 207, 208, 159,
    162, 159,
  ]);
  poly([
    231, 375, 305, 375, 305, 385, 291, 392, 289, 441, 260, 441, 260, 386, 231,
    384,
  ]);
  poly([578, 375, 641, 375, 641, 440, 605, 440, 606, 394, 580, 382]);
  poly([
    695, 181, 999, 10, 999, 72, 862, 135, 862, 163, 801, 187, 801, 293, 776,
    295, 776, 199, 715, 199, 695, 208,
  ]);
  g.globalCompositeOperation = "destination-out";
  g.beginPath();
  g.arc(23, 197, 17, 0, Math.PI * 2);
  g.fill();
  g.globalCompositeOperation = "source-over";
  g.fillStyle = "blue";
  poly([
    0, 578, 92, 580, 251, 465, 254, 456, 293, 456, 297, 482, 270, 482, 126, 619,
    775, 619, 617, 482, 595, 482, 601, 456, 657, 455, 703, 487, 704, 498, 829,
    570, 829, 573, 920, 622, 920, 666, 0, 666,
  ]);
  const a = g.getImageData(0, 0, w, h).data;
  return Uint8Array.from({ length: w * h }, (_, i) =>
    a[4 * i + 3] < 128 ? 0 : a[4 * i] === 255 ? 1 : 2,
  );
}
// Prefer omissions to painting over objects. Leave deep shadows on bright
// walls and small disconnected islands untouched. Only applied to predictions.
function conservative(labels, w, h, source) {
  const luma = new Uint8Array(labels.length),
    hist = new Uint32Array(256);
  let n = 0;
  for (let i = 0; i < labels.length; i++)
    if (labels[i] === 1) {
      const j = i * 4;
      luma[i] =
        (source[j] * 54 + source[j + 1] * 183 + source[j + 2] * 19) >> 8;
      hist[luma[i]]++;
      n++;
    }
  let threshold = 0;
  for (let i = 0, k = 0; i < 256; i++) {
    k += hist[i];
    if (k >= n * 0.68) {
      threshold = i * 0.51;
      break;
    }
  }
  for (let i = 0; i < labels.length; i++)
    if (labels[i] === 1 && luma[i] < threshold) labels[i] = 0;
  const seen = new Uint8Array(labels.length),
    queue = new Int32Array(labels.length);
  for (let i = 0; i < labels.length; i++) {
    if (!labels[i] || seen[i]) continue;
    const type = labels[i];
    let count = 0;
    const add = (k) => {
      if (labels[k] === type && !seen[k]) {
        seen[k] = 1;
        queue[count++] = k;
      }
    };
    add(i);
    for (let j = 0; j < count; j++) {
      const k = queue[j];
      if (k % w) add(k - 1);
      if (k % w !== w - 1) add(k + 1);
      if (k >= w) add(k - w);
      if (k + w < w * h) add(k + w);
    }
    if (count < labels.length * 0.0025)
      for (let j = 0; j < count; j++) labels[queue[j]] = 0;
  }
}
export function expand(prediction, w, h) {
  const mask = new Uint8Array(w * h);
  if (!prediction) return mask;
  const { data, width, height } = prediction;
  // A small majority filter removes isolated flecks without growing into other objects.
  const clean = data.slice();
  for (let y = 1; y < height - 1; y++)
    for (let x = 1; x < width - 1; x++) {
      const i = y * width + x;
      if (!data[i]) continue;
      let count = 0;
      for (let j = i - width; j <= i + width; j += width)
        for (let k = j - 1; k <= j + 1; k++) if (data[i] === data[k]) count++;
      if (count < 5) clean[i] = 0;
    }
  if (prediction.source) conservative(clean, width, height, prediction.source);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++)
      mask[y * w + x] =
        clean[
          Math.floor((y * height) / h) * width + Math.floor((x * width) / w)
        ];
  return mask;
}
export function brush(mask, w, h, from, to, r, value) {
  const dx = to[0] - from[0],
    dy = to[1] - from[1],
    steps = Math.max(1, Math.ceil(Math.hypot(dx, dy) / Math.max(1, r * 0.45)));
  for (let k = 0; k <= steps; k++) {
    const cx = from[0] + (dx * k) / steps,
      cy = from[1] + (dy * k) / steps;
    for (
      let y = Math.max(0, Math.ceil(cy - r));
      y <= Math.min(h - 1, cy + r);
      y++
    ) {
      const span = Math.sqrt(Math.max(0, r * r - (y - cy) ** 2));
      mask.fill(
        value,
        y * w + Math.max(0, Math.ceil(cx - span)),
        y * w + Math.min(w, Math.floor(cx + span) + 1),
      );
    }
  }
}
// Connected colour pick never crosses an existing mask boundary. Mark visited
// before enqueueing, including when restoring original pixels under the brush.
export function selectArea(mask, w, h, pixels, [x, y], value) {
  const start = y * w + x,
    old = mask[start];
  if (old === value) return;
  const stack = new Int32Array(w * h);
  let n = 0;
  function add(i) {
    if (mask[i] !== old) return;
    let distance = 0;
    for (let k = 0; k < 3; k++)
      distance += (pixels[i * 4 + k] - pixels[start * 4 + k]) ** 2;
    const tolerance = value === 0 ? 46 : 29;
    if (distance > 3 * tolerance * tolerance) return;
    mask[i] = value;
    stack[n++] = i;
  }
  add(start);
  while (n) {
    const i = stack[--n];
    if (i % w) add(i - 1);
    if (i % w !== w - 1) add(i + 1);
    if (i >= w) add(i - w);
    if (i + w < w * h) add(i + w);
  }
}
// Normalize the local CC0 diffuse texture to a luminance multiplier. The
// physical board size is unknown: this maps repeating image coordinates only.
export function oakTile(data, size) {
  const values = new Float32Array(size * size);
  for (let i = 0; i < values.length; i++)
    values[i] = Math.min(1.32, Math.max(0.58, 1 + (data[4 * i] - 125) * 0.01));
  return { values, size };
}
function oak(x, y, w, h, angle, scene) {
  // A virtual vanishing point controls board convergence, not physical scale.
  const z = Math.max(0.16, y / h - (scene?.horizon ?? 0.44)),
    u = 12 * ((x / w - angle) / z),
    v = 2.3 / z;
  if (scene?.tile) {
    const { size, values } = scene.tile;
    // Rotate the long grain towards the selected vanishing point; wrap and
    // bilinearly interpolate for smooth fractional motion in perspective.
    const sx = v * size * 0.14,
      sy = u * size * 0.112;
    const a = Math.floor(sx),
      b = Math.floor(sy),
      dx = sx - a,
      dy = sy - b;
    const i = a % size,
      j = ((b % size) + size) % size,
      ii = (i + 1) % size,
      jj = (j + 1) % size;
    return (
      (values[j * size + i] * (1 - dx) + values[j * size + ii] * dx) *
        (1 - dy) +
      (values[jj * size + i] * (1 - dx) + values[jj * size + ii] * dx) * dy
    );
  }
  const strip = Math.floor(u),
    seam = v + ((strip * 7) % 11) * 0.23,
    board = Math.floor(seam);
  const t = u - strip,
    grain =
      t * 90 +
      1.6 * Math.sin(v * 1.6 + strip) +
      0.85 * Math.sin(t * 17 + v * 0.93);
  const shade =
    Math.sin(strip * 217 + board * 591) * 0.055 +
    Math.sin(grain) * 0.023 +
    Math.sin(grain * 0.37) * 0.032 +
    Math.sin(grain * 3.1) * 0.016;
  return (t < 0.025 || seam - board < 0.011 ? 0.82 : 1) + shade;
}
export function render(
  source,
  w,
  h,
  mask,
  finish,
  angle,
  highlight = false,
  scene,
) {
  const lighting =
    scene?.light === "warm"
      ? [1.035, 0.924, 0.765]
      : scene?.light === "cool"
        ? [0.925, 0.974, 1.04]
        : [1, 1, 1];
  const out = source.slice(),
    wall = finish.shade === "linen" ? [225, 193, 153] : [246, 244, 232],
    floor = finish.floor === "A" ? [218, 179, 128] : [121, 78, 52];
  // Anchor the new finish to a high midtone of the selected surface so that
  // local shadows, highlights and small source details stay visible.
  const hist = [null, new Uint32Array(256), new Uint32Array(256)],
    counts = [0, 0, 0];
  const lum = (i) =>
    (source[i] * 54 + source[i + 1] * 183 + source[i + 2] * 19) >> 8;
  for (let p = 0; p < mask.length; p++)
    if (mask[p]) {
      hist[mask[p]][lum(p * 4)]++;
      counts[mask[p]]++;
    }
  const anchors = counts.map((n, k) => {
    let v = 0,
      needed = n * 0.67;
    while (needed > 0 && v < 255) needed -= hist[k][v++];
    return Math.max(50, v);
  });
  for (let p = 0; p < mask.length; p++) {
    const type = mask[p];
    if (!type) continue;
    const i = p * 4,
      x = p % w,
      y = Math.floor(p / w),
      l = lum(i),
      anchor = anchors[type];
    const tint = highlight
      ? type === 1
        ? [16, 204, 182]
        : [255, 133, 29]
      : type === 1
        ? wall
        : floor;
    const texture =
      type === 2 && !highlight ? oak(x, y, w, h, angle, scene) : 1;
    const ratio = (l + 16) / (anchor + 16),
      gain = (ratio < 1 ? Math.sqrt(ratio) : 1) * texture;
    const gloss = Math.max(0, (l - anchor) / (270 - anchor));
    const edge =
      (x && mask[p - 1] !== type) ||
      (x < w - 1 && mask[p + 1] !== type) ||
      (y && mask[p - w] !== type) ||
      (y < h - 1 && mask[p + w] !== type);
    const a = highlight ? 0.61 : edge ? 0.46 : 0.93;
    for (let k = 0; k < 3; k++)
      out[i + k] =
        source[i + k] * (1 - a) +
        a *
          (highlight
            ? tint[k]
            : lighting[k] * (tint[k] * gain + (255 - tint[k]) * gloss));
  }
  return out;
}
