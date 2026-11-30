import { describe, expect, it } from "vitest";

import { boxOf, clampCam, ensureVisible, fitZoom, frame, lerpCam, pinch, toScreen, toWorld, zoomAt } from "./camera";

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
