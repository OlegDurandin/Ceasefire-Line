import { describe, expect, it } from "vitest";

import { cardHtml, formatDate, formatRange, groupCards, scenarioScreenHtml, type ScenarioCard } from "./scenario-screen";

const ru = {
  "ui.month.gen.jun": "июня",
  "ui.ss.mode.vs_ai": "За {side} против ИИ",
  "ui.ss.n_turns": "{n} ходов",
  "ui.ss.km": "{km} км",
  "side.isr": "Израиль",
  "side.syr": "Сирия",
};

const golan: ScenarioCard = {
  id: "golan67",
  name: "Голаны-67",
  startDate: "1967-06-09",
  turns: 4,
  hexKm: 5,
  sideKeys: ["isr", "syr"],
  image: "briefing_golan67",
  dates: "9–10 июня 1967",
  question: "Возьмёт ли Израиль Кунейтру?",
  victory: ["Кунейтра — 40 очков"],
};
const sinai: ScenarioCard = { ...golan, id: "sinai67", name: "Синай-67", startDate: "1967-06-05", image: null };
const url = (id: string) => `/assets/briefing/${id}.webp`;

describe("scenario selection screen", () => {
  it("dates read as day, month (genitive) and year", () => {
    expect(formatDate("1967-06-05", ru)).toBe("5 июня 1967");
    expect(formatDate(null, ru)).toBe("—");
  });

  it("lists every scenario with its start date and marks the selected one", () => {
    const html = scenarioScreenHtml([golan, sinai], "sinai67", "about", ru, url);
    expect(html).toContain('data-scenario="golan67"');
    expect(html).toMatch(/class="ss-row on" data-scenario="sinai67"/);
    expect(html).toContain("5 июня 1967");
    // The mode comes from the main menu; the dialog has «Играть», «Условия победы», «Отмена».
    expect(html).not.toContain("ss-mode");
    expect(html).toContain('id="ss-play"');
    expect(html).toContain('id="ss-victory"');
    expect(html).toContain('id="ss-cancel"');
  });

  it("fictional scenarios (map.json `geo.procedural`) are in italics with a hint", () => {
    const fable: ScenarioCard = { ...golan, id: "fable", name: "Вымышленный сценарий", fictional: true };
    const html = scenarioScreenHtml([golan, fable], "golan67", "about", { ...ru, "ui.ss.fiction": "Вымышленный мир" }, url);
    expect(html).toMatch(/class="ss-row fiction" data-scenario="fable"[^>]*title="Вымышленный мир"/);
    expect(html).toMatch(/class="ss-row on" data-scenario="golan67"/);
  });

  it("the card shows the illustration, facts and the design question; or the victory conditions", () => {
    const about = cardHtml(golan, ru, "about", url);
    expect(about).toContain('src="/assets/briefing/briefing_golan67.webp"');
    expect(about).toContain("4 ходов");
    expect(about).toContain("5 км");
    expect(about).toContain("Израиль");
    expect(about).toContain("Возьмёт ли Израиль Кунейтру?");
    const victory = cardHtml(golan, ru, "victory", url);
    expect(victory).toContain("<li>Кунейтра — 40 очков</li>");
    expect(victory).not.toContain("Возьмёт ли");
    // No illustration yet: a dark placeholder with the name.
    expect(cardHtml(sinai, ru, "about", url)).toContain('<div class="ss-noimg">Синай-67</div>');
  });

  it("date ranges: one month, two months, two years", () => {
    const r = { ...ru, "ui.month.gen.may": "мая" };
    expect(formatRange("1967-06-09", "1967-06-10", r)).toBe("9–10 июня");
    expect(formatRange("1967-06-05", "1967-06-05", r)).toBe("5 июня");
    expect(formatRange("1967-05-31", "1967-06-02", r)).toBe("31 мая – 2 июня");
    expect(formatRange("1966-06-05", "1967-06-05", r)).toBe("5 июня 1966 – 5 июня 1967");
  });

  it("a group's scenarios are listed together under its heading, by short name and dates (designer 2026-11-30)", () => {
    const sixday: ScenarioCard = { ...golan, id: "sixday67", name: "Шестидневная война", startDate: "1967-06-05" };
    const fable: ScenarioCard = { ...golan, id: "fable", name: "Вымышленный сценарий", fictional: true };
    const r = {
      ...ru,
      "scenario_group.sixday1967.name": "Шестидневная война, 1967",
      "scenario.golan67.short": "Голаны",
      "scenario.sinai67.short": "Синай",
      "scenario.sixday67.short": "Вся война",
    };
    const groups = [
      {
        id: "sixday1967",
        scenarios: [
          { id: "golan67", from: "1967-06-09", to: "1967-06-10" },
          { id: "sinai67", from: "1967-06-05", to: "1967-06-08" },
          { id: "sixday67", from: "1967-06-05", to: "1967-06-10" },
        ],
      },
    ];
    // The group stands at its first card's place, in its own order.
    const cards = groupCards([fable, sixday, golan, sinai], groups, r);
    expect(cards.map((c) => c.id)).toEqual(["fable", "golan67", "sinai67", "sixday67"]);
    expect(cards[0]!.group).toBeUndefined();
    const html = scenarioScreenHtml(cards, "sinai67", "about", r, url);
    expect(html.match(/class="ss-group"/g)?.length).toBe(1);
    expect(html.indexOf("Шестидневная война, 1967")).toBeLessThan(html.indexOf('data-scenario="golan67"'));
    expect(html.indexOf('data-scenario="fable"')).toBeLessThan(html.indexOf("ss-group"));
    expect(html).toMatch(/class="ss-row on sub" data-scenario="sinai67"[^>]*>\s*<span class="ss-name">Синай<\/span><span class="ss-date">5–8 июня<\/span>/);
    expect(html).toContain('<span class="ss-name">Голаны</span><span class="ss-date">9–10 июня</span>');
    expect(html).toContain('<span class="ss-name">Вся война</span><span class="ss-date">5–10 июня</span>');
    // The card keeps the full name.
    expect(html).toContain("<b>Синай-67</b>");
    // 4 rows + 1 heading → 3 empty rows.
    expect(html.match(/ss-empty/g)?.length).toBe(3);
  });
});
