import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { actionBarHtml, ACTIONS, visibleLayers, type ActionState } from "./action-bar";
import { topBarHtml } from "./top-bar";
import { glowCss, TUTORIAL_UI_IDS } from "./tutorial";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;

describe("step glow (R-TUT-03)", () => {
  it("the glow targets an element id or a data-tut attribute; nothing for junk", () => {
    expect(glowCss("end-phase")).toContain('#end-phase, [data-tut="end-phase"]');
    expect(glowCss(null)).toBe("");
    expect(glowCss('x"] body {')).toBe("");
  });
});

describe("stable ids of the HUD (R-TUT-02)", () => {
  const states = Object.fromEntries(ACTIONS.map((a) => [a, { enabled: true, tip: "" }])) as Record<(typeof ACTIONS)[number], ActionState>;
  const hud =
    topBarHtml(
      {
        side: "Израиль",
        flag: "red",
        mpp: 0,
        mppTip: "",
        nm: 85,
        nmTip: "",
        bars: [],
        tab: "map",
        date: null,
        night: false,
        turn: 1,
        lastTurn: 4,
        ceasefireTip: "",
        over: false,
        decisions: { available: 1, tip: "Contact decision" },
      },
      ru,
    ) + actionBarHtml(states, "unit", ru);
  const dynamic = new Set(["strike", "advance"]);

  it("every id a step may light up exists in the top bar or action bar (or is a combat button)", () => {
    for (const id of TUTORIAL_UI_IDS) {
      if (dynamic.has(id)) continue;
      expect(hud.includes(`id="${id}"`) || hud.includes(`data-tut="${id}"`), id).toBe(true);
    }
    // Every toggle of normal play (the debug layer «Намерения ИИ» is not one).
    expect(visibleLayers(false).every((l) => (TUTORIAL_UI_IDS as readonly string[]).includes(`layer-${l}`))).toBe(true);
    expect(TUTORIAL_UI_IDS as readonly string[]).not.toContain("layer-intent");
  });

  it("the academy lessons' highlights and locks name known ids", () => {
    const catalog = JSON.parse(readFileSync(new URL("../../../data/academy.json", import.meta.url), "utf8")) as { lessons: { id: string; status: string }[] };
    const playable = catalog.lessons.filter((l) => l.status === "available");
    expect(playable.length).toBeGreaterThan(0);
    for (const c of playable) {
      const l = JSON.parse(readFileSync(new URL(`../../../data/scenarios/${c.id}/tutorial.json`, import.meta.url), "utf8")) as { steps: { highlight?: { ui?: string }; lock?: string[] }[] };
      for (const s of l.steps) {
        if (s.highlight?.ui) expect(TUTORIAL_UI_IDS as readonly string[]).toContain(s.highlight.ui);
        for (const k of s.lock ?? []) expect(TUTORIAL_UI_IDS as readonly string[]).toContain(k);
      }
    }
  });
});
