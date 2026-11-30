import { describe, expect, it } from "vitest";
import { effectLine, fill, historyDifferences, paragraphs, pluralForm, victoryLines, type ScenarioFacts } from "./history";
import { num, setDecimalMark } from "./explain";

const ru = {
  "effect.reinforcements": "подкрепления: {list}",
  "effect.mpp": "{side}: {amount:+} MPP",
  "effect.nm": "{side}: NM {change}",
  "effect.shift_last_turn": "конец сценария сдвигается на {turns} ход.",
  "effect.units_morale": "{side}: мораль наземных частей {change}",
  "effect.units_entrenchment": "{side}: окопы {change}",
  "effect.units_readiness_penalty": "{side}: готовность −{pct} п. п. до следующей фазы",
  "effect.open_exits": "{side}: выходы открыты",
  "effect.destroy_bridge": "мост разрушен",
  "ui.no_effect": "без игрового эффекта",
  "ui.alt_purchase": "{class} — альтернатива",
  "ui.option_differs": "Опция «{option}»: {value} (исторически — {history})",
  "ui.victory_line": "{side}: победа — {victory}, решительная — {decisive}",
  "ui.victory_line_hold": "{side}: победа, если противник впереди не больше чем на {lead}; решительная — {decisive}",
  "ui.victory_steps": "{side}: {vp} за {per} шагов",
  "ui.victory_last_turn": "Конец — ход {turn}.",
  "ui.victory_supply": "{side}: {vp} ВО, если в конце снабжение в гексе «{name}» не ниже {min}",
  "ui.objective_line": "{name}: {vp} ВО, {nm} NM",
  "ui.sudden_death_line": "NM ≤ {pct}%",
  "unit.commando": "Коммандос",
  "unit.mech": "Мех. бригада",
};
const side = (id: number) => (id === 0 ? "Израиль" : "Сирия");

describe("R-UI-07 effect line", () => {
  it("r_ui_07_effects_of_the_withdrawal_order", () => {
    const line = effectLine(
      [
        { kind: "units_morale", side: 1, change: -20 },
        { kind: "units_entrenchment", side: 1, change: -2 },
        { kind: "units_readiness_penalty", side: 1, pct: 15 },
        { kind: "message", key: "event.golan67.withdrawal_order" },
      ],
      ru,
      side,
      () => "",
    );
    expect(line).toBe("Сирия: мораль наземных частей −20; Сирия: окопы −2; Сирия: готовность −15 п. п. до следующей фазы");
  });

  it("r_ui_07_reinforcements_mpp_and_ceasefire", () => {
    const line = effectLine(
      [
        { kind: "reinforcements", units: [{ name: "a" }, { name: "b" }] },
        { kind: "mpp", side: 0, amount: 20 },
        { kind: "shift_last_turn", turns: -1 },
      ],
      ru,
      side,
      (u) => String(u.name),
    );
    expect(line).toBe("подкрепления: a, b; Израиль: +20 MPP; конец сценария сдвигается на −1 ход.");
  });

  it("r_evt_01_objective_income_mod_names_the_place", () => {
    const line = effectLine(
      [{ kind: "objective_income_mod", hex: { q: 17, r: 5 }, mult: 0, phases: 4 }],
      { ...ru, "effect.objective_income_mod": "{place} — доход ×{mult}, фаз владельца: {phases}" },
      side,
      () => "",
      (h) => (h.q === 17 ? "Промысел Карсай" : "?"),
    );
    expect(line).toBe("Промысел Карсай — доход ×0, фаз владельца: 4");
  });

  it("r_ui_07_message_only_has_no_effect", () => {
    expect(effectLine([{ kind: "message", key: "x" }], ru, side, () => "")).toBe("без игрового эффекта");
  });
});

describe("R-UI-07 briefing from data", () => {
  const sc: ScenarioFacts = {
    last_turn: 4,
    options: { first_strike: "historical" },
    sides: [
      { id: 0, key: "isr", purchase_limits: { commando: { count: 1, alt: true }, artillery: 1 } },
      { id: 1, key: "syr" },
    ],
    victory: [
      { side: 0, victory: 40, decisive: 70 },
      { side: 1, victory: -20, decisive: 30 },
    ],
    vp_per_enemy_step: [{ side: 0, vp: 1, per_steps: 2 }],
    objectives: [{ hex: [7, 6], vp: 20, nm_value: 10 }],
    sudden_death: [{ side: 1, threshold: null }],
  };

  it("r_ui_07_differences_list_alt_units_and_options", () => {
    expect(historyDifferences(sc, ru, side)).toEqual(["Израиль: Коммандос — альтернатива"]);
    const free = { ...sc, options: { first_strike: "free" } };
    expect(historyDifferences(free, ru, side)).toEqual(["Израиль: Коммандос — альтернатива", "Опция «first_strike»: free (исторически — historical)"]);
  });

  it("r_ui_07_victory_conditions_from_scenario", () => {
    expect(victoryLines(sc, ru, side, () => "Кунейтра", 20)).toEqual([
      "Конец — ход 4.",
      "Израиль: победа — 40, решительная — 70",
      "Сирия: победа, если противник впереди не больше чем на 20; решительная — 30",
      "Израиль: 1 за 2 шагов",
      "Кунейтра: 20 ВО, 10 NM",
      "Израиль: NM ≤ 20%",
    ]);
  });

  it("r_nm_02_supply_corridor_vp_line", () => {
    const pocket: ScenarioFacts = { sides: sc.sides, supply_vp: [{ side: 0, hex: [7, 6], min_supply: 4, vp: 15 }] };
    expect(victoryLines(pocket, ru, side, () => "Кунейтра", 20)).toEqual([
      "Израиль: 15 ВО, если в конце снабжение в гексе «Кунейтра» не ниже 4",
      "Израиль: NM ≤ 20%",
      "Сирия: NM ≤ 20%",
    ]);
  });

  it("r_ui_07_missing_text_shows_the_key", () => {
    expect(paragraphs({}, "briefing.x.essay")).toBe("<p>briefing.x.essay</p>");
    expect(paragraphs({ k: "a\n\nb" }, "k")).toBe("<p>a</p><p>b</p>");
    expect(fill("{a:+}", { a: 3 })).toBe("+3");
  });
});

describe("plural forms and decimals (R-UI-05; designer, 2026-11-29)", () => {
  it("English: one / other; Russian: 1 / 2–4 / 5–20, by the absolute value", () => {
    expect([1, 2, 5].map((n) => fill("{n} {n|turn|turns}", { n }))).toEqual(["1 turn", "2 turns", "5 turns"]);
    const ru = (n: number) => fill("{n} {n|ход|хода|ходов}", { n });
    expect([1, 2, 4, 5, 11, 12, 21, 22, 25, 111].map(ru)).toEqual(["1 ход", "2 хода", "4 хода", "5 ходов", "11 ходов", "12 ходов", "21 ход", "22 хода", "25 ходов", "111 ходов"]);
    expect(pluralForm("−2", ["turn", "turns"])).toBe("turns");
    expect(pluralForm("+1", ["ход", "хода", "ходов"])).toBe("ход");
    expect(fill("{amount:+} MPP", { amount: 5 })).toBe("+5 MPP");
    expect(fill("{x|a|b}", {})).toBe("{x|a|b}");
  });

  it("the decimal mark follows the language (comma by default)", () => {
    expect(num(1.25)).toBe("1,25");
    setDecimalMark(".");
    expect(num(1.25)).toBe("1.25");
    setDecimalMark(undefined);
    expect(num(0.5, 1)).toBe("0,5");
  });
});
