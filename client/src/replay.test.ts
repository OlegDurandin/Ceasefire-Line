import { describe, expect, it, vi } from "vitest";
import { PhaseReplays, ReplayCursor } from "./replay";

describe("R-UI-05 opponent replay", () => {
  it("keeps the previous phase for its recipient, including a handoff without moves", () => {
    const phases = new PhaseReplays();
    const facing = new Map<number, "right">([[1, "right"]]);
    phases.record(0, 0, facing);
    phases.record(1, 0, new Map(), 1);
    expect(phases.forSide(0)).toBeNull();
    expect(phases.forSide(1)).toEqual({ side: 0, viewer: 1, start: 0, end: 2, facing: [[1, "right"]] });
    phases.record(2, 1, new Map(), 0);
    expect(phases.forSide(1)).toBeNull();
    expect(phases.forSide(0)?.start).toBe(2);
  });

  it("resumes a phase and replaces a movement undone back to its start", () => {
    const phases = new PhaseReplays();
    phases.record(4, 1, new Map([[2, "left"]]));
    const resumed = new PhaseReplays(phases.snapshot());
    resumed.record(5, 1, new Map(), 0);
    expect(resumed.forSide(0)?.start).toBe(4);
    expect(resumed.forSide(0)?.facing).toEqual([[2, "left"]]);
    phases.undo(4);
    phases.record(4, 1, new Map([[2, "right"]]), 0);
    expect(phases.forSide(0)?.facing).toEqual([[2, "right"]]);
  });

  it("waits for a full phase after loading an old save mid-phase", () => {
    const phases = new PhaseReplays(null, true);
    phases.record(4, 1, new Map());
    phases.record(5, 1, new Map(), 0);
    expect(phases.forSide(0)).toBeNull();
    phases.record(6, 0, new Map(), 1);
    expect(phases.forSide(1)?.start).toBe(6);
  });

  it("reuses a checkpoint when rewinding and releases every copy", () => {
    const apply = vi.fn((state: { action: number }) => ++state.action);
    const dispose = vi.fn();
    const cursor = new ReplayCursor(Array.from({ length: 19 }, (_, id) => id), () => ({ action: 0 }), apply, dispose, state => ({ ...state }));
    cursor.seek(19);
    apply.mockClear();
    expect(cursor.seek(18)).toBe(18);
    expect(apply).toHaveBeenCalledTimes(2);
    expect(cursor.seek(8)).toBeUndefined();
    expect(cursor.state.action).toBe(8);
    cursor.close();
    expect(dispose).toHaveBeenCalledTimes(5);
  });

  it("seeks across actions without changing the saved start or crossing the boundaries", () => {
    const start = { value: 7 };
    const cursor = new ReplayCursor([2, 1, 4], () => ({ ...start }), (state, n) => state.value += n, () => {});
    expect(cursor.seek(-1)).toBeUndefined();
    expect(cursor.seek(2)).toBe(10);
    expect(cursor.seek(1)).toBe(9);
    expect(cursor.seek(10)).toBe(14);
    expect(cursor.position).toBe(3);
    expect(start.value).toBe(7);
    cursor.close();
  });
});
