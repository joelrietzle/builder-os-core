import assert from "node:assert/strict";
import { render, selectArea, brush, expand } from "../public/lind-surfaces.mjs";
import { inspect } from "../public/lind-photo-input.mjs";
const image = Buffer.alloc(64);
image.set([255,216,255,192,0,17,8,4,0,6,0,3]);
assert(inspect(image, "image/jpeg") > 1e6);
assert.throws(() => inspect(image, "image/png"));
assert.throws(() => inspect(image.subarray(0, 8), "image/jpeg"));
const png = Buffer.alloc(64);
png.write("89504e470d0a1a0a0000000d49484452", "hex");
png.writeUInt32BE(5000, 16);
png.writeUInt32BE(5001, 20);
assert.throws(() => inspect(png, "image/png"));
png.writeUInt32BE(4000, 20);
assert.equal(inspect(png, "image/png"), 20000000);
png.write("acTL", 37);
assert.throws(() => inspect(png, "image/png"));
const w = 120,
  h = 80,
  mask = expand(null, w, h),
  source = new Uint8ClampedArray(w * h * 4);
for (let i = 0; i < mask.length; i++)
  source.set(i % w < 60 ? [120, 100, 100, 255] : [170, 180, 180, 255], i * 4);
selectArea(mask, w, h, source, [2, 34], 1);
assert.equal(mask.filter((m) => m === 1).length, 4800);
brush(mask, w, h, [3, 79], [119, 79], 5, 2);
assert.equal(mask[mask.length - 1], 2);
assert.equal(mask[74 * w - 1], 0);
const white = { floor: "A", shade: "white" },
  old = source.slice(),
  draw = (finish, angle = 0.5) => render(source, w, h, mask, finish, angle),
  a = draw(white),
  b = draw({ ...white, floor: "B" }),
  c = draw({ ...white, shade: "linen" });
assert.deepEqual(old, source);
assert.deepEqual(a, draw(white));
assert.notDeepEqual(a, draw(white, 0.4));
for (let i = 0; i < mask.length; i++)
  for (let k = 4 * i; k < 4 * i + 4; k++) {
    if (!mask[i]) assert.equal(a[k], source[k]);
    if (mask[i] !== 2) assert.equal(a[k], b[k]);
    if (mask[i] !== 1) assert.equal(a[k], c[k]);
  }
mask.fill(0);
assert.deepEqual(draw(white), source);
console.log(
  "PASS 9600 pixels: isolated edits, repeatable grain, perspective, original restoration, edge-safe brush, header checks including animated and oversize PNG",
);
import { oakTile } from "../public/lind-surfaces.mjs";
mask.fill(1, 0, 100);
mask.fill(2, 3300);
const tile = oakTile(
  new Uint8Array([133, 0, 0, 0, 93, 0, 0, 0, 188, 0, 0, 0, 117, 0, 0, 0]),
  2,
);
const textured = (extra = {}) =>
  render(source, w, h, mask, white, 0.43, false, { tile, ...extra });
const oak = textured(),
  glow = textured({ light: "warm" }),
  shifted = textured({ horizon: 0.32 });
assert.notDeepEqual(oak, glow);
assert.notDeepEqual(oak, shifted);
assert.notDeepEqual(oak, draw(white, 0.43));
assert.deepEqual(textured({ tile: null }), draw(white, 0.43));
for (let p = 0; p < mask.length; p++)
  for (let k = p * 4; k < p * 4 + 4; k++) {
    if (!mask[p] || k % 4 === 3) assert.equal(glow[k], old[k]);
    if (mask[p] !== 2) assert.equal(oak[k], shifted[k]);
  }
console.log(
  "PASS photographic grain interpolation, horizon, light, untouched pixels, fallback",
);
