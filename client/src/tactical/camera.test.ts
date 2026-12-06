import { describe, expect, it } from "vitest";

import { boxOf, clampCam, ensureVisible, fitZoom, frame, lerpCam, pinch, placeClear, toScreen, toWorld, zoomAt } from "./camera";

const world = { w: 500, h: 900 };
const view = { w: 390, h: 560 };
const zoom = { min: fitZoom(world, view), max: 1.8 };

describe("tactical camera (T-UI-01 redesign): pan, zoom, framing", () => {
  it("clamps panning: no gap at the edges; a world smaller than the view is centred", () => {
    expect(clampCam({ z: 1, x: 50, y: 30 }, world, view, zoom)).toEqual({ z: 1, x: 0, y: 0 });
    expect(clampCam({ z: 1, x: -900, y: -900 }, world, view, zoom)).toEqual({ z: 1, x: 390 - 500, y: 560 - 900 });
    const whole = clampCam({ z: zoom.min, x: 0, y: 0 }, world, view, zoom);
    expect(whole.y).toBeCloseTo(0);
    expect(whole.x).toBeCloseTo((390 - 500 * zoom.min) / 2);
    expect(clampCam({ z: 9, x: 0, y: 0 }, world, view, zoom).z).toBe(1.8);
  });

  it("zooms about the pointer: the world point under it stays put", () => {
    const c = { z: 1, x: -40, y: -100 };
    const p = { x: 200, y: 300 };
    const w = toWorld(c, p);
    const z = zoomAt(c, 1.5, p.x, p.y, zoom);
    expect(z.z).toBe(1.5);
    const back = toScreen(z, w);
    expect(back.x).toBeCloseTo(200);
    expect(back.y).toBeCloseTo(300);
  });

  it("pinch: spreading fingers zooms in, moving both pans", () => {
    const c = { z: 1, x: 0, y: 0 };
    const z = pinch(c, { x: 100, y: 100 }, { x: 200, y: 100 }, { x: 80, y: 100 }, { x: 220, y: 100 }, zoom);
    expect(z.z).toBeCloseTo(1.4);
    const p = pinch(c, { x: 100, y: 100 }, { x: 200, y: 100 }, { x: 110, y: 130 }, { x: 210, y: 130 }, zoom);
    expect(p).toEqual({ z: 1, x: 10, y: 30 });
  });

  it("frames a box within the zoom limits, centred", () => {
    const f = frame({ x0: 100, y0: 0, x1: 300, y1: 800 }, view, { min: 0.875, max: 1 }, 8);
    expect(f.z).toBeCloseTo(0.875);
    const mid = toScreen(f, { x: 200, y: 400 });
    expect(mid.x).toBeCloseTo(195);
    expect(mid.y).toBeCloseTo(280);
    expect(
      boxOf(
        [
          { x: 1, y: 2 },
          { x: 5, y: -1 },
        ],
        1,
      ),
    ).toEqual({ x0: 0, y0: -2, x1: 6, y1: 3 });
  });

  it("ensureVisible pans the least; when not all fit, the first point stays on screen", () => {
    const c = { z: 1, x: 0, y: 0 };
    expect(ensureVisible(c, [{ x: 100, y: 100 }], view, 40)).toEqual(c);
    const down = ensureVisible(c, [{ x: 100, y: 700 }], view, 40);
    expect(down.y).toBe(560 - 40 - 700);
    const both = ensureVisible(
      c,
      [
        { x: 100, y: 800 },
        { x: 100, y: 0 },
      ],
      view,
      40,
    );
    const first = toScreen(both, { x: 100, y: 800 });
    expect(first.y).toBeGreaterThanOrEqual(40);
    expect(first.y).toBeLessThanOrEqual(520);
  });

  it("a glide ends where it was going", () => {
    const a = { z: 1, x: 0, y: 0 };
    const b = { z: 0.9, x: -50, y: -200 };
    expect(lerpCam(a, b, 1)).toEqual(b);
    expect(lerpCam(a, b, 0)).toEqual(a);
  });
});

describe("P2 fixes 2026-12-06: the edge arrow keeps out of the safe zones", () => {
  // 360 px: the compass top-left, «Вся карта» and «Меню» stacked top-right.
  const view = { w: 360, h: 470 };
  const compass = { x0: 10, y0: 10, x1: 78, y1: 38 };
  const tools = { x0: 268, y0: 8, x1: 352, y1: 102 };
  const hit = (p: { x: number; y: number }, s: { w: number; h: number }, b: typeof tools) => p.x < b.x1 && p.x + s.w > b.x0 && p.y < b.y1 && p.y + s.h > b.y0;

  it("a free place stays where it is, inside the view", () => {
    expect(placeClear({ x: 100, y: 200 }, { w: 120, h: 36 }, view, [compass, tools], 6)).toEqual({ x: 100, y: 200 });
    expect(placeClear({ x: -50, y: 900 }, { w: 120, h: 36 }, view, [compass, tools], 6)).toEqual({ x: 6, y: 470 - 36 - 6 });
  });

  it("a wide arrow at the top-right goes below «Меню», not under it", () => {
    const size = { w: 259, h: 36 };
    const p = placeClear({ x: 200, y: -18 }, size, view, [compass, tools], 6);
    expect(hit(p, size, tools) || hit(p, size, compass)).toBe(false);
    expect(p).toEqual({ x: 360 - 259 - 6, y: 102 + 6 });
  });

  it("a short arrow at the top-right moves aside, left of the buttons", () => {
    const size = { w: 120, h: 36 };
    expect(placeClear({ x: 260, y: -18 }, size, view, [compass, tools], 6)).toEqual({ x: 268 - 120 - 6, y: 6 });
  });

  it("at the top-left it clears the compass", () => {
    const size = { w: 120, h: 36 };
    const p = placeClear({ x: 0, y: 0 }, size, view, [compass, tools], 6);
    expect(hit(p, size, compass)).toBe(false);
    expect(p.y === 6 ? p.x >= 78 + 6 : p.y >= 38 + 6).toBe(true);
  });
});
