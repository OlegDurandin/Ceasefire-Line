import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { encodeSave } from "../save";
import { listSaves, loadScreenHtml } from "./load-screen";
import { MENU_ITEMS, mainMenuHtml, stepMenu } from "./main-menu";
import type { ScenarioCard } from "./scenario-screen";
import { DIFFICULTY, difficultyLabel, flagBadge, formatPct, sideScreenHtml, stepDifficulty } from "./side-screen";
import { warAimsHtml } from "./war-aims";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;

const golan: ScenarioCard = {
  id: "golan67",
  name: "Голаны-67",
  startDate: "1967-06-09",
  turns: 4,
  hexKm: 5,
  sideKeys: ["isr", "syr"],
  image: null,
  dates: null,
  question: null,
  victory: [],
  sideFlags: [{ stripes: [["#ffffff", 0.5], ["#2b59c3", 0.5]], vertical: false, emblem: null }, null],
  sideColors: ["#9fb3bf", "#b59c63"],
};

/** An in-memory Storage. */
function memory(items: Record<string, string> = {}): Storage {
  const m = new Map(Object.entries(items));
  return {
    get length() {
      return m.size;
    },
    key: (i: number) => [...m.keys()][i] ?? null,
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
    clear: () => m.clear(),
  };
}

describe("main menu", () => {
  it("lists the six items in SC order, the selected one marked", () => {
    const html = mainMenuHtml("load", ru);
    const order = ["Одиночная игра", "Хотсит", "Обучение", "Загрузить игру", "Опции", "Редактор карт"].map((s) => html.indexOf(s));
    expect(order.every((x, k) => x > 0 && (k === 0 || x > order[k - 1]!))).toBe(true);
    expect(html).toMatch(/class="mm-item on" id="mm-load"/);
    expect(html.match(/class="mm-item/g)).toHaveLength(MENU_ITEMS.length);
  });

  it("↑ ↓ move through the items and wrap around", () => {
    expect(stepMenu("single", 1)).toBe("hotseat");
    expect(stepMenu("single", -1)).toBe("editor");
    expect(stepMenu("editor", 1)).toBe("single");
  });
});

describe("«Выбор стороны» and difficulty (GDD section 16)", () => {
  it("difficulty levels −20 … +50, default 0, the stepper stops at the ends", () => {
    expect(DIFFICULTY).toEqual([-20, -10, 0, 10, 25, 50]);
    expect(stepDifficulty(0, 1)).toBe(10);
    expect(stepDifficulty(0, -1)).toBe(-10);
    expect(stepDifficulty(-20, -1)).toBe(-20);
    expect(stepDifficulty(50, 1)).toBe(50);
    expect(stepDifficulty(7, 1)).toBe(10); // not a level: from the default
  });

  it("labels: name and signed percent", () => {
    expect(formatPct(-20)).toBe("−20%");
    expect(formatPct(0)).toBe("0%");
    expect(formatPct(25)).toBe("+25%");
    expect(difficultyLabel(-20, ru)).toBe("Очень лёгкая (−20%)");
    expect(difficultyLabel(0, ru)).toBe("Средняя (0%)");
    expect(difficultyLabel(50, ru)).toBe("Невозможная (+50%)");
  });

  it("side rows with flag badges, the AI's monitor by the other side, ▲ ▼ disabled at the ends", () => {
    const html = sideScreenHtml(golan, "syr", 50, ru);
    expect(html).toContain("Выбор стороны");
    expect(html).toContain("Выберите сторону (первой ходит Израиль)");
    expect(html).toMatch(/class="sd-row" data-side="isr"[\s\S]*?class="flag-badge"[\s\S]*?class="sd-ai" title="За эту сторону играет компьютер"><svg/);
    expect(html).toMatch(/class="sd-row on" data-side="syr"[\s\S]*?class="sd-ai"><\/span>/);
    expect(html).toContain("Невозможная (+50%)");
    expect(html).toMatch(/data-diff="1"[^>]* disabled/);
    expect(html).not.toMatch(/data-diff="-1"[^>]* disabled/);
    expect(sideScreenHtml(golan, "isr", -20, ru)).toMatch(/data-diff="-1"[^>]* disabled/);
    expect(html).toContain('id="sd-ok"');
  });

  it("a side without a flag gets a disc of its colour", () => {
    expect(flagBadge(null, "#b59c63")).toContain('fill="#b59c63"');
  });
});

describe("«Отчёт о целях войны»", () => {
  it("title with the side, flag badge, the role text in paragraphs, «Щёлкните, чтобы закрыть»", () => {
    const html = warAimsHtml("Израиль", flagBadge(golan.sideFlags![0]), "briefing.x.role.isr", { ...ru, "briefing.x.role.isr": "Первый.\n\nВторой." });
    expect(html).toContain("Отчёт о целях войны: Израиль");
    expect(html).toContain('class="flag-badge"');
    expect(html).toContain("<p>Первый.</p><p>Второй.</p>");
    expect(html).toContain("Щёлкните, чтобы закрыть");
  });
});

describe("«Загрузить игру»", () => {
  it("lists the autosaves with turn, side to move and mode; skips non-saves and empty logs", () => {
    const s = memory({
      "cl.save.golan67": encodeSave('[{"type":"end_phase"}]', new Map(), 1, 5, 25, { turn: 3, side: 1 }),
      "cl.save.sinai67": encodeSave('[{"type":"end_phase"}]', new Map()),
      "cl.save.velen": encodeSave("[]", new Map()),
      "cl.settings": "{}",
      "cl.save.broken": "not json",
    });
    const sinai: ScenarioCard = { ...golan, id: "sinai67", name: "Синай-67", sideKeys: ["isr", "egy"] };
    const saves = listSaves(() => s, [golan, sinai], ru);
    expect(saves).toEqual([
      { id: "golan67", name: "Голаны-67", turn: 3, side: "Сирия", mode: "За Израиль против ИИ, Очень трудная (+25%)" },
      { id: "sinai67", name: "Синай-67", turn: null, side: null, mode: "Хотсит" },
    ]);
    const html = loadScreenHtml(saves, "golan67", ru);
    expect(html).toMatch(/class="ss-row ld-row on" data-load="golan67"/);
    expect(html).toContain("<span>3</span><span>Сирия</span>");
    expect(html).toContain('id="ld-cancel"');
  });

  it("no storage — an empty list with a note", () => {
    expect(
      listSaves(
        () => {
          throw new Error("denied");
        },
        [golan],
        ru,
      ),
    ).toEqual([]);
    expect(loadScreenHtml([], null, ru)).toContain("Сохранённых партий нет.");
  });
});
