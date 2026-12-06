// Texts of the tactical screen (T-UI-01): the top bar in plain language, the
// objective strip, the score's explanation, the bottom sheet's guidance,
// forecast and cards. Pure functions over the locale (data/tactical/locale).

import type { BattleFile, BattleView, CallKind, Calls, CellView, ForecastView, Role, TacResult, TacRulesFile, UnitView } from "./types";

export type Locale = Record<string, string>;

/** A locale string with `{name}` placeholders filled; the key itself if missing. */
export function t(loc: Locale, key: string, vars: Record<string, string | number> = {}): string {
  const s = loc[key] ?? key;
  return s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}

/** A number with the locale's decimal mark (`tac.ui.decimal`). */
export function num(loc: Locale, x: number, digits = 1): string {
  return x.toFixed(digits).replace(".", loc["tac.ui.decimal"] ?? ".");
}

/**
 * A counted noun: `<base>.one|few|many` by the Russian rule (1, 21 — one;
 * 2–4, 22–24 — few; else many); English gives `few` the plural too.
 */
export function plural(loc: Locale, base: string, n: number): string {
  const a = Math.abs(Math.trunc(n));
  const form = a % 10 === 1 && a % 100 !== 11 ? "one" : a % 10 >= 2 && a % 10 <= 4 && (a % 100 < 12 || a % 100 > 14) ? "few" : "many";
  return loc[`${base}.${form}`] ?? loc[`${base}.many`] ?? base;
}

export type Gender = "m" | "f" | "pl";

/**
 * The grammatical gender of a unit's name for «уничтожен / уничтожена /
 * уничтожены» (Russian; the English strings are the same for all three): the
 * first word without digits — «-ые», «-ие», «-ства» plural; «-ая», «-яя»,
 * «-а», «-я» feminine; else masculine («12-й батальон», «Разведрота»,
 * «ПТ-средства гарнизона»).
 */
export function genderOf(name: string): Gender {
  const w =
    name
      .split(/\s+/)
      .find((x) => x && !/\d/.test(x))
      ?.toLowerCase()
      .replace(/[«»"]/g, "") ?? "";
  if (/(ые|ие|ства)$/.test(w)) return "pl";
  if (/(ая|яя|а|я)$/.test(w)) return "f";
  return "m";
}

/** The local hour of a turn (T-SCALE-02: turn 1 = start_hour, a turn is an hour). */
export function hourOf(b: BattleFile, turn: number): number {
  return (b.start_hour + turn - 1) % 24;
}

/** T-UI-01 top bar: «Ход 1 из 8 · 12:00, день». */
export function turnLine(loc: Locale, v: BattleView, b: BattleFile): string {
  return t(loc, "tac.ui.turn_line", {
    turn: t(loc, "tac.ui.turn", { n: v.turn, max: v.max_turns }),
    clock: t(loc, "tac.ui.clock", { h: hourOf(b, v.turn) }),
    phase: t(loc, v.night ? "tac.ui.night" : "tac.ui.day"),
  });
}

/** Points of the player and of the enemy. */
function points(v: BattleView, player: Role): [number, number] {
  return player === "attacker" ? [v.score.attacker_points, v.score.defender_points] : [v.score.defender_points, v.score.attacker_points];
}

export type Lead = "you" | "enemy" | "even";

/** The score that says who leads: «Счёт: вы 0 — противник 9» and «ведёт противник». */
export function scoreLine(loc: Locale, v: BattleView, player: Role): { text: string; lead: string; who: Lead } {
  const [a, d] = points(v, player);
  const who: Lead = a > d ? "you" : a < d ? "enemy" : "even";
  return { text: t(loc, "tac.ui.score", { a, d }), lead: t(loc, `tac.ui.score.lead_${who}`), who };
}

/** Tap on the score: how it is counted (T-RES-01/02), with the current numbers. */
export function scoreExplain(loc: Locale, v: BattleView, rules: TacRulesFile, player: Role): string[] {
  const r = rules.result;
  const held = (role: Role) => v.cells.filter((c) => c.key_point && c.control === role).length;
  const enemy: Role = player === "attacker" ? "defender" : "attacker";
  const [a, d] = points(v, player);
  const kYou = held(player);
  const kEnemy = held(enemy);
  // Points for destroyed steps: the rest of each side's score.
  const sYou = Math.round((a - kYou * r.key_point) / r.step);
  const sEnemy = Math.round((d - kEnemy * r.key_point) / r.step);
  const out = [
    t(loc, "tac.ui.score.rule", { kp: r.key_point, st: r.step }),
    t(loc, "tac.ui.score.you", { k: kYou, kp: r.key_point, s: sYou, a }),
    t(loc, "tac.ui.score.enemy", { k: kEnemy, kp: r.key_point, s: sEnemy, d }),
  ];
  if (kYou === 0 && kEnemy > 0) out.push(t(loc, "tac.ui.score.start"));
  if (player === "attacker") out.push(t(loc, "tac.ui.score.win", { v: r.thresholds.victory }));
  return out;
}

/** «A, B и C» in the locale. */
export function listJoin(loc: Locale, items: string[]): string {
  if (items.length <= 1) return items.join("");
  return items.slice(0, -1).join(t(loc, "tac.ui.list_sep")) + t(loc, "tac.ui.list_and") + items[items.length - 1]!;
}

/** The objective strip from the battle data: take its key points before the hour the last turn ends. */
export function objectiveLine(loc: Locale, b: BattleFile, maxTurns: number): string {
  // Quoted, so the names stay in the nominative after «взять точки» (audit 2026-12-06, №8).
  const names = b.key_points.map((k) => `«${t(loc, k.name)}»`);
  return t(loc, "tac.ui.objective", { points: listJoin(loc, names), h: hourOf(b, maxTurns + 1) });
}

export type SupportKind = CallKind | "any";

/** Support left as icons with counts: smoke draws on the artillery calls (T-SUP-01); HQ calls fit any kind. */
export function supportItems(loc: Locale, c: Calls): { kind: SupportKind; n: number; tip: string }[] {
  const items: { kind: SupportKind; n: number }[] = [
    { kind: "artillery", n: c.artillery },
    { kind: "smoke", n: c.artillery },
    { kind: "mortar", n: c.mortar },
    { kind: "air", n: c.air },
  ];
  if (c.any) items.push({ kind: "any", n: c.any });
  return items.map((i) => {
    const name = i.kind === "any" ? t(loc, "tac.ui.support.any") : t(loc, `tac.ui.support.${i.kind}`);
    return { ...i, tip: `${t(loc, "tac.ui.support.left", { kind: name, n: i.n })}. ${t(loc, `tac.ui.support.tip.${i.kind}`)}` };
  });
}

/** What the bottom sheet's guidance depends on. */
export interface GuideState {
  playerToAct: boolean;
  selected: boolean;
  readyUnits: number;
  moves: number;
  targets: number;
  pending: "move" | "fire" | "assault" | "support" | null;
  pathLength: number;
  supportMode: boolean;
  /** The nearest key point not yet held, for «двигаться к …». */
  goal: string | null;
}

/** What to do next, in plain words. */
export function guideLine(loc: Locale, g: GuideState): string {
  if (!g.playerToAct) return t(loc, "tac.ui.hint.enemy");
  if (!g.selected) return t(loc, g.readyUnits ? "tac.ui.guide.select" : "tac.ui.hint.end_phase");
  if (g.supportMode) return t(loc, g.pending === "support" ? "tac.ui.guide.support_pending" : "tac.ui.guide.support");
  if (g.pending === "move") return t(loc, "tac.ui.guide.move", { n: g.pathLength, hexes: plural(loc, "tac.ui.hexes", g.pathLength) });
  if (g.pending === "fire") return t(loc, "tac.ui.guide.fire");
  if (g.pending === "assault") return t(loc, "tac.ui.guide.assault");
  if (g.targets) return t(loc, "tac.ui.guide.unit");
  if (g.moves) return t(loc, "tac.ui.guide.unit_no_targets", { goal: g.goal ?? "" });
  return t(loc, "tac.ui.guide.unit_stuck");
}

/** The compass word for the map's up bearing (map.json bearing_deg), to the nearest quarter. */
export function compass(loc: Locale, bearing: number): string {
  const q = ((Math.round(bearing / 90) % 4) + 4) % 4;
  return t(loc, "tac.ui.compass", { dir: t(loc, `tac.ui.compass.${q * 90}`) });
}

export function unitName(loc: Locale, u: UnitView): string {
  return u.name ? t(loc, u.name) : t(loc, `tac.kind.${u.kind}`);
}

/** One side's expected loss in the forecast: the expectation and the 10–90% spread. */
export interface LossView {
  x: string;
  range: string;
}

/**
 * The forecast in words with big numbers (T-COMBAT-01, as R-COMBAT-03 on the
 * desktop; designer's decision 2026-12-06): the losses of both sides and
 * their spread from the same forecast function, a red warning when the reply
 * may destroy the shooter (its high end reaches the steps left); the shots and
 * the hit chance only in the expanded sheet (no «p»).
 */
export interface ForecastText {
  enemy: LossView;
  /** The reply, or null when there is none (out of reach, ambush). */
  you: LossView | null;
  notes: string[];
  warn: string | null;
  detail: string[];
}

export function forecastText(loc: Locale, f: ForecastView, shooter: { name: string; steps: number }): ForecastText {
  const s = f.shot;
  const loss = (x: { expected: number; low: number; high: number }): LossView => ({ x: num(loc, x.expected), range: t(loc, "tac.ui.forecast.range", { lo: x.low, hi: x.high }) });
  const notes = [t(loc, "tac.ui.forecast.suppress_chance", { x: Math.round(s.p_suppress * 100) })];
  if (s.ambush) notes.push(t(loc, "tac.ui.forecast.ambush"));
  if (!f.reply) notes.push(t(loc, "tac.ui.forecast.no_reply"));
  let warn: string | null = null;
  if (f.reply && f.reply.high >= shooter.steps) warn = t(loc, shooter.steps <= 1 ? "tac.ui.forecast.warn_last" : "tac.ui.forecast.warn_kill", { unit: shooter.name });
  const pct = (p: number) => Math.round(p * 100);
  const detail = [t(loc, "tac.ui.forecast.detail", { n: s.params.n, p: pct(s.params.p) })];
  if (f.reply) detail.push(t(loc, "tac.ui.forecast.reply_detail", { n: f.reply.params.n, p: pct(f.reply.params.p) }));
  return { enemy: loss(s), you: f.reply ? loss(f.reply) : null, notes, warn, detail };
}

/** Unit card (long press, T-UI-02). */
export function unitCard(loc: Locale, u: UnitView, source: { source: string; confirmed: boolean } | null): string[] {
  const out = [
    unitName(loc, u),
    t(loc, `tac.kind.${u.kind}`),
    t(loc, "tac.ui.card.strength", { s: u.steps, m: u.max_steps }) + (u.damage ? ` · ${t(loc, "tac.ui.card.damage", { d: u.damage })}` : ""),
    t(loc, "tac.ui.card.readiness", { r: u.readiness_pct }) + ` · ${t(loc, "tac.ui.card.exp", { e: "★".repeat(u.exp_stars) || "0" })}`,
    t(loc, "tac.ui.card.attack", { s: num(loc, u.attack_soft), h: num(loc, u.attack_hard) }),
    t(loc, "tac.ui.card.defense", { d: num(loc, u.defense) }) + ` · ${t(loc, "tac.ui.card.entrench", { e: u.entrench })}`,
    t(loc, "tac.ui.card.move", { m: u.move_points, r: u.range }),
  ];
  if (u.suppressed) out.push(t(loc, "tac.ui.card.suppressed"));
  if (u.overwatch) out.push(t(loc, "tac.ui.card.overwatch"));
  if (!u.on_map && u.arrives) out.push(t(loc, "tac.ui.card.arrives", { t: u.arrives }));
  if (source) {
    out.push(t(loc, "tac.ui.card.source", { s: source.source }));
    if (!source.confirmed) out.push(t(loc, "tac.ui.card.unconfirmed"));
  }
  return out;
}

/** Hex card (long press on an empty hex); `ghostTurn` — an enemy was last seen here then (T-LOS-02). */
export function hexCard(loc: Locale, c: CellView, b: BattleFile, ghostTurn: number | null = null): string[] {
  const out = [t(loc, `tac.terrain.${c.terrain}`), t(loc, "tac.ui.hex.level", { l: c.level })];
  const kp = b.key_points.find((k) => k.cell[0] === c.col && k.cell[1] === c.row);
  if (kp) out.push(t(loc, "tac.ui.hex.key_point", { name: t(loc, kp.name) }));
  if (c.control) out.push(t(loc, "tac.ui.hex.control", { side: t(loc, `tac.ui.${c.control}`) }));
  if (c.mine) out.push(t(loc, "tac.ui.hex.mine"));
  if (ghostTurn !== null) out.push(t(loc, "tac.ui.ghost", { t: ghostTurn }));
  else if (!c.seen) out.push(t(loc, "tac.ui.hex.fog"));
  return out;
}

/** The result screen (T-RES-01/02). */
export function resultLines(loc: Locale, r: TacResult): string[] {
  return [
    t(loc, `tac.ui.outcome.${r.outcome}`),
    t(loc, "tac.ui.result.margin", { m: r.margin > 0 ? `+${r.margin}` : r.margin }),
    t(loc, "tac.ui.result.points", { a: r.attacker_points, d: r.defender_points }),
    t(loc, "tac.ui.result.key_points", { k: r.key_points_taken }),
  ];
}

// --- Phases and objectives (IGOUGO, designer's decisions 2026-12-06) -------

/**
 * T-RES-01/02: how many key points the side must hold at the end to win on
 * points alone — the least k with key_point × k − key_point × (n − k) ≥ the
 * victory margin (3 points → 2: 6 − 3 = 3).
 */
export function pointsNeeded(n: number, rules: TacRulesFile): number {
  const r = rules.result;
  for (let k = 1; k <= n; k++) if (r.key_point * k - r.key_point * (n - k) >= r.thresholds.victory) return k;
  return n;
}

/**
 * T-UI-01 objective bar, always on top: «Взять 2 из 3 точек к 20:00 · сейчас 0»
 * for the attacker, «Удержать 2 из 3 точек до 20:00 · сейчас 3» for the defender.
 */
export function objectiveBar(loc: Locale, v: BattleView, b: BattleFile, rules: TacRulesFile, player: Role): string {
  const points = v.cells.filter((c) => c.key_point);
  const held = points.filter((c) => c.control === player).length;
  return t(loc, player === "attacker" ? "tac.ui.goal.take" : "tac.ui.goal.hold", {
    need: pointsNeeded(points.length, rules),
    n: points.length,
    h: hourOf(b, v.max_turns + 1),
    k: held,
  });
}

/** What the goal is made of: the points needed, how many, the deadline hour, held now; the key point's worth. */
export function goalNumbers(v: BattleView, b: BattleFile, rules: TacRulesFile, player: Role) {
  const points = v.cells.filter((c) => c.key_point);
  return { need: pointsNeeded(points.length, rules), n: points.length, h: hourOf(b, v.max_turns + 1), k: points.filter((c) => c.control === player).length, kp: rules.result.key_point };
}

/**
 * The one-line top bar (audit 2026-12-06, №11): «Ход 1/8 · 12:00» (« · ночь»
 * at night) and the goal «0 из 2 точек · к 20:00»; the whole objective by a
 * tap on the bar («i»).
 */
export function barTurn(loc: Locale, v: BattleView, b: BattleFile): string {
  const s = t(loc, "tac.ui.bar.turn", { n: v.turn, max: v.max_turns, h: hourOf(b, v.turn) });
  return v.night ? `${s} · ${t(loc, "tac.ui.bar.night")}` : s;
}

export function barGoal(loc: Locale, v: BattleView, b: BattleFile, rules: TacRulesFile, player: Role): string {
  return t(loc, player === "attacker" ? "tac.ui.bar.goal" : "tac.ui.bar.goal_hold", goalNumbers(v, b, rules, player));
}

/** The briefing's main line (designer's decision 2026-12-06): «Чтобы победить, удержите 2 из 3 точек к 20:00.» */
export function winLine(loc: Locale, v: BattleView, b: BattleFile, rules: TacRulesFile, player: Role): string {
  return t(loc, player === "attacker" ? "tac.ui.brief.win_line" : "tac.ui.brief.win_line_hold", goalNumbers(v, b, rules, player));
}

/** The briefing's rules in plain words: the turn and the score; the outcome thresholds go under «Подробнее». */
export function briefingBasics(loc: Locale, rules: TacRulesFile): string[] {
  return [t(loc, "tac.ui.brief.rule_turns"), t(loc, "tac.ui.brief.rule_score", { kp: rules.result.key_point, st: rules.result.step })];
}

/** T-TURN-01: «Ваша фаза» / «Фаза противника». */
export function phaseLabel(loc: Locale, v: BattleView, player: Role): string {
  return t(loc, v.active === player ? "tac.ui.phase.you" : "tac.ui.phase.enemy");
}

/** The briefing's rules of the score and the outcomes, from the data (T-RES-01/02). */
export function briefingRules(loc: Locale, rules: TacRulesFile): string[] {
  const r = rules.result;
  const th = r.thresholds;
  const signed = (x: number) => (x > 0 ? `+${x}` : x < 0 ? `−${Math.abs(x)}` : "0");
  return [
    t(loc, "tac.ui.brief.score", { kp: r.key_point, st: r.step }),
    t(loc, "tac.ui.brief.win", { v: signed(th.victory), dv: signed(th.decisive) }),
    t(loc, "tac.ui.brief.draw", { lo: signed(th.defeat + 1), hi: signed(th.victory - 1) }),
    t(loc, "tac.ui.brief.lose", { l: signed(th.defeat), r: signed(th.rout) }),
  ];
}

/** A ready unit as the hint line weighs it (T-UI-01: «что делать сейчас»). */
export interface HintUnit {
  id: number;
  name: string;
  /** Visible enemies it can fire at or assault now. */
  targets: number;
  /** Hexes to the nearest key point not held by the player. */
  goalDist: number | null;
  suppressed: boolean;
  /** A visible enemy stands next to it. */
  threatened: boolean;
}

export interface HintState {
  playerToAct: boolean;
  /** The player's units that have not acted in this phase. */
  ready: HintUnit[];
  /** The nearest key point not held by the player (its name). */
  goal: string | null;
  /** All key points are the player's. */
  allHeld: boolean;
}

/**
 * The hint line in the bottom sheet with nothing selected: the next step in
 * plain words and the unit it is about (a tap on the hint selects it). In
 * order: a suppressed unit, a unit with an enemy next to it, a unit that can
 * fire, the unit nearest the next key point; nobody left — end the phase.
 */
export function hintLine(loc: Locale, h: HintState): { text: string; unit: number | null } {
  if (!h.playerToAct) return { text: t(loc, "tac.ui.hint.enemy"), unit: null };
  if (!h.ready.length) return { text: t(loc, "tac.ui.hint.end_phase"), unit: null };
  const say = (key: string, u: HintUnit, vars: Record<string, string | number> = {}) => ({ text: t(loc, key, { unit: u.name, ...vars }), unit: u.id });
  const pressed = h.ready.find((u) => u.suppressed);
  if (pressed) return say("tac.ui.hint.suppressed", pressed);
  const threatened = h.ready.find((u) => u.threatened && u.targets > 0);
  if (threatened) return say("tac.ui.hint.threat", threatened);
  const shooter = h.ready.find((u) => u.targets > 0);
  if (shooter) return say("tac.ui.hint.fire", shooter);
  const movers = h.ready.filter((u) => u.goalDist !== null).sort((a, b) => a.goalDist! - b.goalDist! || a.id - b.id);
  if (h.goal && movers.length) return say("tac.ui.hint.goal", movers[0]!, { goal: h.goal, d: movers[0]!.goalDist!, hexes: plural(loc, "tac.ui.hexes", movers[0]!.goalDist!) });
  if (h.allHeld) return say("tac.ui.hint.hold", h.ready[0]!);
  return say("tac.ui.hint.select", h.ready[0]!);
}
