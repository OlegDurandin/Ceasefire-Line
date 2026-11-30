// Texts of the tactical screen (T-UI-01): the top strip, the bottom sheet's
// forecast and cards. Pure functions over the locale (data/tactical/locale).

import type { BattleFile, BattleView, CellView, ForecastView, Role, TacResult, UnitView } from "./types";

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

/** T-UI-01: turn, clock, day or night, score, the player's calls. */
export function topStrip(loc: Locale, v: BattleView, b: BattleFile, player: Role): string[] {
  const calls = v.calls[player === "attacker" ? 0 : 1];
  const hour = (b.start_hour + v.turn - 1) % 24;
  return [
    t(loc, "tac.ui.turn", { n: v.turn, max: v.max_turns }),
    `${t(loc, "tac.ui.clock", { h: hour })} ${t(loc, v.night ? "tac.ui.night" : "tac.ui.day")}`,
    t(loc, "tac.ui.score", { a: v.score.attacker_points, d: v.score.defender_points }),
    `${t(loc, "tac.ui.calls")}: ${calls.artillery}/${calls.mortar}/${calls.air}${calls.any ? `+${calls.any}` : ""}`,
  ];
}

export function unitName(loc: Locale, u: UnitView): string {
  return u.name ? t(loc, u.name) : t(loc, `tac.kind.${u.kind}`);
}

/** The forecast lines (T-COMBAT-01, as R-COMBAT-03 on the desktop). */
export function forecastLines(loc: Locale, f: ForecastView): string[] {
  const s = f.shot;
  const out = [
    t(loc, "tac.ui.forecast.expected", { x: num(loc, s.expected) }),
    t(loc, "tac.ui.forecast.spread", { lo: s.low, hi: s.high }),
    t(loc, "tac.ui.forecast.p", { n: s.params.n, p: num(loc, s.params.p, 2) }),
    t(loc, "tac.ui.forecast.suppress", { x: Math.round(s.p_suppress * 100) }),
  ];
  if (s.ambush) out.push(t(loc, "tac.ui.forecast.ambush"));
  if (f.reply) out.push(t(loc, "tac.ui.forecast.reply", { x: num(loc, f.reply.expected) }));
  return out;
}

/** Unit card (long press, T-UI-02). */
export function unitCard(loc: Locale, u: UnitView, source: { source: string; confirmed: boolean } | null): string[] {
  const out = [
    unitName(loc, u),
    t(loc, `tac.kind.${u.kind}`),
    t(loc, "tac.ui.card.steps", { s: u.steps }) + (u.damage ? ` · ${t(loc, "tac.ui.card.damage", { d: u.damage })}` : ""),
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

/** Hex card (long press on an empty hex). */
export function hexCard(loc: Locale, c: CellView, b: BattleFile): string[] {
  const out = [t(loc, `tac.terrain.${c.terrain}`), t(loc, "tac.ui.hex.level", { l: c.level })];
  const kp = b.key_points.find((k) => k.cell[0] === c.col && k.cell[1] === c.row);
  if (kp) out.push(t(loc, "tac.ui.hex.key_point", { name: t(loc, kp.name) }));
  if (c.control) out.push(t(loc, "tac.ui.hex.control", { side: t(loc, `tac.ui.${c.control}`) }));
  if (c.mine) out.push(t(loc, "tac.ui.hex.mine"));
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
