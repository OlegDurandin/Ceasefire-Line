// Stage 6, step 4: objectives, victory and exits (R-NM-01, R-NM-02, R-MOVE-06).
// Pure functions on the parsed scenario.json (and map.json for nations and
// control): the «Цели» map tool toggles cities, objectives, key hexes, exit
// hexes, neutral hexes and closed borders hex by hex; the «Победа» tab edits
// thresholds, sudden death, VP per enemy step, exits and the markers' numbers.
// editor.ts wires them, every change is one undo step, the core validates.

import { paintControl, type MapDoc, type Off, type ScenarioDoc } from "./model";

export const GOAL_KINDS = ["objective", "city", "key_hex", "exit", "neutral", "border"] as const;
export type GoalKind = (typeof GOAL_KINDS)[number];

type Obj = Record<string, unknown>;
type Doc = ScenarioDoc & Obj;

/** Values of a new marker; the «Победа» tab edits them afterwards. */
export const GOAL_DEFAULTS = { city: { value: 5 }, objective: { nm_value: 5, vp: 10 }, key_hex: { nm_per_turn: 1 }, exit: { vp_per_step: 1 } } as const;

/**
 * Where a missing list goes in scenario.json: after the nearest present key
 * before it in this order, else before `units`, else at the end — so the file
 * reads as the hand-written ones (victory records together).
 */
const ORDER = [
  "sources",
  "cities",
  "objectives",
  "key_hexes",
  "victory",
  "sudden_death",
  "exits",
  "vp_per_enemy_step",
  "supply_vp",
  "scheduled_income",
  "tech_boosts",
  "neutral",
  "nations",
  "closed_borders",
];

/** The list `key` of the scenario, added (empty) at its place when missing. */
export function listOf(scn: Doc, key: string): Obj[] {
  if (Array.isArray(scn[key])) return scn[key] as Obj[];
  const keys = Object.keys(scn);
  const before = ORDER.slice(0, ORDER.indexOf(key)).filter((k) => k in scn);
  const anchor = before.length ? keys.indexOf(before[before.length - 1]!) + 1 : keys.includes("units") ? keys.indexOf("units") : keys.length;
  const entries = Object.entries(scn);
  entries.splice(anchor, 0, [key, []]);
  for (const k of keys) delete scn[k];
  for (const [k, v] of entries) scn[k] = v;
  return scn[key] as Obj[];
}

const at = (h: unknown, [c, r]: Off) => Array.isArray(h) && h[0] === c && h[1] === r;

/** R-MOVE-06: the map's nation in a hex (`nations` rows, `nation_legend`), or null. */
export function nationAt(map: MapDoc, [c, r]: Off): string | null {
  const m = map as MapDoc & { nations?: string[]; nation_legend?: Record<string, string> };
  const ch = m.nations?.[r]?.[c];
  return (ch && m.nation_legend?.[ch]) || null;
}

export interface GoalParams {
  /** Side of a new key hex, exit, closed border. */
  side: number;
  /** Neutral zone id for new neutral hexes. */
  zone: string;
}

export type ToggleResult = "added" | "removed" | "no_nation" | "bad_zone";

/** The «Цели» tool: a click adds the marker of `kind` at `hex`, or removes the one there. */
export function toggleGoal(scn: Doc, map: MapDoc, kind: GoalKind, hex: Off, p: GoalParams): ToggleResult {
  const h: Off = [hex[0], hex[1]];
  const toggleIn = (key: string, make: () => Obj, match: (o: Obj) => boolean = (o) => at(o.hex, h)): ToggleResult => {
    const list = listOf(scn, key);
    const i = list.findIndex(match);
    if (i >= 0) {
      list.splice(i, 1);
      return "removed";
    }
    list.push(make());
    return "added";
  };
  switch (kind) {
    case "city":
      return toggleIn("cities", () => ({ hex: h, ...GOAL_DEFAULTS.city }));
    case "objective":
      return toggleIn("objectives", () => ({ hex: h, ...GOAL_DEFAULTS.objective }));
    case "key_hex":
      return toggleIn("key_hexes", () => ({ hex: h, side: p.side, ...GOAL_DEFAULTS.key_hex }));
    case "exit": {
      const zones = listOf(scn, "exits");
      const z = zones.find((x) => ((x.hexes as Off[] | undefined) ?? []).some((y) => at(y, h)));
      if (z) {
        z.hexes = (z.hexes as Off[]).filter((y) => !at(y, h));
        return "removed";
      }
      const own = zones.find((x) => x.side === p.side);
      if (own) (own.hexes as Off[]).push(h);
      else zones.push({ side: p.side, hexes: [h], ...GOAL_DEFAULTS.exit, open: false });
      return "added";
    }
    case "neutral": {
      const z = ((scn.neutral as Obj[] | undefined) ?? []).find((x) => ((x.hexes as Off[] | undefined) ?? []).some((y) => at(y, h)));
      if (z) {
        z.hexes = (z.hexes as Off[]).filter((y) => !at(y, h));
        return "removed";
      }
      const id = p.zone.trim();
      if (!/^[a-z0-9_]{1,32}$/.test(id)) return "bad_zone";
      const zones = listOf(scn, "neutral");
      const own = zones.find((x) => x.id === id);
      if (own) (own.hexes as Off[]).push(h);
      else zones.push({ id, hexes: [h] });
      // Neutral territory belongs to nobody (the core reports control there).
      paintControl(map, h, null);
      return "added";
    }
    case "border": {
      const nation = nationAt(map, h);
      if (!nation) return "no_nation";
      return toggleIn("closed_borders", () => ({ side: p.side, nation, open: false }), (o) => o.side === p.side && o.nation === nation);
    }
  }
}

/** What the overlay and the cursor line show: the markers of a hex. */
export interface HexGoals {
  city?: number;
  objective?: { vp: number; nm_value: number };
  key_hex?: number;
  exit?: number;
  neutral?: string;
}

export function goalsAt(scn: Doc, hex: Off): HexGoals {
  const g: HexGoals = {};
  const list = (k: string) => (Array.isArray(scn[k]) ? (scn[k] as Obj[]) : []);
  const city = list("cities").find((o) => at(o.hex, hex));
  if (city) g.city = Number(city.value);
  const obj = list("objectives").find((o) => at(o.hex, hex));
  if (obj) g.objective = { vp: Number(obj.vp), nm_value: Number(obj.nm_value) };
  const key = list("key_hexes").find((o) => at(o.hex, hex));
  if (key) g.key_hex = Number(key.side);
  const exit = list("exits").find((o) => ((o.hexes as Off[] | undefined) ?? []).some((y) => at(y, hex)));
  if (exit) g.exit = Number(exit.side);
  const zone = list("neutral").find((o) => ((o.hexes as Off[] | undefined) ?? []).some((y) => at(y, hex)));
  if (zone) g.neutral = String(zone.id);
  return g;
}

/** Every hex with a marker (the overlay). */
export function goalHexes(scn: Doc): Off[] {
  const seen = new Map<string, Off>();
  const add = (h: unknown) => {
    if (Array.isArray(h) && h.length === 2) seen.set(`${h[0]},${h[1]}`, [Number(h[0]), Number(h[1])]);
  };
  for (const k of ["cities", "objectives", "key_hexes"]) for (const o of (scn[k] as Obj[] | undefined) ?? []) add(o.hex);
  for (const k of ["exits", "neutral"]) for (const o of (scn[k] as Obj[] | undefined) ?? []) for (const h of (o.hexes as Off[] | undefined) ?? []) add(h);
  return [...seen.values()];
}

/** R-NM-02: a side's threshold; a missing record is made with both values, an emptied field removes the record. */
export function setThreshold(scn: Doc, side: number, field: "decisive" | "victory", value: number | undefined) {
  const list = listOf(scn, "victory");
  const i = list.findIndex((v) => v.side === side);
  if (value === undefined) {
    if (i >= 0) list.splice(i, 1);
    return;
  }
  if (i >= 0) list[i]![field] = value;
  else list.push({ side, decisive: value, victory: value });
}

export type SuddenDeath = "rules" | "never" | number;

/** R-NM-02: a side's sudden-death threshold — as in the rules (no record), never (`null`), or a number. */
export function suddenDeathOf(scn: Doc, side: number): SuddenDeath {
  const e = ((scn.sudden_death as Obj[] | undefined) ?? []).find((x) => x.side === side);
  if (!e) return "rules";
  return e.threshold === null || e.threshold === undefined ? "never" : Number(e.threshold);
}

export function setSuddenDeath(scn: Doc, side: number, v: SuddenDeath) {
  const list = listOf(scn, "sudden_death");
  const i = list.findIndex((x) => x.side === side);
  if (v === "rules") {
    if (i >= 0) list.splice(i, 1);
    return;
  }
  const threshold = v === "never" ? null : v;
  if (i >= 0) list[i]!.threshold = threshold;
  else list.push({ side, threshold });
}

/** R-NM-02: VP per enemy step — `vp` empty removes the side's record; `per_steps` 1 or empty is left out. */
export function setStepVp(scn: Doc, side: number, field: "vp" | "per_steps", value: number | undefined) {
  const list = listOf(scn, "vp_per_enemy_step");
  const i = list.findIndex((x) => x.side === side);
  if (field === "vp") {
    if (value === undefined) {
      if (i >= 0) list.splice(i, 1);
    } else if (i >= 0) list[i]!.vp = value;
    else list.push({ side, vp: value });
    return;
  }
  if (i < 0) return;
  if (value === undefined || value === 1) delete list[i]!.per_steps;
  else list[i]!.per_steps = value;
}

/** The lists of records the «Победа» tab edits field by field. */
export const RECORD_LISTS = ["objectives", "cities", "key_hexes", "exits", "neutral", "closed_borders"] as const;
export type RecordList = (typeof RECORD_LISTS)[number];

/** A field of a record (`undefined` removes an optional one: objective income). */
export function setRecordField(scn: Doc, list: RecordList, i: number, field: string, value: unknown) {
  const r = ((scn[list] as Obj[] | undefined) ?? [])[i];
  if (!r) return;
  if (value === undefined) delete r[field];
  else r[field] = value;
}

export function removeRecord(scn: Doc, list: RecordList, i: number) {
  const l = scn[list] as Obj[] | undefined;
  if (l && i >= 0 && i < l.length) l.splice(i, 1);
}

const esc = (s: unknown) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

/** The «Победа» tab. Inputs carry what they change: `data-vic`, `data-sd`, `data-svp`, `data-rec`, `data-del`. */
export function victoryHtml(scn: Doc, ru: Record<string, string>, id: string, hint: string): string {
  const t = (k: string) => ru[k] ?? k;
  const sideName = (side: unknown) => {
    const s = scn.sides.find((x) => x.id === side);
    return s ? (ru[`side.${s.key}`] ?? s.key) : `? ${String(side)}`;
  };
  const opt = (v: string | number, label: string, sel: boolean) => `<option value="${esc(v)}"${sel ? " selected" : ""}>${esc(label)}</option>`;
  const num = (attr: string, v: unknown, min?: number, max?: number) =>
    `<input type="number" ${attr}${min !== undefined ? ` min="${min}"` : ""}${max !== undefined ? ` max="${max}"` : ""} value="${esc(v ?? "")}">`;
  const list = (k: string) => (Array.isArray(scn[k]) ? (scn[k] as Obj[]) : []);
  const hexLabel = (h: unknown) => {
    const [c, r] = Array.isArray(h) ? (h as number[]) : [];
    const name = ru[`place.${id}.${c}_${r}`];
    return `<button type="button" class="ev-hex" data-show="${c},${r}">[${c}, ${r}]</button>${name ? ` ${esc(name)}` : ""}`;
  };
  const del = (k: string, i: number) => `<button type="button" data-del="${k}:${i}" title="${esc(t("editor.delete"))}">×</button>`;
  const victory = list("victory");
  const steps = list("vp_per_enemy_step");
  const thresholds = scn.sides
    .map((s) => {
      const v = victory.find((x) => x.side === s.id);
      return `<tr><td>${esc(sideName(s.id))}</td><td>${num(`data-vic="${s.id}:victory"`, v?.victory)}</td><td>${num(`data-vic="${s.id}:decisive"`, v?.decisive)}</td></tr>`;
    })
    .join("");
  const sudden = scn.sides
    .map((s) => {
      const sd = suddenDeathOf(scn, s.id);
      return `<tr><td>${esc(sideName(s.id))}</td><td><select data-sd="${s.id}">${opt("rules", t("editor.vic.sd_rules"), sd === "rules")}${opt("never", t("editor.vic.sd_never"), sd === "never")}${opt("value", t("editor.vic.sd_value"), typeof sd === "number")}</select>
        ${typeof sd === "number" ? num(`data-sd-num="${s.id}"`, sd, 0, 100) : ""}</td></tr>`;
    })
    .join("");
  const stepRows = scn.sides
    .map((s) => {
      const e = steps.find((x) => x.side === s.id);
      return `<tr><td>${esc(sideName(s.id))}</td><td>${num(`data-svp="${s.id}:vp"`, e?.vp)}</td><td>${e ? num(`data-svp="${s.id}:per_steps"`, e.per_steps ?? 1, 1) : ""}</td></tr>`;
    })
    .join("");
  const rows = (k: string, head: string[], cells: (o: Obj, i: number) => string[]) => {
    const l = list(k);
    if (!l.length) return `<p class="muted">${esc(t("editor.vic.none"))}</p>`;
    return `<table class="ev-table"><tr>${head.map((h) => `<th>${esc(t(h))}</th>`).join("")}<th></th></tr>${l
      .map((o, i) => `<tr data-list="${k}" data-i="${i}">${cells(o, i)
        .map((c) => `<td>${c}</td>`)
        .join("")}<td>${del(k, i)}</td></tr>`)
      .join("")}</table>`;
  };
  const rec = (k: string, i: number, f: string, v: unknown, min?: number, max?: number) => num(`data-rec="${k}:${i}:${f}"`, v, min, max);
  const sideSel = (k: string, i: number, side: unknown) =>
    `<select data-rec-side="${k}:${i}">${scn.sides.map((s) => opt(s.id, sideName(s.id), s.id === side)).join("")}</select>`;
  const check = (k: string, i: number, f: string, on: unknown) => `<input type="checkbox" data-rec-bool="${k}:${i}:${f}"${on ? " checked" : ""}>`;
  const sub = (k: string) => `<div class="es-sub">${esc(t(k))}</div>`;
  return `<p class="muted">${esc(t("editor.vic.help"))}</p>
    ${sub("editor.vic.thresholds")}
    <table class="ev-table"><tr><th></th><th>${esc(t("editor.vic.victory"))}</th><th>${esc(t("editor.vic.decisive"))}</th></tr>${thresholds}</table>
    <div id="ev-hint-box">${hint}</div>
    ${sub("editor.vic.sudden_death")}<table class="ev-table">${sudden}</table>
    ${sub("editor.vic.step_vp")}
    <table class="ev-table"><tr><th></th><th>${esc(t("editor.vic.vp"))}</th><th>${esc(t("editor.vic.per_steps"))}</th></tr>${stepRows}</table>
    ${sub("editor.vic.objectives")}
    ${rows("objectives", ["editor.vic.hex", "editor.vic.vp", "editor.vic.nm_value", "editor.vic.income"], (o, i) => [hexLabel(o.hex), rec("objectives", i, "vp", o.vp), rec("objectives", i, "nm_value", o.nm_value, 0, 100), rec("objectives", i, "income", o.income, 0)])}
    ${sub("editor.vic.cities")}
    ${rows("cities", ["editor.vic.hex", "editor.vic.city_value"], (o, i) => [hexLabel(o.hex), rec("cities", i, "value", o.value, 0)])}
    ${sub("editor.vic.key_hexes")}
    ${rows("key_hexes", ["editor.vic.hex", "editor.vic.side", "editor.vic.nm_per_turn"], (o, i) => [hexLabel(o.hex), sideSel("key_hexes", i, o.side), rec("key_hexes", i, "nm_per_turn", o.nm_per_turn, 0, 100)])}
    ${sub("editor.vic.exits")}
    ${rows("exits", ["editor.vic.side", "editor.vic.hexes", "editor.vic.vp_per_step", "editor.vic.open"], (o, i) => [sideSel("exits", i, o.side), String(((o.hexes as unknown[] | undefined) ?? []).length), rec("exits", i, "vp_per_step", o.vp_per_step), check("exits", i, "open", o.open)])}
    ${sub("editor.vic.neutral")}
    ${rows("neutral", ["editor.vic.zone", "editor.vic.hexes"], (o) => [esc(o.id), String(((o.hexes as unknown[] | undefined) ?? []).length)])}
    ${sub("editor.vic.closed_borders")}
    ${rows("closed_borders", ["editor.vic.side", "editor.vic.nation", "editor.vic.open"], (o, i) => [sideSel("closed_borders", i, o.side), esc(ru[`nation.${String(o.nation)}`] ?? o.nation), check("closed_borders", i, "open", o.open)])}`;
}
