import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { costLine, decisionsHtml, decisionState, windowLine, type DecisionView } from "./decisions";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
const en = { ...ru, ...(JSON.parse(readFileSync(new URL("../../../data/locale/en.json", import.meta.url), "utf8")) as Record<string, string>) };

const storm: DecisionView = {
  id: "storm",
  side: 0,
  title: "Штурм Голан",
  text: "Начать штурм раньше.",
  from_turn: 3,
  until_turn: 8,
  cost: { nm: 5, mpp: 10, last_turn_shift: -1 },
  taken: false,
  blocked: null,
};
const input = (d: DecisionView[], over: Partial<Parameters<typeof decisionsHtml>[0]> = {}) => ({ decisions: d, side: 0, sideName: "Израиль", turn: 4, mpp: 50, confirming: null, ...over });

describe("«Решения» (R-EVT-02, R-UI-04)", () => {
  it("window and cost lines; zero parts left out", () => {
    expect(windowLine(storm, ru)).toBe("Ходы 3–8");
    expect(windowLine({ ...storm, until_turn: null }, ru)).toBe("С хода 3");
    expect(costLine(storm.cost, ru)).toBe("NM −5, 10 MPP, перемирие на 1 ход раньше");
    expect(costLine({ nm: 0, mpp: 0, last_turn_shift: -2 }, ru)).toBe("перемирие на 2 хода раньше");
    expect(costLine({ nm: 0, mpp: 0, last_turn_shift: 0 }, ru)).toBe("без цены");
    expect(costLine(storm.cost, en)).toBe("NM −5, 10 MPP, ceasefire 1 turn earlier");
  });

  it("states: available, taken, not yet, expired, not enough MPP, the other side's phase — with the reason", () => {
    expect(decisionState(storm, 4, 50, ru)).toEqual({ state: "available", reason: null });
    expect(decisionState({ ...storm, taken: true, blocked: "taken" }, 4, 50, ru).state).toBe("taken");
    expect(decisionState(storm, 2, 50, ru)).toEqual({ state: "not_yet", reason: "Можно принять с хода 3" });
    expect(decisionState(storm, 9, 50, ru)).toEqual({ state: "expired", reason: "Можно было принять до хода 8 включительно" });
    expect(decisionState({ ...storm, blocked: "not_enough_mpp" }, 4, 6, ru)).toEqual({ state: "unaffordable", reason: "Нужно 10 MPP, есть 6" });
    // The window is the client's own check too: during the other side's phase the core says only «not your phase».
    expect(decisionState({ ...storm, blocked: "not_your_phase" }, 9, 50, ru).state).toBe("expired");
    expect(decisionState({ ...storm, blocked: "not_your_phase" }, 4, 50, ru)).toEqual({ state: "waiting", reason: "Решение принимается в свою фазу" });
  });

  it("lists only the side's decisions: title, text, window, cost, state and «Принять»", () => {
    const other = { ...storm, id: "x", side: 1, title: "Чужое" };
    const html = decisionsHtml(input([storm, other]), ru);
    expect(html).toContain("Решения</b> · Израиль");
    expect(html).toContain("Штурм Голан");
    expect(html).toContain("Начать штурм раньше.");
    expect(html).toContain("Ходы 3–8");
    expect(html).toContain("Цена: NM −5, 10 MPP, перемирие на 1 ход раньше");
    expect(html).toContain("Доступно");
    expect(html).toContain('data-dec-take="storm"');
    expect(html).not.toContain("Чужое");
    expect(html).not.toContain("disabled");
  });

  it("«Принять» asks to confirm first; a blocked one is disabled with its reason; taken and expired have no button", () => {
    const ask = decisionsHtml(input([storm], { confirming: "storm" }), ru);
    expect(ask).toContain("Принять решение «Штурм Голан»? Цена: NM −5, 10 MPP, перемирие на 1 ход раньше. Отменить нельзя.");
    expect(ask).toContain('data-dec-yes="storm"');
    expect(ask).toContain('data-dec-no="storm"');
    expect(ask).not.toContain("data-dec-take");
    const early = decisionsHtml(input([storm], { turn: 2 }), ru);
    expect(early).toMatch(/data-dec-take="storm" disabled title="Можно принять с хода 3"/);
    expect(early).toContain("Ещё рано");
    const done = decisionsHtml(input([{ ...storm, taken: true, blocked: "taken" }]), ru);
    expect(done).toContain("Принято");
    expect(done).not.toContain("data-dec-take");
    expect(decisionsHtml(input([storm], { turn: 9 }), ru)).not.toContain("data-dec-take");
    // A confirmation is never offered for a decision that cannot be taken.
    expect(decisionsHtml(input([storm], { turn: 9, confirming: "storm" }), ru)).not.toContain("data-dec-yes");
  });

  it("the effect line and an empty list", () => {
    expect(decisionsHtml(input([storm], { effect: () => "граница открыта" }), ru)).toContain("Игровой эффект: граница открыта");
    expect(decisionsHtml(input([]), ru)).toContain("У этой стороны решений нет");
  });
});
