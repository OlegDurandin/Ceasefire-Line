import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { parseFlag } from "../render/flag";
import { flagCss, topBarHtml, turnLine } from "./top-bar";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;

describe("top bar (R-UI-04)", () => {
  it("turn line: «ход N из M, до перемирия K»", () => {
    expect(turnLine(3, 10, ru)).toBe("Ход 3 из 10 · до перемирия 7");
    expect(turnLine(12, 10, ru)).toBe("Ход 12 из 10 · до перемирия 0");
    expect(turnLine(3, null, ru)).toBe("Ход 3");
  });

  it("flag stripes as a CSS gradient", () => {
    expect(flagCss(parseFlag([["#ffffff", 0.5], ["#2b59c3", 0.5]]), "#999")).toBe("linear-gradient(#ffffff 0% 50%, #2b59c3 50% 100%)");
    expect(flagCss(null, "#999")).toBe("#999");
  });

  it("has the five tabs and the tools (layers moved to the action bar); no end of phase after the game", () => {
    const d = {
      side: "Израиль",
      flag: "#fff",
      mpp: 60,
      mppTip: "",
      nm: 85,
      nmTip: "",
      bars: [],
      tab: "map" as const,
      date: "9 июня 1967",
      night: false,
      turn: 1,
      lastTurn: 4,
      ceasefireTip: "",
      over: false,
    };
    const html = topBarHtml(d, ru);
    for (const tab of ["Карта", "Закупки", "Подкрепления", "Технологии", "Отчёты"]) expect(html).toContain(tab);
    expect(html).not.toContain("data-layer");
    for (const id of ["settings", "help", "save-game", "to-menu", "end-phase"]) expect(html).toContain(`id="${id}"`);
    expect(html).toContain("Ход 1 из 4");
    expect(topBarHtml({ ...d, over: true }, ru)).not.toContain('id="end-phase"');
    // R-UI-04: «Карта войны» is highlighted only while the war map is open.
    expect(html).toContain('class="tb-tab on" data-tab="map"');
    expect(topBarHtml({ ...d, tab: null }, ru)).not.toContain("tb-tab on");
  });

  it("R-EVT-02: «Решения» after «Отчёты» only in scenarios with decisions, with the number available now", () => {
    const d = { side: "Израиль", flag: "#fff", mpp: 60, mppTip: "", nm: 85, nmTip: "", bars: [], tab: null, date: null, night: false, turn: 1, lastTurn: 4, ceasefireTip: "", over: false };
    expect(topBarHtml(d, ru)).not.toContain('data-tab="decisions"');
    const html = topBarHtml({ ...d, decisions: { available: 1, tip: "можно принять: 1" } }, ru);
    expect(html.indexOf('data-tab="decisions"')).toBeGreaterThan(html.indexOf('data-tab="reports"'));
    expect(html).toContain("Решения");
    expect(html).toContain('<b class="tb-badge">1</b>');
    expect(topBarHtml({ ...d, decisions: { available: 0, tip: "" } }, ru)).not.toContain("tb-badge");
    expect(topBarHtml({ ...d, tab: "decisions", decisions: { available: 0, tip: "" } }, ru)).toContain('class="tb-tab on" data-tab="decisions"');
  });

  it("R-TURN-02: the hour of a short turn from the core's clock; none for 12-hour turns", () => {
    const d = { side: "Приднестровье", flag: "#fff", mpp: 0, mppTip: "", nm: 85, nmTip: "", bars: [], tab: null, date: "19 июня 1992", night: true, turn: 4, lastTurn: 5, ceasefireTip: "", over: false };
    expect(topBarHtml({ ...d, hour: "22:00" }, ru)).toContain("19 июня 1992 · 22:00 · ");
    expect(topBarHtml(d, ru)).toContain("19 июня 1992 · ");
    expect(topBarHtml(d, ru)).not.toContain(":00");
  });

  it("as in SC: «side MPP» plate, under it a column of both sides' NM, the active side marked", () => {
    const html = topBarHtml(
      {
        side: "Израиль",
        flag: "#fff",
        mpp: 72,
        mppTip: "",
        nm: 85,
        nmTip: "внезапная смерть",
        bars: [
          { name: "Израиль", flag: "#fff", pct: 85, color: "#ccc", active: true },
          { name: "Египет", flag: "#c00", pct: 75, color: "#c99" },
        ],
        tab: "map",
        date: null,
        night: false,
        turn: 1,
        lastTurn: null,
        ceasefireTip: "",
        over: false,
      },
      ru,
    );
    expect(html).toContain("72 MPP");
    const col = html.split('class="tb-nmcol"')[1]!;
    expect([...col.matchAll(/tb-nmval">(\d+)%/g)].map((m) => m[1])).toEqual(["85", "75"]);
    expect(col).toContain('class="tb-nmside on"');
    expect(col).toContain("Египет: NM 75%");
  });
});
