import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import type { Rules } from "../explain";
import type { AirForecast, Forecast, LiveUnit } from "../game-view";
import { airCenterHtml, forecastCenterHtml, lossInt, mainModifier, unitCardHtml, type CardData, type Explained } from "./attack-window";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
const en = JSON.parse(readFileSync(new URL("../../../data/locale/en.json", import.meta.url), "utf8")) as Record<string, string>;
const rules = JSON.parse(readFileSync(new URL("../../../data/rules.json", import.meta.url), "utf8")) as Rules;

const unit = (over: Partial<LiveUnit>): LiveUnit =>
  ({
    id: 1,
    class: "tank",
    side: 0,
    col: 3,
    row: 4,
    strength: 10,
    readiness_pct: 90,
    morale_pct: 85,
    exp: 1,
    entrenchment: 1,
    supply: 10,
    ap_halves: 10,
    strikes_left: 2,
    can_move: true,
    acted: false,
    hq_rating: null,
    nation: null,
    formation: null,
    name: null,
    attached_hq: null,
    pinned_hq: null,
    base_readiness_pct: 90,
    readiness_basis: { supply: 10, morale_pct: 85, exp_stars: 1, hq_pct: 0 },
    attacks_made: 0,
    attacks_received: 0,
    crossing_penalty_pct: 0,
    event_penalty_pct: 0,
    landing_penalty_pct: 0,
    terrain: "plain",
    hex_supply: 10,
    ...over,
  }) as LiveUnit;

const card = (u: LiveUnit, title: string, nation: string): CardData => ({
  unit: u,
  title,
  nation,
  subtitle: "Centurion · штаб 84-й бронетанковой дивизии",
  portrait: "<div class=\"tk\"></div>",
  stars: 1,
  apMax: 5,
  maxEntrench: 3,
  terrainName: "Равнина",
  fireName: u.class === "tank" ? "Танковая бригада" : "Пехотная бригада",
});

describe("attack window, SC style (R-UI-04)", () => {
  it("expected losses as whole steps, rounded half up", () => {
    expect(lossInt(0)).toBe(0);
    expect(lossInt(0.49)).toBe(0);
    expect(lossInt(0.5)).toBe(1);
    expect(lossInt(2.86)).toBe(3);
    expect(lossInt(1.58)).toBe(2);
  });

  it("card: hex portrait, «Соединение (Страна)», two columns in SC's order, entrenchment «тек./макс.»", () => {
    const html = unitCardHtml(card(unit({}), "7-я бронетанковая бригада", "Израиль"), "left", ru, rules);
    expect(html).toContain('class="aw-portrait"');
    expect(html).toContain("7-я бронетанковая бригада (Израиль)");
    expect(html).toContain("Centurion · штаб 84-й бронетанковой дивизии");
    expect(html).toContain('class="aw-about" data-unit="1"');
    const col = (cls: string) => [...html.split(cls)[1]!.split("</div></div>")[0]!.matchAll(/aw-l">([^<]+):/g)].map((m) => m[1]);
    expect(col('class="aw-col-l"')).toEqual(["Удары", "Сила", "Снабжение", "AP"]);
    expect(col('class="aw-col-r"')).toEqual(["Готовность", "Мораль", "Окопы"]);
    expect(html).toMatch(/Окопы:<\/span> <span[^>]*>1\/3</);
    expect(html).toMatch(/AP:<\/span> <span[^>]*>5\/5</);
  });

  it("the defender's card adds its terrain", () => {
    const html = unitCardHtml(card(unit({ class: "infantry" }), "Пехотная бригада", "Египет"), "right", ru, rules);
    expect(html).toContain("Местность:");
  });

  it("R-MODE-01: an enemy contact dates strength and experience until confirmed again, in either locale", () => {
    const stale = card(unit({ fog_contact: true, class: "infantry", strength: 6, exp: 100, intel_turn: 3 }), "Пехота", "Египет");
    const current = card(unit({ fog_contact: true, class: "infantry", strength: 6, exp: 100, intel_turn: null }), "Пехота", "Египет");
    const unknown = card(unit({ fog_contact: true, class: "infantry", strength: null as unknown as number, exp: null as unknown as number }), "Пехота", "Египет");
    expect(unitCardHtml(stale, "right", ru, rules)).toMatch(/Сила:<\/span> <span[^>]*>6 · по данным хода 3</);
    expect(unitCardHtml(stale, "right", en, rules)).toContain("6 · as of turn 3");
    const fresh = unitCardHtml(current, "right", ru, rules);
    expect(fresh).toMatch(/Сила:<\/span> <span[^>]*>6</);
    expect(fresh).not.toContain("по данным хода");
    expect(unitCardHtml(unknown, "right", ru, rules)).toMatch(/Сила:<\/span> <span[^>]*>\?</);
  });

  it("R-AIR-04: only a landed unit shows the helicopter readiness penalty in either locale", () => {
    const regular = card(unit({ class: "commando" }), "Commando", "Israel");
    const landed = card(unit({ class: "commando", readiness_pct: 70, landing_penalty_pct: 20 }), "Commando", "Israel");
    for (const [locale, line] of [[ru, "высадка с вертолёта: −20 п. п."], [en, "helicopter landing: −20 pp"]] as const) {
      expect(unitCardHtml(landed, "left", locale, rules)).toContain(line);
      expect(unitCardHtml(regular, "left", locale, rules)).not.toContain(line);
    }
  });

  it("R-COMBAT-02 1967 example: big integers, A and D with the main modifier, exact values in the tooltips", () => {
    const att = card(unit({}), "7-я бронетанковая бригада", "Израиль");
    const def = card(unit({ id: 2, class: "infantry", side: 1, strength: 8, readiness_pct: 80, entrenchment: 2 }), "Пехотная бригада", "Египет");
    const f: Forecast = {
      kind: "attack",
      forecast: {
        exchange: { vs_defender: { n: 9, a: 5.5, d: 5.2, p: 0.318 }, vs_attacker: { n: 6, a: 2, d: 5.5, p: 0.09 } },
        defender_losses: { expected: 2.86, low: 1, high: 5 },
        attacker_losses: { expected: 0.54, low: 0, high: 1 },
      },
    };
    const ex: Explained = {
      kind: "attack",
      inputs: [
        { strength: 10, readiness_pct: 90, shot_fraction: 1, attack: 5, shooter_exp: 1, attack_mult: 1, defense: 4, target_exp: 0, terrain_mult: 1, entrenchment: 2, defense_mult: 1, p_shift: 0 },
        { strength: 8, readiness_pct: 80, shot_fraction: 1, attack: 2, shooter_exp: 0, attack_mult: 1, defense: 5, target_exp: 1, terrain_mult: 1, entrenchment: 0, defense_mult: 1, p_shift: 0 },
      ],
      params: [],
      modifiers: { prepared_pct: 10, unsupplied_target_mult: 1, entrench_strip: 1 },
    };
    const html = forecastCenterHtml(att, def, f, ex, "", ru, rules);
    const bigs = [...html.matchAll(/class="aw-big tip"[^>]*>(\d+)</g)].map((m) => m[1]);
    expect(bigs).toEqual(["1", "3"]);
    expect(html).toContain("+10% A=5,5");
    expect(html).toContain("+30% D=5,2 · p 0,32");
    expect(html).toContain("ожидание 0,5 | 2,9 · 10–90%: 0–1 | 1–5");
    // The full lines live in the tooltips (R-UI-04: every number has its cause).
    expect(html).toContain("Огонь — Танковая бригада: A 5,5 (опыт 1: +10%) против D 5,2 (окопы 2: +30%) → p 0,32");
    expect(html).toContain("Ответ — Пехотная бригада: A 2 против D 5,5 (опыт 1: +10%) → p 0,09");
    expect(html).toContain("Подготовленная атака");
    expect(html).toContain("n = сила 10 × готовность 90%");
    expect(html).toContain('class="aw-arrow"');
  });

  it("main modifier: none when every factor is 1", () => {
    const i = { strength: 8, readiness_pct: 80, shot_fraction: 1, attack: 2, shooter_exp: 0, attack_mult: 1, defense: 5, target_exp: 0, terrain_mult: 1, entrenchment: 0, defense_mult: 1, p_shift: 0 };
    expect(mainModifier(i, "a", "Равнина", rules, ru)).toBeNull();
    expect(mainModifier({ ...i, terrain_mult: 1.5 }, "d", "Холмы", rules, ru)).toEqual({ pct: 50, name: "холмы" });
  });

  it("R-AIR-03: the strike forecast shows SAM losses on their own line", () => {
    const att = { title: "Ударная", subtitle: "", portrait: "", stars: 0, strength: 10, canSortie: true, readiness: 90, fatigue: 0, radius: 30, base: "", cls: "strike" };
    const fp = (n: number, a: number, d: number, p: number) => ({ n, a, d, p });
    const f: AirForecast = {
      escorts: [],
      interceptors: [],
      escort_duels: [],
      group_duels: [],
      strike: fp(9, 6, 3, 0.48),
      strike_losses: { expected: 4.32, low: 2, high: 6 },
      return_fire: fp(8, 1, 5, 0.06),
      umbrella: {
        fire: [
          { sam: 4, params: fp(2, 9, 5, 0.54) },
          { sam: 5, params: fp(2, 9, 5, 0.432) },
        ],
        losses: { expected: 1.94, low: 1, high: 3 },
        ew_penalty: 0,
        sead: false,
      },
    };
    const html = airCenterHtml(att, f, "", ru);
    expect(html).toContain("Огонь ЗРК (2) до удара: −1,9 шага (1–3)");
    const bigs = [...html.matchAll(/class="aw-big tip"[^>]*>(\d+)</g)].map((m) => m[1]);
    // Own losses: SAMs 1,94 + return fire 0,48 = 2,42 → 2.
    expect(bigs).toEqual(["2", "4"]);
    const open = airCenterHtml(att, { ...f, umbrella: { fire: [], losses: { expected: 0, low: 0, high: 0 }, ew_penalty: 0, sead: false } }, "", ru);
    expect(open).not.toContain("Огонь ЗРК");
  });

  it("R-AIR-03: a SAM's card shows its umbrella radius", () => {
    const html = unitCardHtml(card(unit({ class: "sam_mobile", sam_radius_hexes: 2, strikes_left: 0 }), "ЗРК", "Сирия"), "right", ru, rules);
    expect(html).toContain("Зонтик");
    expect(html).toContain("2 гекс.");
  });
});
