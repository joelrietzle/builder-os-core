// Independent pixel ground truth. These do not read dimensions or geometry from the PDF fixture.
import assert from "node:assert/strict";
import { inspect, dimensions } from "../public/plan-geometry.mjs";
export function geometryCases() {
  let cases = 0;
  for (const stroke of [4, 7, 10])
    for (const density of [40, 60, 80])
      for (const tone of [25, 135]) {
        const width = density * 12,
          height = density * 7,
          data = new Uint8ClampedArray(width * height * 4).fill(255);
        function rect(x, y, w, h, color) {
          for (let j = y; j < y + h; j++)
            data.fill(color, (j * width + x) * 4, (j * width + x + w) * 4);
        }
        const d = density,
          door = d,
          win = 1.5 * d;
        // Two adjacent rooms with a shared partition, one opening and one thin window stroke per room.
        for (const [x, w] of [
          [d, d * 5],
          [6 * d + stroke, d * 4],
        ]) {
          rect(
            x - stroke,
            d - stroke,
            w + 2 * stroke,
            4 * d + 2 * stroke,
            tone,
          );
          rect(x, d, w, 4 * d, 255);
          rect(x + d, d - stroke, win, stroke, 255);
          rect(x + d, d - Math.floor(stroke / 2), win, 1, tone);
        }
        for (const x of [d - stroke, 10 * d + stroke])
          rect(x, 3 * d, stroke, door, 255);
        const found = inspect({ width, height, data });
        assert.equal(found.length, 2);
        const resolved = dimensions(found, { mm: 5000, px: d * 5 });
        assert.deepEqual(
          resolved.map((r) => [r.length, r.width, r.door, r.win]),
          [
            [5000, 4000, 1000, 1500],
            [4000, 4000, 1000, 1500],
          ],
        );
        cases++;
      }
  const empty = {
    width: 400,
    height: 400,
    data: new Uint8ClampedArray(400 * 400 * 4).fill(255),
  };
  assert.equal(inspect(empty).length, 0);
  console.log(
    `PASS ${cases} adjacent-room layouts at three scales, three wall weights and two contrasts; blank raster abstains`,
  );
}

geometryCases();
