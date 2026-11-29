import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { parseSettings } from "../settings";
import { columns, optionsFrom, optionsHtml, stepSpeed, stepStyle, toggle, UNIT_STYLES } from "./options-screen";

const preview = (s: string) => `<img alt="${s}">`;

describe("options screen", () => {
  it("switches are on unless stored off; stored values survive parsing", () => {
    const o = optionsFrom(parseSettings('{"summary":false,"trail":true,"bogus":1}'), "miniature", "x2");
    expect(o.switches).toEqual({ summary: false, warnUnused: true, trail: true, warMap: true });
    expect(o.dev).toBe(false);
    expect(o.eventWindows).toBe("once");
    expect(optionsFrom(parseSettings('{"warMap":false}'), "miniature", "x1").switches.warMap).toBe(false);
  });

  it("«Показывать ходы и бои» is the AI speed: off → instant, on → ×1", () => {
    let o = optionsFrom({}, "miniature", "x4");
    expect(columns(o)[2]!.rows[0]!.on).toBe(true);
    o = toggle(o, "showAi");
    expect(o.aiSpeed).toBe("instant");
    expect(toggle(o, "showAi").aiSpeed).toBe("x1");
    expect(toggle(o, "summary").switches.summary).toBe(false);
  });

  it("pickers step through values and stop at the ends", () => {
    const o = optionsFrom({}, "miniature", "x1");
    expect(UNIT_STYLES).toEqual(["miniature", "medallion", "app6"]);
    expect(stepStyle(o, 1).style).toBe("medallion");
    expect(stepStyle(stepStyle(o, 1), 1).style).toBe("app6");
    expect(stepStyle(stepStyle(stepStyle(o, 1), 1), 1).style).toBe("app6");
    expect(stepSpeed(o, -1).aiSpeed).toBe("x1");
    expect(stepSpeed(o, 1).aiSpeed).toBe("x2");
  });

  it("fog of war is shown but not available; the ends of a picker are disabled", () => {
    const html = optionsHtml(optionsFrom({}, "miniature", "x1"), {}, preview);
    expect(html).toMatch(/data-switch="fog" role="switch" aria-checked="false" disabled/);
    expect(html).toContain('data-step="style:-1" aria-label="ui.opt.prev" disabled');
    expect(html).not.toContain('data-step="style:1" aria-label="ui.opt.next" disabled');
    expect(html).toContain('<img alt="miniature">');
  });

  it("R-UI-03: the third style «Знак APP-6» — its preview and caption, the last ▼ disabled", () => {
    const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
    const html = optionsHtml(optionsFrom({}, "app6", "x1"), ru, preview);
    expect(html).toContain('<img alt="app6">');
    expect(html).toContain("знаки APP-6");
    expect(html).toContain(`data-step="style:1" aria-label="${ru["ui.opt.next"]}" disabled`);
  });

  it("R-UI-07: «Окна событий» — one row stepping once → always → notices; the old switch migrates", () => {
    const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
    let o = optionsFrom({}, "miniature", "x1");
    expect(optionsHtml(o, ru, preview)).toContain("Окна исторических событий: один раз за партию");
    o = toggle(o, "eventWindows");
    expect(o.eventWindows).toBe("always");
    o = toggle(o, "eventWindows");
    expect(o.eventWindows).toBe("notices");
    expect(columns(o)[0]!.rows[0]!.on).toBe(false);
    expect(optionsHtml(o, ru, preview)).toContain("Окна исторических событий: только уведомления");
    expect(toggle(o, "eventWindows").eventWindows).toBe("once");
    expect(parseSettings('{"windows":true}').eventWindows).toBe("once");
    expect(parseSettings('{"windows":false}').eventWindows).toBe("notices");
    expect(parseSettings('{"windows":false,"eventWindows":"always"}').eventWindows).toBe("always");
    expect(parseSettings('{"eventWindows":"sometimes"}').eventWindows).toBeUndefined();
  });

  it("R-UI-02: «Режим разработчика» — a switch in «Предпочтения», off by default, kept in the settings", () => {
    const o = optionsFrom({}, "miniature", "x1");
    const row = columns(o)[1]!.rows.find((r) => r.id === "dev")!;
    expect(row.on).toBe(false);
    expect(toggle(o, "dev").dev).toBe(true);
    expect(optionsFrom(parseSettings('{"dev":true}'), "miniature", "x1").dev).toBe(true);
    expect(optionsHtml(o, {}, preview)).toMatch(/data-switch="dev" role="switch" aria-checked="false"/);
  });
});
