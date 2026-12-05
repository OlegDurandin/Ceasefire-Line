import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { mergeLocale, parseSettings, pickLang } from "../settings";
import { advancedHtml, advancedRows, columns, optionsFrom, optionsHtml, settingsOf, stepSpeed, stepStyle, toggle, UNIT_STYLES } from "./options-screen";

const preview = (s: string) => `<img alt="${s}">`;

describe("options screen", () => {
  it("switches are on unless stored off; stored values survive parsing", () => {
    const o = optionsFrom(parseSettings('{"summary":false,"trail":true,"bogus":1}'), "miniature", "x2");
    expect(o.switches).toEqual({ summary: false, warnUnused: true, trail: true, warMap: true, sideColors: true, undo: true, aiMessages: true });
    expect(o.lang).toBe("ru");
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

  it("fog defaults off and can be set for a new game; picker endpoints are disabled", () => {
    const html = optionsHtml(optionsFrom({}, "miniature", "x1"), {}, preview);
    expect(html).toMatch(/data-switch="fog" role="switch" aria-checked="false">/);
    const enabled = toggle(optionsFrom({}, "miniature", "x1"), "fog");
    expect(settingsOf(enabled).fog).toBe(true);
    expect(optionsHtml({ ...enabled, fogLocked: true }, {}, preview)).toMatch(/data-switch="fog" role="switch" aria-checked="true" disabled/);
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
    expect(columns(o)[0]!.rows.find((r) => r.id === "eventWindows")!.on).toBe(false);
    expect(optionsHtml(o, ru, preview)).toContain("Окна исторических событий: только уведомления");
    expect(toggle(o, "eventWindows").eventWindows).toBe("once");
    expect(parseSettings('{"windows":true}').eventWindows).toBe("once");
    expect(parseSettings('{"windows":false}').eventWindows).toBe("notices");
    expect(parseSettings('{"windows":false,"eventWindows":"always"}').eventWindows).toBe("always");
    expect(parseSettings('{"eventWindows":"sometimes"}').eventWindows).toBeUndefined();
  });

  it("R-UI-02: «Режим разработчика» — a switch in «Дополнительно», off by default, kept in the settings", () => {
    const o = optionsFrom({}, "miniature", "x1");
    const row = advancedRows(o).find((r) => r.id === "dev")!;
    expect(row.on).toBe(false);
    expect(toggle(o, "dev").dev).toBe(true);
    expect(optionsFrom(parseSettings('{"dev":true}'), "miniature", "x1").dev).toBe(true);
    expect(advancedHtml(o, {}, "idle")).toMatch(/data-switch="dev" role="switch" aria-checked="false"/);
  });

  it("R-UI-04 (designer, 2026-11-29): SC layout — Вид / Предпочтения / ИИ with the new switches; ОК, Дополнительно, Отмена", () => {
    const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
    const o = optionsFrom({}, "miniature", "x1");
    expect(columns(o).map((c) => c.rows.map((r) => r.id))).toEqual([
      ["sideColors", "summary", "eventWindows"],
      ["fog", "undo"],
      ["showAi", "trail", "aiMessages"],
    ]);
    const html = optionsHtml(o, ru, preview);
    for (const s of ["Цвета сторон", "Отмена хода", "Сообщения во время хода ИИ", "Стиль фишек"]) expect(html).toContain(s);
    expect(html.indexOf('id="op-ok"')).toBeLessThan(html.indexOf('id="op-advanced"'));
    expect(html.indexOf('id="op-advanced"')).toBeLessThan(html.indexOf('id="op-cancel"'));
    // Moved to «Дополнительно».
    for (const id of ["warMap", "warnUnused", "dev"]) expect(html).not.toContain(`data-switch="${id}"`);
    expect(toggle(o, "undo").switches.undo).toBe(false);
    expect(toggle(o, "sideColors").switches.sideColors).toBe(false);
    expect(toggle(o, "aiMessages").switches.aiMessages).toBe(false);
    expect(parseSettings('{"undo":false,"sideColors":false,"aiMessages":false}')).toEqual({ undo: false, sideColors: false, aiMessages: false });
  });

  it("R-UI-05: «Дополнительно» — language, war map, unused strikes, developer mode, reset of the academy with a confirmation", () => {
    const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
    const o = optionsFrom({}, "miniature", "x1", "en");
    const html = advancedHtml(o, ru, "idle");
    expect(html).toMatch(/data-lang="ru" role="radio" aria-checked="false"/);
    expect(html).toMatch(/class="op-switch on" data-lang="en" role="radio" aria-checked="true"/);
    for (const s of ["Русский", "English", "Карта войны при отдалении", "Предупреждать о неиспользованных ударах", "Режим разработчика", "Сбросить прогресс академии"]) expect(html).toContain(s);
    expect(html).toContain('id="op-reset"');
    expect(advancedHtml(o, ru, "confirm")).toContain('id="op-reset-yes"');
    expect(advancedHtml(o, ru, "done")).toContain("Прогресс академии сброшен.");
    expect(settingsOf(o).lang).toBe("en");
  });

  it("R-UI-05: the language — `?lang=` over the stored one, else Russian; a missing key falls back to ru", () => {
    expect(pickLang({}, "")).toBe("ru");
    expect(pickLang({ lang: "en" }, "")).toBe("en");
    expect(pickLang({ lang: "en" }, "?lang=ru")).toBe("ru");
    expect(pickLang({}, "?lang=xx")).toBe("ru");
    expect(parseSettings('{"lang":"en"}').lang).toBe("en");
    expect(parseSettings('{"lang":"de"}').lang).toBeUndefined();
    expect(mergeLocale({ a: "А", b: "Б" }, { a: "A" })).toEqual({ a: "A", b: "Б" });
    expect(mergeLocale({ a: "А" }, null)).toEqual({ a: "А" });
  });
});
