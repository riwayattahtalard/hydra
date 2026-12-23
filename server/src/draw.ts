// Draws a badge as a PNG: the app's small pictures don't read SVG. Only what
// the badges use: filled shapes, and lines with round ends, which are simply
// every point close enough to the line.

import { crc32, deflateSync } from "node:zlib";

type Point = [x: number, y: number];
export type Shape = { path: string; color: string; line?: number };

/** An SVG path (M L H V C A Z and their lowercase) as straight pieces. */
export function flatten(path: string): Point[][] {
  const lines: Point[][] = [];
  let [x, y] = [0, 0];
  let line: Point[] = [];
  const to = (nx: number, ny: number) => line.push([(x = nx), (y = ny)]);
  for (const [, command = "", rest = ""] of path.matchAll(/([MLHVCAZ])([^MLHVCAZ]*)/gi)) {
    const numbers = (rest.match(/-?(?:\d+\.?\d*|\.\d+)/g) ?? []).map(Number);
    const kind = command.toUpperCase();
    const relative = command !== kind;
    const size = { M: 2, L: 2, H: 1, V: 1, C: 6, A: 7, Z: 0 }[kind]!;
    if (kind === "Z") {
      if (line.length) to(...line[0]!);
      continue;
    }
    for (let i = 0; i + size <= numbers.length; i += size) {
      const n = numbers.slice(i, i + size);
      const [ox, oy] = relative ? [x, y] : [0, 0];
      if (kind === "M" && i === 0) {
        lines.push((line = []));
        to(ox + n[0]!, oy + n[1]!);
      } else if (kind === "M" || kind === "L") to(ox + n[0]!, oy + n[1]!);
      else if (kind === "H") to(ox + n[0]!, y);
      else if (kind === "V") to(x, oy + n[0]!);
      else if (kind === "C") {
        const [x0, y0] = [x, y];
        const [x1, y1, x2, y2, x3, y3] = n.map((value, index) => value + (index % 2 ? oy : ox)) as [number, number, number, number, number, number];
        for (let step = 1; step <= 12; step++) {
          const [t, u] = [step / 12, 1 - step / 12];
          const at = (a: number, b: number, c: number, d: number) => u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d;
          to(at(x0, x1, x2, x3), at(y0, y1, y2, y3));
        }
      } else arc(n[0]!, n[3] === 1, n[4] === 1, ox + n[5]!, oy + n[6]!);
    }
  }
  /** A piece of a circle: both radii are the same here. */
  function arc(radius: number, large: boolean, sweep: boolean, ex: number, ey: number) {
    const [dx, dy] = [ex - x, ey - y];
    const chord = Math.hypot(dx, dy);
    if (!chord) return;
    const r = Math.max(radius, chord / 2);
    const away = Math.sqrt(Math.max(0, r * r - (chord * chord) / 4)) * (large === sweep ? -1 : 1);
    const [cx, cy] = [(x + ex) / 2 - (dy / chord) * away, (y + ey) / 2 + (dx / chord) * away];
    const start = Math.atan2(y - cy, x - cx);
    let turn = Math.atan2(ey - cy, ex - cx) - start;
    if (sweep && turn <= 0) turn += 2 * Math.PI;
    if (!sweep && turn >= 0) turn -= 2 * Math.PI;
    const steps = Math.max(2, Math.ceil(Math.abs(turn) * 8));
    for (let step = 1; step < steps; step++) to(cx + r * Math.cos(start + (turn * step) / steps), cy + r * Math.sin(start + (turn * step) / steps));
    to(ex, ey);
  }
  return lines;
}

/** How much of each pixel a shape covers. `unit`: the size of a pixel. */
function coverage(lines: Point[][], size: number, unit: number, width?: number): Float32Array {
  const near = new Float32Array(size * size).fill(Infinity);
  const crossed: number[][] = Array.from({ length: size }, () => []);
  // Only the pixels a piece can touch: the others are plainly in or out
  const reach = (width ?? 0) / 2 + unit;
  const pixel = (at: number) => Math.min(size - 1, Math.max(0, Math.floor(at / unit)));
  for (const line of lines) {
    for (let i = 1; i < line.length; i++) {
      const [[ax, ay], [bx, by]] = [line[i - 1]!, line[i]!];
      const [dx, dy] = [bx - ax, by - ay];
      const length = dx * dx + dy * dy || 1;
      for (let row = pixel(Math.min(ay, by) - reach); row <= pixel(Math.max(ay, by) + reach); row++) {
        const y = (row + 0.5) * unit;
        if (ay > y !== by > y) crossed[row]!.push(ax + ((y - ay) * dx) / dy);
        for (let column = pixel(Math.min(ax, bx) - reach); column <= pixel(Math.max(ax, bx) + reach); column++) {
          const x = (column + 0.5) * unit;
          const t = Math.min(1, Math.max(0, ((x - ax) * dx + (y - ay) * dy) / length));
          const distance = Math.hypot(x - ax - t * dx, y - ay - t * dy);
          if (distance < near[row * size + column]!) near[row * size + column] = distance;
        }
      }
    }
  }
  return near.map((distance, at) => {
    const x = ((at % size) + 0.5) * unit;
    const inside = width === undefined && crossed[Math.floor(at / size)]!.filter((edge) => x < edge).length % 2 === 1;
    const depth = width === undefined ? (inside ? distance : -distance) : width / 2 - distance;
    return Math.min(1, Math.max(0, depth / unit + 0.5));
  });
}

/** The shapes, one over the other, on a clear square of `box` units, `size` pixels wide. */
export function drawPng(shapes: Shape[], box: number, size: number): Buffer {
  const unit = box / size;
  const rows = Buffer.alloc(size * (size * 4 + 1));
  const layers = shapes.map(({ path, color, line }) => ({ cover: coverage(flatten(path), size, unit, line), rgb: [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16)) }));
  for (let at = 0; at < size * size; at++) {
    let color = [0, 0, 0];
    let alpha = 0;
    for (const { cover, rgb } of layers) {
      const over = cover[at]!;
      if (!over) continue;
      const total = over + alpha * (1 - over);
      color = color.map((below, i) => (rgb[i]! * over + below * alpha * (1 - over)) / total);
      alpha = total;
    }
    rows.set([...color, alpha * 255].map(Math.round), Math.floor(at / size) * (size * 4 + 1) + 1 + (at % size) * 4);
  }
  const chunk = (type: string, data: Buffer) => {
    const out = Buffer.alloc(data.length + 12);
    out.writeUInt32BE(data.length, 0);
    out.write(type, 4, "latin1");
    data.copy(out, 8);
    out.writeUInt32BE(crc32(out.subarray(4, 8 + data.length)), 8 + data.length);
    return out;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header.set([8, 6, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk("IHDR", header), chunk("IDAT", deflateSync(rows)), chunk("IEND", Buffer.alloc(0))]);
}
