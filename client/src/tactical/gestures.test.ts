import { describe, expect, it } from "vitest";

import { cancel, EMPTY, simpleAction, tap, toggleAssault, type Options, type Selection } from "./gestures";
import { cellAt, cellCenter, layout, pickCell } from "./board";

const opt: Options = {
  ready: (id) => id !== 3,
  moves: [{ col: 4, row: 10, path: [[4, 11], [4, 10]] }],
  targets: [
    { id: 9, fire: true, assault: true },
    { id: 8, fire: false, assault: true },
  ],
};
const own = (unit: number, col = 4, row = 12) => ({ col, row, unit, own: true });

describe("T-UI-02: tap, second tap confirms", () => {
  it("selects an own ready unit, not a spent one", () => {
    expect(tap(EMPTY, own(1), opt).sel.unit).toBe(1);
    expect(tap(EMPTY, own(3), opt).sel.unit).toBe(null);
  });

  it("a reachable hex: path first, the move on the second tap", () => {
    const a = tap({ ...EMPTY, unit: 1 }, { col: 4, row: 10, unit: null, own: false }, opt);
    expect(a.command).toBe(null);
    expect(a.sel.pending?.kind).toBe("move");
    const b = tap(a.sel, { col: 4, row: 10, unit: null, own: false }, opt);
    expect(b.command).toEqual({ type: "act", unit: 1, support: null, action: { kind: "move", path: [{ q: 4, r: 9 }, { q: 4, r: 8 }] } });
    expect(b.sel).toEqual(EMPTY);
  });

  it("a target: forecast, then fire; assault only when fire is impossible, or by the toggle", () => {
    const a = tap({ ...EMPTY, unit: 1 }, { col: 4, row: 2, unit: 9, own: false }, opt);
    expect(a.sel.pending).toEqual({ kind: "fire", target: 9, assault: false });
    const t = toggleAssault(a.sel, opt.targets);
    expect(t.pending).toEqual({ kind: "fire", target: 9, assault: true });
    expect(tap(t, { col: 4, row: 2, unit: 9, own: false }, opt).command?.type).toBe("act");
    expect(tap(a.sel, { col: 4, row: 2, unit: 9, own: false }, opt).command).toEqual({ type: "act", unit: 1, support: null, action: { kind: "fire", target: 9 } });
    const c = tap({ ...EMPTY, unit: 1 }, { col: 5, row: 2, unit: 8, own: false }, opt);
    expect(c.sel.pending).toEqual({ kind: "fire", target: 8, assault: true });
  });

  it("a tap elsewhere drops the pending step; a different hex does not confirm", () => {
    const a = tap({ ...EMPTY, unit: 1 }, { col: 4, row: 10, unit: null, own: false }, opt);
    const b = tap(a.sel, { col: 0, row: 0, unit: null, own: false }, opt);
    expect(b.command).toBe(null);
    expect(b.sel.pending).toBe(null);
  });

  it("support: pick, confirm, then sent with the unit's action (T-TURN-02)", () => {
    let s: Selection = { ...EMPTY, unit: 1, supportMode: "artillery" };
    s = tap(s, { col: 4, row: 2, unit: null, own: false }, opt).sel;
    expect(s.pending?.kind).toBe("support");
    s = tap(s, { col: 4, row: 2, unit: null, own: false }, opt).sel;
    expect(s.support).toEqual({ kind: "artillery", hex: { q: 4, r: 0 } });
    expect(s.supportMode).toBe(null);
    expect(simpleAction(s, "wait")).toEqual({ type: "act", unit: 1, support: { kind: "artillery", hex: { q: 4, r: 0 } }, action: { kind: "wait" } });
    // An air strike needs an enemy unit.
    const air = tap({ ...EMPTY, unit: 1, supportMode: "air" }, { col: 4, row: 2, unit: null, own: false }, opt);
    expect(air.sel.pending).toBe(null);
  });

  it("cancel (swipe down) steps back: pending, support mode, call, selection", () => {
    const s = { unit: 1, pending: { kind: "fire" as const, target: 9, assault: false }, supportMode: null, support: null };
    expect(cancel(s).pending).toBe(null);
    expect(cancel(cancel(s))).toEqual(EMPTY);
  });
});

describe("T-UI-01 (redesign 2026-11-30): finger-sized hexes on a map that pans", () => {
  it("world layout: hexes 64 px across at zoom 1, every cell found back from its centre", () => {
    const l = layout(10, 14);
    expect(2 * l.size).toBe(64);
    expect(l.w).toBeGreaterThan(390);
    for (const [c, r] of [
      [0, 0],
      [9, 13],
      [5, 7],
    ] as const) {
      const p = cellCenter(l, c, r);
      expect(cellAt(l, p.x, p.y, 10, 14)).toEqual({ col: c, row: r });
      expect(p.x).toBeGreaterThan(0);
      expect(p.y).toBeLessThan(l.h);
    }
    expect(cellAt(l, -50, -50, 10, 14)).toBe(null);
  });

  it("a tap on a figure's head over the hex above picks the figure; a move hex there stays a move", () => {
    const l = layout(10, 14);
    const unit = { col: 4, row: 10 };
    const c = cellCenter(l, 4, 10);
    const head = { x: c.x, y: c.y - l.size * 1.1 };
    expect(cellAt(l, head.x, head.y, 10, 14)).toEqual({ col: 4, row: 9 });
    expect(pickCell(l, head.x, head.y, 10, 14, [unit], () => false)).toEqual(unit);
    expect(pickCell(l, head.x, head.y, 10, 14, [unit], (col, row) => col === 4 && row === 9)).toEqual({ col: 4, row: 9 });
    // Far from any figure: the hex itself.
    const far = cellCenter(l, 1, 2);
    expect(pickCell(l, far.x, far.y, 10, 14, [unit], () => false)).toEqual({ col: 1, row: 2 });
  });
});
