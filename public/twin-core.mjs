export const geom = ({ x, y, w, h }) => ({ x, y, w, h });
export const allocate = (name, x, y, w, h, source = "Ritad") => ({
  name,
  x,
  y,
  w,
  h,
  source,
  checked: false,
});
export const example = () => ({
  rooms: [
    allocate("Vardagsrum", 0, 0, 4800, 4000, "Exempel"),
    allocate("Sovrum", 4800, 0, 3200, 3000, "Exempel"),
    allocate("Hall", 4800, 3000, 3200, 2200, "Exempel"),
  ],
  entry: 1000,
  doors: [
    { a: 0, b: 1, width: 900 },
    { a: 1, b: 2, width: 900 },
  ],
  floor: "A",
  checks: ["", "", "", ""],
  pooled: false,
});
export const bounded = (n, a, b) => Number.isInteger(n) && n >= a && n <= b;
export const valid = (r) =>
  bounded(r.x, -50000, 50000) &&
  bounded(r.y, -50000, 50000) &&
  bounded(r.w, 1000, 20000) &&
  bounded(r.h, 1000, 20000);
export function validate(s) {
  return !!(
    s &&
    ["A", "B"].includes(s.floor) &&
    typeof s.pooled === "boolean" &&
    bounded(s.entry, 500, 2000) &&
    Array.isArray(s.checks) &&
    s.checks.length === 4 &&
    s.checks.every((t) => ["", "yes", "no"].includes(t)) &&
    Array.isArray(s.rooms) &&
    bounded(s.rooms.length, 1, 3) &&
    s.rooms.every(
      (r) =>
        r &&
        valid(r) &&
        typeof r.name === "string" &&
        r.name.length <= 28 &&
        typeof r.checked === "boolean" &&
        ["Ritad", "Ritning", "Exempel", "Ändrad"].includes(r.source),
    ) &&
    Array.isArray(s.doors) &&
    s.doors.length <= 3 &&
    s.doors.every(
      (d) =>
        d &&
        bounded(d.a, 0, s.rooms.length - 1) &&
        bounded(d.b, d.a + 1, s.rooms.length - 1) &&
        bounded(d.width, 500, 2000),
    )
  );
}
export function common(a, b) {
  const left = Math.max(a.x, b.x),
    top = Math.max(a.y, b.y),
    width = Math.min(a.x + a.w, b.x + b.w) - left,
    height = Math.min(a.y + a.h, b.y + b.h) - top;
  if (width === 0 && height > 0)
    return { x: left, y: top, length: height, vertical: true };
  if (height === 0 && width > 0)
    return { x: left, y: top, length: width, vertical: false };
  return null;
}
export const mm = (t) =>
  /^-?\d{1,2}([,.]\d{1,3})?$/.test(t.trim())
    ? Math.round(1000 * Number(t.trim().replace(",", ".")))
    : NaN;
// Find near-rectangular white regions enclosed by dark pixels. Open contours are never auto-closed.
export function detect(data, w, h) {
  const used = new Uint8Array(w * h),
    queue = new Int32Array(w * h);
  const hits = [];
  for (let i = 0; i < used.length; i++)
    used[i] = data[i * 4] + data[i * 4 + 1] + data[i * 4 + 2] < 470 ? 1 : 0;
  function put(i) {
    if (!used[i]) {
      used[i] = 1;
      queue[n++] = i;
    }
  }
  let n;
  for (let i = 0; i < used.length; i++)
    if (!used[i]) {
      n = 0;
      put(i);
      let l = w,
        t = h,
        r = 0,
        b = 0;
      for (let j = 0; j < n; j++) {
        const k = queue[j],
          x = k % w,
          y = Math.floor(k / w);
        l = Math.min(l, x);
        r = Math.max(r, x);
        t = Math.min(t, y);
        b = Math.max(b, y);
        if (x) put(k - 1);
        if (x + 1 < w) put(k + 1);
        if (y) put(k - w);
        if (y + 1 < h) put(k + w);
      }
      const width = r + 1 - l,
        height = b + 1 - t;
      if (
        l > 0 &&
        t > 0 &&
        r < w - 1 &&
        b < h - 1 &&
        width > 24 &&
        height > 24 &&
        width * height > w * h * 0.012 &&
        n / (width * height) > 0.94
      )
        hits.push({ x: l, y: t, w: width, h: height });
    }
  return hits.sort((a, b) => b.w * b.h - a.w * a.h).slice(0, 8);
}
// Collapse narrow wall strokes to a shared centreline (at most 2% of longer image edge).
export function convert(hits, ratio, edge) {
  const rs = hits.map(geom);
  for (const [axis, len] of [
    ["x", "w"],
    ["y", "h"],
  ]) {
    const raw = [
        ...new Set(rs.flatMap((r) => [r[axis], r[axis] + r[len]])),
      ].sort((a, b) => a - b),
      groups = [];
    for (const v of raw) {
      if (groups.length && v - groups.at(-1)[0] <= edge * 0.02)
        groups.at(-1).push(v);
      else groups.push([v]);
    }
    const mean = (g) => g.reduce((a, b) => a + b) / g.length,
      conv = (n) =>
        Math.round(
          ((mean(groups.find((g) => g.includes(n))) - mean(groups[0])) *
            ratio) /
            10,
        ) * 10;
    for (const r of rs) {
      const end = conv(r[axis] + r[len]);
      r[axis] = conv(r[axis]);
      r[len] = end - r[axis];
    }
  }
  return rs.map((r, i) =>
    allocate("Rum " + (i + 1), r.x, r.y, r.w, r.h, "Ritning"),
  );
}
