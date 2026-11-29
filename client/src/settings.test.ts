import { describe, expect, it } from "vitest";

import { eventShown, type EventWindows } from "./settings";

describe("event windows (R-UI-07, R-EVT-01; designer, 2026-11-29)", () => {
  // A repeatable important event fires three times; `first` comes from the core (per event id).
  const firings = [true, false, false];
  const shown = (mode: EventWindows) => firings.map((first) => eventShown(mode, true, first, true));

  it("«один раз за партию» (default): a window on the first firing of the id, then notices", () => {
    expect(shown("once")).toEqual(["window", "notice", "notice"]);
  });

  it("«всегда»: a window on every firing", () => {
    expect(shown("always")).toEqual(["window", "window", "window"]);
  });

  it("«только уведомления»: never a window", () => {
    expect(shown("notices")).toEqual(["notice", "notice", "notice"]);
  });

  it("not important, or no window in events.json: a notice in every mode", () => {
    for (const mode of ["once", "always", "notices"] as const) {
      expect(eventShown(mode, false, true, true)).toBe("notice");
      expect(eventShown(mode, true, true, false)).toBe("notice");
    }
  });
});
