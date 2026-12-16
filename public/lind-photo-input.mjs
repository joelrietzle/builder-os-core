// Inspect dimensions before decoding a full camera frame. Restrict the input to
// JPEG / still PNG; HTML, SVG, animated images and mislabeled files don't qualify.
export function inspect(bytes, type) {
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const fail = () => {
    throw new Error("Välj en vanlig JPG- eller PNG-bild, högst 12 MB.");
  };
  let w = 0,
    h = 0;
  if (
    type === "image/png" &&
    v.getUint32(0) === 0x89504e47 &&
    v.getUint32(4) === 0xd0a1a0a &&
    v.getUint32(8) === 13 &&
    v.getUint32(12) === 0x49484452
  ) {
    w = v.getUint32(16);
    h = v.getUint32(20);
    for (let i = 8; i + 12 <= bytes.length; i += 12 + v.getUint32(i)) {
      const chunk = v.getUint32(i + 4);
      if (chunk === 0x6163544c) fail();
      if (chunk === 0x49444154) break;
    }
  } else if (type === "image/jpeg" && v.getUint16(0) === 0xffd8) {
    for (let i = 2; i + 8 < bytes.length;) {
      if (bytes[i++] !== 255) fail();
      while (bytes[i] === 255) i++;
      const marker = bytes[i++],
        n = v.getUint16(i);
      if (n < 2 || i + n > bytes.length || marker === 218 || marker === 217)
        fail();
      if ([192, 193, 194].includes(marker)) {
        if (n < 8) fail();
        h = v.getUint16(i + 3);
        w = v.getUint16(i + 5);
        break;
      }
      i += n;
    }
  } else fail();
  if (!w || !h) fail();
  if (
    w * h > 25000000 ||
    Math.max(w, h) > 8192 ||
    Math.min(w, h) < 200 ||
    w > 4 * h ||
    h > 4 * w
  )
    throw new Error(
      "Välj ett rumsfoto på 200–8 192 px per sida, högst 25 megapixlar. Undvik panoramor.",
    );
  return w * h;
}
