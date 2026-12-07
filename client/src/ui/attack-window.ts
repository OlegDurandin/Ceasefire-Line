// R-UI-04: the attack window at the bottom centre, styled after Strategic
// Command's (designer, 2026-11-29: «Окно боя — хочу такое же»): attacker card
// | red centre with the attacker's class in a big arrow and the two expected
// losses as big integers | defender card. A card: the token in a hexagonal
// bronze frame, «Соединение (Страна)», the experience stars, then two columns
// of values. States: a unit selected and no target — the idle panel as in SC
// (its card | minimap | hex under the pointer, laid out by play.ts); a
// target hovered or aimed — centre and right card; after a combat the centre
// shows the actual losses for a moment. Every number has a tooltip with its
// cause: the exact expectation, the 10–90% spread and the full fire lines live
// in the tooltips of the centre (R-COMBAT-03).

import { attrText, fireLines, num, readinessTip, supplyTip, type AttackModifiers, type FireInput, type FireParams, type Rules } from "../explain";
import type { AirForecast, FireParamsView, Forecast, LiveUnit } from "../game-view";
import { fill } from "../log";
import { classIcon } from "./icons";

type Locale = Record<string, string>;

export interface CardData {
  unit: LiveUnit;
  /** The formation's name (class when it has none). */
  title: string;
  /** Country, in brackets after the title as in SC. */
  nation: string;
  /** «Модель · штаб» (small line). */
  subtitle: string;
  /** The token as HTML (ui/token-svg.ts). */
  portrait: string;
  stars: number;
  apMax: number | null;
  maxEntrench: number | null;
  terrainName: string;
  /** Class name for the fire lines, nominative after a dash («Огонь — Танковая бригада»). */
  fireName: string;
}

/** R-AIR-01: an aircraft's card. */
export interface AirCardData {
  title: string;
  subtitle: string;
  portrait: string;
  stars: number;
  strength: number;
  canSortie: boolean;
  readiness: number;
  fatigue: number;
  radius: number;
  base: string;
  /** Unit class (the arrow's icon). */
  cls: string;
}

/** The right card of an air strike on an airfield. */
export interface AirfieldCardData {
  title: string;
  subtitle: string;
  parked?: number;
}

/** Game.explain(): the core's fire inputs and their parameters. */
export interface Explained {
  kind: string;
  inputs: FireInput[];
  params: FireParams[];
  /** Attacks only: rule variants in this attack. */
  modifiers?: AttackModifiers;
}

const MAX_STARS = 3;

/** Losses as shown: «−2», «−0,7»; zero without the minus («0»). */
export function lossText(x: number, digits = 1): string {
  const t = num(x, digits);
  return /^0([,.]0*)?$/.test(t) ? "0" : `−${t}`;
}

/** SC shows expected losses as whole steps: the expectation rounded half up. */
export function lossInt(x: number): number {
  return Math.max(0, Math.floor(x + 0.5 + 1e-9));
}

/** The biggest factor of A or D besides the base value, as a signed percent and its cause. */
export function mainModifier(
  i: FireInput,
  which: "a" | "d",
  terrainName: string,
  rules: Rules,
  ru: Locale,
  mods?: AttackModifiers,
): { pct: number; name: string } | null {
  const t = (k: string) => ru[k] ?? k;
  const c = rules.combat;
  const unsupplied = mods?.unsupplied_target_mult ?? 1;
  const cand: [number, string][] =
    which === "a"
      ? [
          [i.attack_mult / unsupplied, t("ui.night_mult")],
          [unsupplied, t("ui.unsupplied_target").toLowerCase()],
          [1 + c.exp_attack_bonus * i.shooter_exp, `${t("ui.exp")} ${i.shooter_exp}`],
        ]
      : [
          [i.terrain_mult, terrainName.toLowerCase()],
          [1 + c.entrench_defense_bonus * i.entrenchment, `${t("ui.entrench")} ${i.entrenchment}`],
          [i.defense_mult, t("ui.canal_mult")],
          [1 + c.exp_defense_bonus * i.target_exp, `${t("ui.exp")} ${i.target_exp}`],
        ];
  const [k, name] = cand.reduce((m, x) => (Math.abs(x[0] - 1) > Math.abs(m[0] - 1) ? x : m), [1, ""] as [number, string]);
  if (k === 1) return null;
  return { pct: Math.round((k - 1) * 100), name };
}

const pctText = (pct: number) => `${pct > 0 ? "+" : "−"}${Math.abs(pct)}%`;

/** «Огонь — Танковая бригада: A 5,5 (опыт 1: +10%) против D 5,2 (окопы 2: +60%) → p 0,32». */
function fireSummary(head: string, i: FireInput, p: FireParams, terrainName: string, rules: Rules, ru: Locale, mods?: AttackModifiers): string {
  const t = (k: string) => ru[k] ?? k;
  const m = (which: "a" | "d") => {
    const x = mainModifier(i, which, terrainName, rules, ru, which === "a" ? mods : undefined);
    return x ? ` (${x.name}: ${pctText(x.pct)})` : "";
  };
  return `${head}: A ${num(p.a, 1)}${m("a")} ${t("ui.versus")} D ${num(p.d, 1)}${m("d")} → p ${num(p.p, 2)}`;
}

/** SC-alignment variants of this attack, one line each (R-COMBAT-07, -05, -02). */
export function variantLines(m: AttackModifiers | undefined, ru: Locale): string[] {
  if (!m) return [];
  const t = (k: string) => ru[k] ?? k;
  const out: string[] = [];
  if (m.prepared_pct) out.push(`${t("ui.prepared_attack")}: ${t("ui.readiness")} +${m.prepared_pct} ${t("ui.pp")}`);
  if (m.unsupplied_target_mult !== 1) out.push(`${t("ui.unsupplied_target")}: A × ${num(m.unsupplied_target_mult)}`);
  if (m.entrench_strip) out.push(`${t("ui.strips_entrench")}: −${m.entrench_strip}`);
  return out;
}

const tipAttr = (s: string) => `title="${attrText(s)}"`;

/** Experience stars (three, the earned ones lit). */
function starsHtml(n: number, rules: Rules, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const expTip = fill(t("ui.exp_tip"), {
    atk: num(rules.combat.exp_attack_bonus * 100, 0),
    def: num(rules.combat.exp_defense_bonus * 100, 0),
    rdy: num(rules.readiness.exp_bonus * 100, 0),
  });
  return `<div class="aw-stars" title="${attrText(expTip)}" aria-label="${attrText(fill(t("ui.stars_label"), { n, max: MAX_STARS }))}">${"★".repeat(n)}<span class="aw-star-off">${"★".repeat(Math.max(0, MAX_STARS - n))}</span></div>`;
}

/** «Сила: 10» with the value's tooltip. */
const statLine = (label: string, value: string, tip: string) =>
  `<div class="aw-stat"><span class="aw-l">${label}:</span> <span class="aw-v${tip ? " tip" : ""}"${tip ? ` title="${attrText(tip)}"` : ""}>${value}</span></div>`;

/** The hexagonal bronze frame around the token (SC's portrait). */
const portraitHtml = (portrait: string) => `<div class="aw-portrait" aria-hidden="true"><div class="aw-portrait-in">${portrait}</div></div>`;

/** A unit's card: hex portrait, «Соединение (Страна)», model · HQ, stars, two columns as in SC. */
export function unitCardHtml(c: CardData, side: "left" | "right", ru: Locale, rules: Rules): string {
  const t = (k: string) => ru[k] ?? k;
  const u = c.unit;
  if (u.fog_contact) {
    // R-MODE-01 (designer, 2026-12-05): «Сила 6 · по данным хода 3» until confirmed again.
    const dated = (value: string) => (u.intel_turn != null ? `${value} · ${fill(t("ui.fog.as_of"), { turn: u.intel_turn })}` : value);
    const tip = u.intel_turn != null ? t("ui.fog.last_observed") : t("ui.fog.current");
    return `<div class="aw-card ${side}">${portraitHtml(c.portrait)}<div class="aw-info">
      <div class="aw-title">${attrText(c.title)} (${attrText(c.nation)})</div>
      <div class="aw-sub">${t("ui.fog.contact")}</div>
      ${statLine(t("ui.col.strength"), u.strength == null ? "?" : dated(String(u.strength)), tip)}
      ${statLine(t("ui.fog.experience"), u.exp == null ? "?" : dated(num(u.exp / 100, 1)), tip)}
    </div></div>`;
  }
  const r = rules;
  const ap = `${num(u.ap_halves / 2, 1)}${c.apMax !== null ? `/${num(c.apMax, 1)}` : ""}`;
  const apTip = fill(t("ui.ap_tip"), { night: r.movement.night_ap_penalty, low: r.supply.low_supply_max, supply: r.movement.low_supply_ap_penalty });
  const entrTip = fill(t("ui.entrench_tip"), { terrain: c.terrainName, max: c.maxEntrench ?? "—", min: r.supply.entrench_min_supply });
  const supplyTipText = u.desertion_risk ? `${supplyTip(u.supply, r, ru)}\n${t("ui.desertion_risk")}` : supplyTip(u.supply, r, ru);
  // R-AIR-03: a SAM shows its umbrella radius instead of strikes (it has none).
  const umbrella = u.sam_radius_hexes;
  const left = [
    umbrella
      ? statLine(t("ui.col.umbrella"), fill(t("ui.umbrella_value"), { n: num(umbrella, 0) }), t("ui.umbrella_tip"))
      : statLine(t("ui.col.strikes"), String(u.strikes_left), t("ui.strikes_tip")),
    statLine(t("ui.col.strength"), String(u.strength), fill(t("ui.strength_tip"), { n: u.strength })),
    statLine(t("ui.col.supply"), u.desertion_risk ? `${u.supply} ⚠` : String(u.supply), supplyTipText),
    statLine("AP", ap, apTip),
  ].join("");
  const right = [
    statLine(t("ui.col.readiness"), `${u.readiness_pct}%`, readinessTip(u, r, ru)),
    statLine(t("ui.col.morale"), `${u.morale_pct}%`, t("ui.morale_tip")),
    statLine(t("ui.col.entrench"), `${u.entrenchment}/${c.maxEntrench ?? "—"}`, entrTip),
    side === "right" ? statLine(t("ui.col.terrain"), c.terrainName.toLowerCase(), t("ui.terrain_tip")) : "",
  ].join("");
  const name = `${c.title} (${c.nation})`;
  return `<div class="aw-card ${side}">
    ${portraitHtml(c.portrait)}
    <div class="aw-info">
      <button type="button" class="aw-about" data-unit="${u.id}" aria-label="${attrText(t("ui.info"))}" title="${attrText(t("ui.info"))}">i</button>
      <div class="aw-title" title="${attrText(c.subtitle ? `${name}\n${c.subtitle}` : name)}">${name}</div>
      ${c.subtitle ? `<div class="aw-sub">${c.subtitle}</div>` : ""}
      ${starsHtml(c.stars, rules, ru)}
      <div class="aw-cols"><div class="aw-col-l">${left}</div><div class="aw-col-r">${right}</div></div>
    </div></div>`;
}

/** SC's big arrow on the left of the red centre, with the attacker's class inside. */
function arrowHtml(cls: string, label: string): string {
  return `<div class="aw-arrow" role="img" aria-label="${attrText(label)}">
    <svg viewBox="0 0 70 100" preserveAspectRatio="none" aria-hidden="true"><path d="M0 22 H34 V0 L70 50 L34 100 V78 H0 Z"></path></svg>
    <span class="aw-arrow-icon">${classIcon(cls, 38, 2.4)}</span></div>`;
}

export interface CenterSide {
  /** The big integer. */
  big: number;
  bigTip: string;
  /** The short line under it («+10% A=5,5»). */
  sub: string;
  subTip: string;
}

/** The red centre: arrow, two big numbers with a divider, short lines, the exact line and the buttons. */
export function centerHtml(o: { cls: string; att: CenterSide; def: CenterSide; small: string; smallTip: string; tip: string; actions: string; kicker?: string; note?: { text: string; tip: string } }, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const col = (s: CenterSide, who: string) =>
    `<div class="aw-col"><div class="aw-big tip" ${tipAttr(s.bigTip)} aria-label="${attrText(`${who}: ${s.big}`)}">${s.big}</div>${s.sub ? `<div class="aw-cap tip" ${tipAttr(s.subTip)}>${s.sub}</div>` : ""}</div>`;
  return `<div class="aw-center" title="${attrText(o.tip)}">${arrowHtml(o.cls, t("ui.attack_dir"))}
    ${o.kicker ? `<div class="aw-kicker">${o.kicker}</div>` : ""}
    <div class="aw-pair">${col(o.att, t("ui.attacker_l"))}<div class="aw-div" aria-hidden="true"></div>${col(o.def, t("ui.defender_l"))}</div>
    ${o.small ? `<div class="aw-lines tip" ${tipAttr(o.smallTip)}>${o.small}</div>` : ""}
    ${o.note ? `<div class="aw-lines aw-note tip" ${tipAttr(o.note.tip)}>${o.note.text}</div>` : ""}
    ${o.actions ? `<div class="aw-actions">${o.actions}</div>` : ""}</div>`;
}

/** R-AIR-02, R-AIR-03: the forecast's centre for a sortie. The SAM umbrella's
 * fire before the strike is its own line (losses and the 10–90% band). */
export function airCenterHtml(att: AirCardData, f: AirForecast, actions: string, ru: Locale, roller = false): string {
  const t = (k: string) => ru[k] ?? k;
  const e = (p: FireParamsView, cap: number) => Math.min(cap, p.n * p.p);
  const line = (head: string, p: FireParamsView) => `${head}: A ${num(p.a, 1)} ${t("ui.versus")} D ${num(p.d, 1)} → p ${num(p.p, 2)}`;
  const group = f.group_duels.reduce((s, d) => s + e(d.a_fire, att.strength), 0);
  const ret = f.return_fire ? e(f.return_fire, att.strength) : 0;
  const umbrella = f.umbrella ?? { fire: [], losses: { expected: 0, low: 0, high: 0 }, ew_penalty: 0, sead: false };
  const sam = umbrella.losses.expected;
  const impact = f.source_impact;
  const sourceLine = impact ? fill(t("ui.air.source_impact"), impact) : null;
  const destruction = roller ? t("ui.aw.air_roller_destroyed") : null;
  const lines = [sourceLine ?? destruction ?? line(t("ui.air.strike"), f.strike)];
  const samLines = umbrella.fire.map((x, k) => `${fill(t("ui.air.sam_shot"), { k: k + 1, n: x.params.n })}: A ${num(x.params.a, 1)} ${t("ui.versus")} D ${num(x.params.d, 1)} → p ${num(x.params.p, 2)}`);
  if (umbrella.fire.length && umbrella.ew_penalty > 0) samLines.push(fill(t("ui.air.ew"), { p: num(umbrella.ew_penalty, 2) }));
  if (umbrella.sead) samLines.push(t("ui.air.sead"));
  lines.push(...samLines);
  for (const d of f.escort_duels) lines.push(`${t("ui.air.escort_duel")}: p ${num(d.a_fire.p, 2)} / ${num(d.b_fire.p, 2)}`);
  for (const d of f.group_duels) lines.push(line(t("ui.air.group_duel"), d.a_fire));
  if (f.return_fire) lines.push(line(t("ui.air.return"), f.return_fire));
  if (!f.interceptors.length) lines.push(t("ui.air.no_interception"));
  const s = f.strike_losses;
  const own = Math.min(att.strength, group + ret + sam);
  const tip = [t("ui.loss_forecast"), ...lines].join("\n");
  const samRange = `${umbrella.losses.low}–${umbrella.losses.high}`;
  return centerHtml(
    {
      cls: att.cls,
      att: { big: lossInt(own), bigTip: `${fill(t("ui.aw.loss_tip"), { e: num(own, 2), range: "—" })}\n${lines.slice(1).join("\n")}`, sub: impact ? t("ui.air.sortie") : `A=${num(f.strike.a, 1)}`, subTip: lines[0]! },
      def: {
        big: impact ? impact.before - impact.after : lossInt(s.expected),
        bigTip: sourceLine ?? destruction ?? `${fill(t("ui.aw.loss_tip"), { e: num(s.expected, 2), range: `${s.low}–${s.high}` })}\n${t("ui.expected_tip")}`,
        sub: impact ? `${impact.before} → ${impact.after}` : `D=${num(f.strike.d, 1)} · p ${num(f.strike.p, 2)}`,
        subTip: lines[0]!,
      },
      small: sourceLine ?? destruction ?? fill(t("ui.aw.exact"), { a: num(own, 1), d: num(s.expected, 1), ar: "—", dr: `${s.low}–${s.high}` }),
      smallTip: sourceLine ?? destruction ?? `${t("ui.expected_tip")}\n${t("ui.range_tip")}`,
      tip,
      actions,
      note: umbrella.fire.length || f.known_sams
        ? { text: fill(t(f.known_sams ? "ui.fog.sam_losses" : "ui.air.sam_losses"), { n: umbrella.fire.length, e: num(sam, 1), range: samRange }), tip: [t("ui.air.sam_losses_tip"), ...samLines].join("\n") }
        : undefined,
    },
    ru,
  );
}

/** The forecast's centre for a ground attack or a bombardment (R-COMBAT-03). */
export function forecastCenterHtml(att: CardData, def: CardData, f: Forecast, ex: Explained, actions: string, ru: Locale, rules: Rules): string {
  const t = (k: string) => ru[k] ?? k;
  const range = (l: { low: number; high: number }) => `${l.low}–${l.high}`;
  const fireHead = fill(t(f.kind === "attack" ? "ui.fire_of" : "ui.bombardment"), { who: att.fireName });
  const fire = f.kind === "attack" ? f.forecast.exchange.vs_defender : ex.params[0]!;
  const input = ex.inputs[0]!;
  const destruction = input.guaranteed_hits === undefined ? null : t("ui.aw.roller_destroyed");
  const fireLine = destruction ?? fireSummary(fireHead, input, fire, def.terrainName, rules, ru, f.kind === "attack" ? ex.modifiers : undefined);
  const fireFull = destruction ?? `${fireLine}\n${fireLines(input, fire, rules, ru, f.kind === "attack" ? ex.modifiers : undefined).join("\n")}`;
  const modA = mainModifier(input, "a", def.terrainName, rules, ru, f.kind === "attack" ? ex.modifiers : undefined);
  const modD = mainModifier(input, "d", def.terrainName, rules, ru);
  const subA = `${modA ? `${pctText(modA.pct)} ` : ""}A=${num(fire.a, 1)}`;
  const subD = `${modD ? `${pctText(modD.pct)} ` : ""}D=${num(fire.d, 1)} · p ${num(fire.p, 2)}`;
  const dl = f.kind === "attack" ? f.forecast.defender_losses : f.defender_losses;
  const al = f.kind === "attack" ? f.forecast.attacker_losses : { expected: 0, low: 0, high: 0 };
  let replyLine = "";
  let replyFull = "";
  if (f.kind === "attack") {
    const ri = ex.inputs[1]!;
    const rp = f.forecast.exchange.vs_attacker;
    replyLine = fireSummary(fill(t("ui.reply_of"), { who: def.fireName }), ri, rp, att.terrainName, rules, ru);
    replyFull = `${replyLine}\n${fireLines(ri, rp, rules, ru).join("\n")}`;
  }
  const lossTip = (l: { expected: number; low: number; high: number }) =>
    `${fill(t("ui.aw.loss_tip"), { e: num(l.expected, 2), range: range(l) })}\n${t("ui.expected_tip")}`;
  const variants = f.kind === "attack" ? variantLines(ex.modifiers, ru) : [];
  const tip = [t("ui.loss_forecast"), fireLine, ...(replyLine ? [replyLine] : []), ...variants].join("\n");
  return centerHtml(
    {
      cls: att.unit.class,
      att: { big: lossInt(al.expected), bigTip: `${lossTip(al)}${replyFull ? `\n\n${replyFull}` : ""}`, sub: subA, subTip: fireFull },
      def: { big: lossInt(dl.expected), bigTip: destruction ?? lossTip(dl), sub: subD, subTip: fireFull },
      small: destruction ?? fill(t("ui.aw.exact"), { a: num(al.expected, 1), d: num(dl.expected, 1), ar: range(al), dr: range(dl) }),
      smallTip: def.unit.fog_contact
        ? def.unit.intel_turn != null
          ? `${t("ui.fog.estimate")} · ${fill(t("ui.fog.as_of"), { turn: def.unit.intel_turn })}`
          : t("ui.fog.estimate")
        : destruction ?? `${t("ui.expected_tip")}\n${t("ui.range_tip")}`,
      tip,
      actions,
    },
    ru,
  );
}

export class AttackWindow {
  private resultTimer: number | undefined;

  constructor(
    private el: HTMLElement,
    private ru: Locale,
    private rules: Rules,
  ) {}

  private t(k: string, fallback = k) {
    return this.ru[k] ?? fallback;
  }

  hide() {
    window.clearTimeout(this.resultTimer);
    this.el.style.display = "none";
    this.el.innerHTML = "";
  }

  /** A unit selected, no target: its card for the idle panel's left cell (play.ts lays out
   * the idle panel — card | minimap | hex under the pointer). */
  unitCardHtml(u: CardData): string {
    window.clearTimeout(this.resultTimer);
    return this.card(u, "left");
  }

  /** Forecast against a target (hover or aim). */
  showTarget(att: CardData, def: CardData, f: Forecast, ex: Explained, actions: string) {
    window.clearTimeout(this.resultTimer);
    this.el.innerHTML = `<div class="aw">${this.card(att, "left")}${forecastCenterHtml(att, def, f, ex, actions, this.ru, this.rules)}${this.card(def, "right")}</div>`;
    this.el.style.display = "block";
  }

  /** The actual losses in the centre for `ms`, then `after()`. */
  showResult(att: CardData | null, def: CardData | null, attackerLoss: number, defenderLoss: number, ms: number, after: () => void) {
    window.clearTimeout(this.resultTimer);
    const side = (n: number): CenterSide => ({ big: n, bigTip: this.t("ui.aw.actual_tip"), sub: "", subTip: "" });
    const center = centerHtml(
      { cls: att?.unit.class ?? "infantry", att: side(attackerLoss), def: side(defenderLoss), small: "", smallTip: "", tip: this.t("ui.result"), actions: "", kicker: this.t("ui.result") },
      this.ru,
    );
    this.el.innerHTML = `<div class="aw">${att ? this.card(att, "left") : "<div></div>"}${center}${def ? this.card(def, "right") : "<div></div>"}</div>`;
    this.el.style.display = "block";
    this.resultTimer = window.setTimeout(after, ms);
  }

  /** R-AIR-01: an aircraft selected, no target. */
  airCardHtml(a: AirCardData): string {
    window.clearTimeout(this.resultTimer);
    return this.airCard(a, "left");
  }

  /** R-AIR-02: forecast of a strike on a unit (`def`) or an airfield. */
  showAirTarget(att: AirCardData, def: CardData | AirfieldCardData, f: AirForecast, actions: string) {
    window.clearTimeout(this.resultTimer);
    const right = "unit" in def ? this.card(def, "right") : this.airfieldCard(def);
    const roller = "unit" in def && def.unit.class === "roller_bridge";
    const forecast = airCenterHtml(att, f, actions, this.ru, roller);
    this.el.innerHTML = `<div class="aw">${this.airCard(att, "left")}${forecast}${right}</div>`;
    this.el.style.display = "block";
  }

  private airCard(c: AirCardData, side: "left" | "right"): string {
    const t = (k: string) => this.t(k);
    const left = [
      statLine(t("ui.col.strength"), String(c.strength), ""),
      statLine(t("ui.air.sortie"), t(c.canSortie ? "ui.air.ready" : "ui.air.used"), ""),
      statLine(t("ui.air.radius"), `${c.radius} ${t("ui.air.hexes")}`, ""),
    ].join("");
    const right = [
      statLine(t("ui.col.readiness"), `${c.readiness}%`, fill(t("ui.air.readiness_tip"), { fatigue: c.fatigue })),
      statLine(t("ui.air.fatigue"), `${c.fatigue}%`, ""),
      statLine(t("ui.air.base"), c.base, ""),
    ].join("");
    return `<div class="aw-card ${side}">
      ${portraitHtml(c.portrait)}
      <div class="aw-info">
        <div class="aw-title">${c.title}</div>
        <div class="aw-sub" title="${attrText(c.subtitle)}">${c.subtitle}</div>
        ${starsHtml(c.stars, this.rules, this.ru)}
        <div class="aw-cols"><div class="aw-col-l">${left}</div><div class="aw-col-r">${right}</div></div>
      </div></div>`;
  }

  private airfieldCard(c: AirfieldCardData): string {
    return `<div class="aw-card right"><div class="aw-info">
      <div class="aw-title">${c.title}</div>
      <div class="aw-sub">${c.subtitle}</div>
      ${c.parked === undefined ? "" : `<div class="aw-cols"><div class="aw-col-l">${statLine(this.t("ui.air.parked"), String(c.parked), "")}</div></div>`}
    </div></div>`;
  }

  private card(c: CardData, side: "left" | "right"): string {
    return unitCardHtml(c, side, this.ru, this.rules);
  }
}
