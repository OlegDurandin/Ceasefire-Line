import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { enemyPhaseSummary, type PhaseSummaryInput } from "./enemy-phase";
import type { UnitView } from "./types";

const read = (p: string) => readFileSync(resolve(process.cwd(), "..", p), "utf8");
const ru = JSON.parse(read("data/tactical/locale/ru.json")) as Record<string, string>;

const unit = (id: number, role: "attacker" | "defender", name: string, col: number, row: number, steps: number, x: Partial<UnitView> = {}): UnitView => ({
  id,
  role,
  kind: "inf_bn",
  name,
  col,
  row,
  steps,
  max_steps: 3,
  damage: 0,
  readiness_pct: 90,
  exp_stars: 0,
  entrench: 0,
  armor: false,
  attack_soft: 4,
  attack_hard: 1,
  defense: 4,
  move_points: 4,
  range: 2,
  on_map: true,
  arrives: null,
  suppressed: false,
  overwatch: false,
  activated: false,
  ...x,
});

const barak = unit(1, "attacker", "tac.tel_faher67.unit.isr_12", 4, 8, 3);
const b51 = unit(2, "attacker", "tac.tel_faher67.unit.isr_51", 6, 6, 1);
const recon = unit(3, "attacker", "tac.tel_faher67.unit.isr_recon", 5, 10, 2);
const pz4 = unit(10, "defender", "tac.tel_faher67.unit.syr_pz4", 4, 4, 1);
const hidden = 11;
const kps = [
  { col: 4, row: 1, name: "Тель-Фахр" },
  { col: 6, row: 5, name: "Тель-Азазият" },
];
const base = (x: Partial<PhaseSummaryInput>): PhaseSummaryInput => ({ player: "attacker", before: [barak, b51, recon, pz4], after: [barak, b51, recon], steps: [], enemies: new Map([[pz4.id, pz4]]), keyPoints: kps, ...x });

describe("the enemy phase's summary (T-UI-01, designer's decision 2026-12-06)", () => {
  it("t_ui_01_enemy_summary_names_own_losses_and_counts_hidden_fire", () => {
    const lines = enemyPhaseSummary(
      ru,
      base({
        after: [{ ...barak, steps: 1, suppressed: true }, recon],
        steps: [
          { events: [{ type: "fired", shooter: hidden, target: 1, hits: 2 }, { type: "steps_lost", unit: 1, steps: 2 }, { type: "suppressed", unit: 1 }], seen: [pz4.id] },
          { events: [{ type: "fired", shooter: pz4.id, target: 2, hits: 1 }, { type: "steps_lost", unit: 2, steps: 1 }, { type: "destroyed", unit: 2 }], seen: [pz4.id] },
        ],
      }),
    );
    expect(lines.map((l) => l.text)).toEqual([
      "12-й батальон «Барак»: −2, осталось 1 из 3, подавлен",
      "51-й батальон уничтожен у точки «Тель-Азазият»",
      "Выстрелов по вам: 2, из невидимых позиций: 1",
      "Точки не изменились.",
    ]);
    expect(lines[0]!.at).toEqual({ col: 4, row: 8 });
    expect(lines[1]!.tone).toBe("bad");
  });

  it("t_ui_01_enemy_summary_hides_what_the_player_did_not_see (T-LOS-02)", () => {
    const lines = enemyPhaseSummary(
      ru,
      base({
        before: [barak, pz4],
        after: [barak],
        steps: [
          // Overwatch fire: the dug-in tank (seen) is destroyed; a hidden unit takes a step — only counted as hits.
          { events: [{ type: "fired", shooter: 1, target: pz4.id, hits: 1 }, { type: "destroyed", unit: pz4.id }], seen: [pz4.id] },
          { events: [{ type: "fired", shooter: 1, target: hidden, hits: 1 }, { type: "steps_lost", unit: hidden, steps: 1 }], seen: [] },
          { events: [{ type: "key_point", hex: { q: 6, r: 2 }, role: "attacker" }], seen: [] },
        ],
      }),
    );
    const text = lines.map((l) => l.text);
    expect(text).toContain("Противник: Вкопанный Pz IV у входа в Тель-Фахр уничтожен у точки «Тель-Азазият»");
    expect(text).toContain("Огонь из наблюдения: выстрелов 2, попаданий 2");
    expect(text).toContain("По вам не стреляли.");
    expect(text).toContain("Точка «Тель-Азазият» теперь ваша");
    expect(text.join(" ")).not.toMatch(/\b11\b/);
    expect(text.some((l) => l.startsWith("Противник: ") && l.includes("−1"))).toBe(false);
  });
});
