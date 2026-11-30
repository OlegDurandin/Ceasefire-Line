import { describe, expect, it } from "vitest";

import { ACADEMY_KEY, emptyProgress, finishLesson, loadProgress, startLesson, stepReached, type AcademyProgress, type LessonResult } from "./academy";
import {
  CLOUD_KEY,
  CLOUD_LIMIT,
  cloudPull,
  cloudPush,
  mergeProgress,
  pullAcademy,
  resetAcademyEverywhere,
  saveAcademy,
  telegramCloud,
  type CloudStorageLike,
} from "./academy-cloud";

function memory(): Storage {
  const m = new Map<string, string>();
  return {
    get length() {
      return m.size;
    },
    key: (i: number) => [...m.keys()][i] ?? null,
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, String(v)),
    removeItem: (k: string) => void m.delete(k),
    clear: () => m.clear(),
  };
}

/** A mock of Telegram's CloudStorage (callback API, answers asynchronously). */
function mockCloud(): CloudStorageLike & { data: Map<string, string>; calls: string[] } {
  const data = new Map<string, string>();
  const calls: string[] = [];
  return {
    data,
    calls,
    setItem(k, v, cb) {
      calls.push(`set ${k}`);
      data.set(k, v);
      queueMicrotask(() => cb?.(null, true));
    },
    getItem(k, cb) {
      calls.push(`get ${k}`);
      queueMicrotask(() => cb(null, data.get(k) ?? ""));
    },
    removeItem(k, cb) {
      calls.push(`remove ${k}`);
      data.delete(k);
      queueMicrotask(() => cb?.(null, true));
    },
  };
}

const throwing: CloudStorageLike = {
  setItem: () => {
    throw new Error("down");
  },
  getItem: () => {
    throw new Error("down");
  },
  removeItem: () => {
    throw new Error("down");
  },
};

const silent: CloudStorageLike = { setItem: () => {}, getItem: () => {}, removeItem: () => {} };

const win: LessonResult = {
  finished: true,
  grade: "excellent",
  score: 100,
  steps_passed: 7,
  steps_skipped: 0,
  steps_total: 7,
  objectives_done: ["a"],
  objectives_total: 1,
  outcome: "won",
};

describe("R-ACAD-05: Telegram CloudStorage adapter", () => {
  it("finds CloudStorage only inside a Telegram WebApp that has it", () => {
    const cs = mockCloud();
    expect(telegramCloud({})).toBeNull();
    expect(telegramCloud(null)).toBeNull();
    expect(telegramCloud({ Telegram: {} })).toBeNull();
    expect(telegramCloud({ Telegram: { WebApp: {} } })).toBeNull();
    expect(telegramCloud({ Telegram: { WebApp: { CloudStorage: { setItem: 1 } } } })).toBeNull();
    expect(telegramCloud({ Telegram: { WebApp: { CloudStorage: cs } } })).toBe(cs);
    expect(telegramCloud({ Telegram: { WebApp: { CloudStorage: cs, isVersionAtLeast: () => false } } })).toBeNull();
    expect(telegramCloud({ Telegram: { WebApp: { CloudStorage: cs, isVersionAtLeast: (v: string) => v === "6.9" } } })).toBe(cs);
    // A hostile getter does not throw out of the adapter.
    const bad = {
      get Telegram(): never {
        throw new Error("no");
      },
    };
    expect(telegramCloud(bad)).toBeNull();
    // Outside Telegram (tests, the desktop browser) there is none.
    expect(telegramCloud()).toBeNull();
  });

  it("keys are valid CloudStorage keys", () => {
    expect(CLOUD_KEY).toMatch(/^[A-Za-z0-9_-]{1,128}$/);
  });

  it("saves in the browser and in the cloud; pulls it back", async () => {
    const s = memory();
    const cs = mockCloud();
    const p = finishLesson(startLesson(emptyProgress(), "academy_01_cyprus74"), "academy_01_cyprus74", win, ["ap"]);
    saveAcademy(() => s, p, cs);
    expect(JSON.parse(s.getItem(ACADEMY_KEY)!)).toEqual(p);
    expect(JSON.parse(cs.data.get(CLOUD_KEY)!)).toEqual(p);
    expect(await cloudPull(cs)).toEqual(p);
  });

  it("no cloud, a failing cloud or a silent one never breaks the academy", async () => {
    const s = memory();
    const p = startLesson(emptyProgress(), "x");
    expect(() => saveAcademy(() => s, p, null)).not.toThrow();
    expect(() => saveAcademy(() => s, p, throwing)).not.toThrow();
    expect(loadProgress(() => s)).toEqual(p);
    expect(await cloudPull(null)).toBeNull();
    expect(await cloudPull(throwing)).toBeNull();
    expect(await cloudPull(silent, 5)).toBeNull();
    expect(await pullAcademy(() => s, throwing)).toBeNull();
    expect(() => resetAcademyEverywhere(() => s, throwing)).not.toThrow();
    const errCloud: CloudStorageLike = { ...silent, getItem: (_k, cb) => cb(new Error("quota")) };
    expect(await cloudPull(errCloud)).toBeNull();
  });

  it("skips a value over the CloudStorage limit", () => {
    const cs = mockCloud();
    const p: AcademyProgress = { ...emptyProgress(), mechanics: ["m".repeat(CLOUD_LIMIT)] };
    cloudPush(cs, p);
    expect(cs.data.has(CLOUD_KEY)).toBe(false);
  });

  it("merging loses nothing passed, learned or best", () => {
    const a = finishLesson(startLesson(emptyProgress(), "l1"), "l1", { ...win, score: 80, grade: "passed" }, ["ap"]);
    const b0 = finishLesson(startLesson(emptyProgress(), "l1"), "l1", win, ["roads"]);
    const b = stepReached(startLesson(startLesson(b0, "l2"), "l2"), "l2", 3);
    const m = mergeProgress(a, b);
    expect(m.lessons.l1).toMatchObject({ passed: true, best: 100, bestGrade: "excellent", attempts: 1 });
    expect(m.lessons.l2).toMatchObject({ open: true, step: 3, attempts: 2 });
    expect(new Set(m.mechanics)).toEqual(new Set(["ap", "roads"]));
    expect(m.current).toBe("l1");
    expect(mergeProgress(emptyProgress(), b).current).toBe("l2");
  });

  it("pullAcademy merges the cloud into the browser; reset clears both and keeps game saves", async () => {
    const s = memory();
    s.setItem("cl.save.golan67", "[]");
    const cs = mockCloud();
    cs.data.set(CLOUD_KEY, JSON.stringify(finishLesson(startLesson(emptyProgress(), "l1"), "l1", win, ["ap"])));
    const merged = await pullAcademy(() => s, cs);
    expect(merged?.lessons.l1?.passed).toBe(true);
    expect(loadProgress(() => s).lessons.l1?.passed).toBe(true);
    resetAcademyEverywhere(() => s, cs);
    expect(s.getItem(ACADEMY_KEY)).toBeNull();
    expect(cs.data.has(CLOUD_KEY)).toBe(false);
    expect(s.getItem("cl.save.golan67")).toBe("[]");
  });
});
