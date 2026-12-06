// The tactical map's camera (T-UI-01, readability redesign 2026-11-30): the
// map is larger than the phone's window, so it pans (drag) and zooms
// (pinch, wheel). Pure functions over a camera `screen = world × z + (x, y)`;
// the screen draws, the tests check the arithmetic.

export interface Cam {
  z: number;
  x: number;
  y: number;
}

export interface Size {
  w: number;
  h: number;
}

export interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export interface Point {
  x: number;
  y: number;
}

/** Zoom limits: from the whole map to `max`. */
export interface Zoom {
  min: number;
  max: number;
}

const clampN = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/** The zoom at which the whole world fits the view. */
export function fitZoom(world: Size, view: Size): number {
  return Math.min(view.w / world.w, view.h / world.h);
}

/** Keeps the world on screen: centred along an axis where it is smaller than the view, otherwise no gap at the edges. */
export function clampCam(c: Cam, world: Size, view: Size, zoom: Zoom): Cam {
  const z = clampN(c.z, zoom.min, zoom.max);
  const axis = (pos: number, w: number, v: number) => (w * z <= v ? (v - w * z) / 2 : clampN(pos, v - w * z, 0));
  return { z, x: axis(c.x, world.w, view.w), y: axis(c.y, world.h, view.h) };
}

/** Zoom by `factor` keeping the world point under (px, py) in place (wheel, pinch). */
export function zoomAt(c: Cam, factor: number, px: number, py: number, zoom: Zoom): Cam {
  const z = clampN(c.z * factor, zoom.min, zoom.max);
  const k = z / c.z;
  return { z, x: px - (px - c.x) * k, y: py - (py - c.y) * k };
}

/** Two fingers moved from (a0, b0) to (a1, b1): zoom by the distance ratio, pan by the midpoint. */
export function pinch(c: Cam, a0: Point, b0: Point, a1: Point, b1: Point, zoom: Zoom): Cam {
  const d0 = Math.hypot(b0.x - a0.x, b0.y - a0.y);
  const d1 = Math.hypot(b1.x - a1.x, b1.y - a1.y);
  const m0 = { x: (a0.x + b0.x) / 2, y: (a0.y + b0.y) / 2 };
  const m1 = { x: (a1.x + b1.x) / 2, y: (a1.y + b1.y) / 2 };
  const zoomed = d0 > 0 ? zoomAt(c, d1 / d0, m0.x, m0.y, zoom) : c;
  return { ...zoomed, x: zoomed.x + m1.x - m0.x, y: zoomed.y + m1.y - m0.y };
}

/** A camera showing the box: zoomed to fit with `pad` around (within the limits), centred on it. */
export function frame(box: Box, view: Size, zoom: Zoom, pad: number): Cam {
  const bw = Math.max(1, box.x1 - box.x0);
  const bh = Math.max(1, box.y1 - box.y0);
  const z = clampN(Math.min((view.w - 2 * pad) / bw, (view.h - 2 * pad) / bh), zoom.min, zoom.max);
  return { z, x: view.w / 2 - ((box.x0 + box.x1) / 2) * z, y: view.h / 2 - ((box.y0 + box.y1) / 2) * z };
}

/** The bounding box of points, grown by `pad`. */
export function boxOf(points: Point[], pad = 0): Box {
  return {
    x0: Math.min(...points.map((p) => p.x)) - pad,
    y0: Math.min(...points.map((p) => p.y)) - pad,
    x1: Math.max(...points.map((p) => p.x)) + pad,
    y1: Math.max(...points.map((p) => p.y)) + pad,
  };
}

/**
 * Smart framing: pan (no zoom) the least so that the world points are on
 * screen at least `margin` from the edges. The first point matters most:
 * when they do not all fit, the shift keeps the first one in view.
 */
export function ensureVisible(c: Cam, points: Point[], view: Size, margin: number): Cam {
  if (!points.length) return c;
  const axis = (pos: number, vs: number[], size: number) => {
    const lo = Math.min(...vs) * c.z + pos;
    const hi = Math.max(...vs) * c.z + pos;
    let shift = 0;
    if (hi - lo <= size - 2 * margin) {
      if (lo < margin) shift = margin - lo;
      else if (hi > size - margin) shift = size - margin - hi;
    } else {
      // Not all fit: keep the first point, then as much of the rest as possible.
      const first = vs[0]! * c.z + pos;
      shift = clampN(size / 2 - first, margin - first, size - margin - first);
    }
    return pos + shift;
  };
  return {
    z: c.z,
    x: axis(c.x, points.map((p) => p.x), view.w),
    y: axis(c.y, points.map((p) => p.y), view.h),
  };
}

/** Screen ↔ world. */
export const toScreen = (c: Cam, p: Point): Point => ({ x: p.x * c.z + c.x, y: p.y * c.z + c.y });
export const toWorld = (c: Cam, p: Point): Point => ({ x: (p.x - c.x) / c.z, y: (p.y - c.y) / c.z });

/** Interpolation of cameras for a short glide (t in 0..1, eased). */
export function lerpCam(a: Cam, b: Cam, t: number): Cam {
  const e = t < 0.5 ? 2 * t * t : 1 - 2 * (1 - t) * (1 - t);
  return { z: a.z + (b.z - a.z) * e, x: a.x + (b.x - a.x) * e, y: a.y + (b.y - a.y) * e };
}

/**
 * P2 fixes 2026-12-06: where a label over the map goes (the arrow to the key
 * point at the map's edge) — as near its wanted top-left corner as fits
 * inside the view (`pad` from each edge), clear of the controls over the map
 * (the compass, «Вся карта», «Меню»: the safe zones, `avoid`, in the view's
 * coordinates). Candidates: the wanted place, then beside each zone — below,
 * above, left, right of it with `pad` between; the nearest free one wins. If
 * none is free (a view too small), the wanted place clamped.
 */
export function placeClear(want: Point, size: Size, view: Size, avoid: readonly Box[], pad: number): Point {
  const fit = (p: Point): Point => ({ x: clampN(p.x, pad, Math.max(pad, view.w - size.w - pad)), y: clampN(p.y, pad, Math.max(pad, view.h - size.h - pad)) });
  const free = (p: Point) => avoid.every((b) => p.x >= b.x1 || p.x + size.w <= b.x0 || p.y >= b.y1 || p.y + size.h <= b.y0);
  const start = fit(want);
  if (free(start)) return start;
  const cands = avoid.flatMap((b) => [
    { x: start.x, y: b.y1 + pad },
    { x: start.x, y: b.y0 - size.h - pad },
    { x: b.x0 - size.w - pad, y: start.y },
    { x: b.x1 + pad, y: start.y },
  ]);
  let best: Point | null = null;
  let bestD = Infinity;
  for (const c of cands.map(fit)) {
    if (!free(c)) continue;
    const d = (c.x - start.x) ** 2 + (c.y - start.y) ** 2;
    if (d < bestD) {
      best = c;
      bestD = d;
    }
  }
  return best ?? start;
}
