// Pixel geometry only. Retain the untouched mask to inspect every bridged gap.
import { detect } from "./twin-core.mjs";
const range = (n) => Array.from({ length: n }, (_, i) => i);
function bridge(original, out, w, h, vertical) {
  const size = vertical ? h : w,
    lines = vertical ? w : h,
    step = vertical ? w : 1;
  const limit = Math.max(w, h) * 0.18;
  for (let j = 0; j < lines; j++) {
    const base = vertical ? j : j * w;
    let last = -1,
      previous = 0;
    for (let i = 0; i < size;) {
      if (!original[base + i * step]) {
        i++;
        continue;
      }
      const start = i;
      while (i < size && original[base + i * step]) i++;
      const run = i - start,
        gap = start - last;
      if (
        last >= 0 &&
        gap <= limit &&
        Math.min(run, previous) >= 6 &&
        Math.max(run, previous) >= Math.max(20, gap * 0.63)
      ) {
        for (let t = last; t < start; t++) out[base + t * step] = 1;
      }
      last = i;
      previous = run;
    }
  }
}
// Infer thickness from real bearing strokes, never from the repaired mask.
function edgeSignals(mask, w, h, box, side) {
  const vertical = side === "left" || side === "right",
    size = vertical ? box.h : box.w;
  const pixel = (i, d) => {
    const x = vertical
      ? side === "left"
        ? box.x - d - 1
        : box.x + box.w + d
      : box.x + i;
    const y = vertical
      ? box.y + i
      : side === "top"
        ? box.y - d - 1
        : box.y + box.h + d;
    return x >= 0 && y >= 0 && x < w && y < h ? mask[y * w + x] : 0;
  };
  const depth = Math.ceil(Math.max(w, h) * 0.026);
  const runs = range(size).map((i) => {
    let d = 0;
    while (d < depth && pixel(i, d)) d++;
    return d;
  });
  const thick = [...runs].sort((a, b) => a - b)[Math.floor(size * 0.8)];
  const signals = [];
  for (let i = 0; i < size;) {
    if (runs[i] >= Math.max(1, thick * 0.6)) {
      i++;
      continue;
    }
    const start = i;
    let line = 0;
    while (i < size && runs[i] < Math.max(1, thick * 0.6)) {
      for (let d = 0; d < thick; d++)
        if (pixel(i, d)) {
          line++;
          break;
        }
      i++;
    }
    const length = i - start;
    if (length >= Math.max(8, thick * 1.3) && start >= 3 && i <= size - 3) {
      const kind =
        line / length > 0.8
          ? "window"
          : line / length < 0.2
            ? "door"
            : "uncertain";
      signals.push({ kind, start, length, side, vertical });
    }
  }
  return { signals, support: runs.filter((n) => n > 0).length / size, thick };
}
export function inspect({ data, width: w, height: h }) {
  if (w * h > 1440000 || w < 60 || h < 60 || data.length !== w * h * 4)
    throw Error("Kontrollera bildstorleken.");
  const raw = new Uint8Array(w * h);
  for (let i = 0; i < raw.length; i++)
    raw[i] = data[i * 4] + data[i * 4 + 1] + data[i * 4 + 2] < 470;
  const fixed = raw.slice();
  for (const v of [false, true]) bridge(raw, fixed, w, h, v);
  const rgba = new Uint8ClampedArray(data.length).fill(255);
  for (let i = 0; i < raw.length; i++)
    if (fixed[i]) rgba.fill(0, i * 4, i * 4 + 3);
  const hits = detect(rgba, w, h).flatMap((box) => {
    const edges = ["top", "bottom", "left", "right"].map((side) =>
      edgeSignals(raw, w, h, box, side),
    );
    if (edges.some((e) => e.support < 0.38 || e.thick < 2)) return [];
    const signals = edges.flatMap((e) => e.signals);
    return [{ ...box, signals }];
  });
  return hits.sort((a, b) => (Math.abs(a.y - b.y) < 6 ? a.x - b.x : a.y - b.y));
}
export function inside(b, x, y) {
  return x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
}
export function overlaps(a, b) {
  return (
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
  );
}
const cm = (v) => Math.round(v / 10) * 10;
export function annotated(boxes, labels, names) {
  return boxes.map((b) => {
    const lines = labels
      .filter((l) => inside(b, l.x, l.y))
      .map((l) => l.text.trim().toLowerCase());
    const matched = names.filter((name) => lines.includes(name.toLowerCase()));
    const excluded = lines.some((t) =>
      /^(?:wc|bad|badrum|kök|dusch|tvättstuga|balkong|garage|våtrum|trappa|kitchen|bathroom)\b/u.test(
        t,
      ),
    );
    const dimensions = lines
      .map((t) => t.match(/^(\d{4,5})\s*[x×]\s*(\d{4,5})\s*mm$/))
      .filter(Boolean);
    const printed =
      dimensions.length === 1
        ? [Number(dimensions[0][1]), Number(dimensions[0][2])]
        : null;
    return {
      ...b,
      name: matched.length === 1 && !excluded ? matched[0] : "",
      excluded,
      printed,
      conflict: dimensions.length > 1,
    };
  });
}
export function dimensions(boxes, reference) {
  const samples = boxes
    .flatMap((b) => (b.printed ? [b.printed[0] / b.w, b.printed[1] / b.h] : []))
    .sort((a, b) => a - b);
  const ratio = reference
    ? reference.mm / reference.px
    : samples[Math.floor(samples.length / 2)];
  if (!boxes.length) throw Error("Välj rum på ritningen.");
  if (!Number.isFinite(ratio) || ratio <= 0)
    throw Error("Ange ett känt innermått för att bestämma skalan.");
  if (
    reference &&
    (!Number.isInteger(reference.mm) ||
      reference.mm < 500 ||
      reference.mm > 20000 ||
      !Number.isInteger(reference.px) ||
      reference.px < 40 ||
      reference.px > 1200)
  )
    throw Error("Använd ett säkert innermått på 500–20 000 mm.");
  if (
    boxes.some((b) => b.conflict) ||
    samples.some((n) => Math.abs(n / ratio - 1) > 0.02)
  )
    throw Error(
      "Motstridiga mått eller förvrängd ritning. Kontrollera underlaget eller ange måtten manuellt.",
    );
  return boxes.map((b) => {
    const [length, width] = b.printed || [cm(b.w * ratio), cm(b.h * ratio)];
    if ([length, width].some((n) => n < 1000 || n > 12000))
      throw Error("Kontrollera skalan. Rummens sidor ska vara 1–12 m.");
    const doors = b.signals.filter((s) => s.kind === "door"),
      windows = b.signals.filter((s) => s.kind === "window");
    const door =
      doors.length === 1 && doors[0].vertical ? cm(doors[0].length * ratio) : 0;
    const win =
      windows.length > 0 &&
      windows.length <= 3 &&
      windows.every(
        (s) =>
          !s.vertical &&
          s.side === windows[0].side &&
          Math.abs(s.length - windows[0].length) <= 1,
      )
        ? cm(windows[0].length * ratio)
        : 0;
    return {
      length,
      width,
      door: door >= 600 && door <= 1500 ? door : 0,
      win: win >= 300 && win <= 3000 ? win : 0,
      count: windows.length,
      method: b.printed ? "printed" : "scaled",
      ratio,
    };
  });
}
