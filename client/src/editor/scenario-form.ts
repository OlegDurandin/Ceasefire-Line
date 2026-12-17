// Stage 6, step 3: the scenario's properties and sides as forms
// («Свойства», «Стороны»). Pure functions on the parsed scenario.json (and
// briefing.json, whose roles follow a side's key) plus the forms' markup;
// editor.ts wires them, every change is one undo step and the core
// validates the result (R-SCALE-01: the fields are the ones it reads).

import { flagSvg, parseFlag, plainFlag, type FlagBook, type Stripe } from "../render/flag";
import type { ScenarioDoc } from "./model";

type Locale = Record<string, string>;

/** A property of scenario.json: its path, its input, its bounds. */
export interface PropertyField {
  path: string[];
  kind: "int" | "num" | "date";
  min?: number;
  max?: number;
  /** Empty means «as in rules.json» (the field is left out). */
  optional?: boolean;
  /** The hint next to an optional field (locale key; default `editor.scn.default`). */
  hint?: string;
}

/** R-SCALE-01, R-TURN-02: the properties form — dates, turns, hex, supply, turn length, ranges, seed, the package revision. */
export const PROPERTY_FIELDS: PropertyField[] = [
  { path: ["start_date"], kind: "date", optional: true },
  { path: ["start_turn"], kind: "int", min: 1 },
  { path: ["last_turn"], kind: "int", min: 1, optional: true },
  { path: ["hex_km"], kind: "num", min: 0.1 },
  { path: ["supply_decay_ap"], kind: "num", min: 0.1, optional: true },
  { path: ["time", "turn_hours"], kind: "int", min: 1, max: 24, optional: true },
  { path: ["time", "first_turn_hour"], kind: "int", min: 0, max: 23, optional: true },
  { path: ["time", "night_start_hour"], kind: "int", min: 0, max: 23, optional: true },
  { path: ["time", "night_end_hour"], kind: "int", min: 0, max: 23, optional: true },
  { path: ["ranges", "hq_bonus_radius_km"], kind: "num", min: 0, optional: true },
  { path: ["ranges", "attach_radius_km"], kind: "num", min: 0, optional: true },
  { path: ["ranges", "intercept_radius_km"], kind: "num", min: 0, optional: true },
  { path: ["ranges", "recon_depth_km"], kind: "num", min: 0, optional: true },
  { path: ["seed"], kind: "int", min: 0 },
  // Designer 2026-12-17: the package revision (manifest `package_version`, crates/package `scenario_revision`); empty — 1.
  { path: ["package_version"], kind: "int", min: 1, optional: true, hint: "editor.scn.package_version_default" },
];

/** R-TECH-01: the technology branches (tech.json), levels 1–3; a missing branch is level 1. */
export const TECH_BRANCHES = ["armor", "antitank", "air_defense", "aviation", "ew"] as const;
export const TECH_LEVELS = [1, 2, 3] as const;

/** A side's numeric fields on the «Стороны» tab: field, bounds, default when absent. */
export const SIDE_NUMBERS: { field: string; kind: "int" | "num"; min: number; max?: number; fallback?: number }[] = [
  { field: "national_morale_pct", kind: "int", min: 0, max: 100 },
  { field: "mpp", kind: "int", min: 0, fallback: 0 },
  { field: "base_income", kind: "int", min: 0, fallback: 0 },
  { field: "loss_sensitivity", kind: "int", min: 0, max: 255, fallback: 1 },
  { field: "difficulty_scale_easy", kind: "num", min: 0, max: 4, fallback: 1 },
];

const DATE = /^\d{4}-\d{2}-\d{2}$/;

/** The value a form input means for `field`, or an error: `undefined` — leave the field out. */
export function parseField(raw: string, f: { kind: "int" | "num" | "date"; min?: number; max?: number; optional?: boolean }): { ok: true; value: unknown } | { ok: false } {
  const v = raw.trim();
  if (v === "") return f.optional ? { ok: true, value: undefined } : { ok: false };
  if (f.kind === "date") return DATE.test(v) ? { ok: true, value: v } : { ok: false };
  const n = Number(v);
  if (!Number.isFinite(n) || (f.kind === "int" && !Number.isInteger(n))) return { ok: false };
  if ((f.min !== undefined && n < f.min) || (f.max !== undefined && n > f.max)) return { ok: false };
  return { ok: true, value: n };
}

type Obj = Record<string, unknown>;

/** Reads a nested field of scenario.json. */
export function getPath(doc: Obj, path: string[]): unknown {
  let at: unknown = doc;
  for (const k of path) at = at && typeof at === "object" ? (at as Obj)[k] : undefined;
  return at;
}

/** Sets a nested field (`undefined` removes it; an emptied `time` or `ranges` goes too). */
export function setPath(doc: Obj, path: string[], value: unknown) {
  const parents: Obj[] = [doc];
  let at = doc;
  for (const k of path.slice(0, -1)) {
    if (!at[k] || typeof at[k] !== "object") {
      if (value === undefined) return;
      at[k] = {};
    }
    at = at[k] as Obj;
    parents.push(at);
  }
  const last = path[path.length - 1]!;
  if (value === undefined) delete at[last];
  else at[last] = value;
  for (let i = path.length - 1; i > 0; i--) {
    if (Object.keys(parents[i]!).length) break;
    delete parents[i - 1]![path[i - 1]!];
  }
}

/** A side's field (`undefined` removes it). */
export function setSideField(scn: ScenarioDoc, side: number, field: string, value: unknown) {
  const s = scn.sides[side];
  if (!s) return;
  if (value === undefined) delete s[field];
  else s[field] = value;
}

/** R-TECH-01: a side's level in a branch; level 1 is the default and is left out of the file. */
export function setTech(scn: ScenarioDoc, side: number, branch: string, level: number) {
  const s = scn.sides[side];
  if (!s) return;
  const tech = { ...((s.tech as Record<string, number> | undefined) ?? {}) };
  if (level === 1) delete tech[branch];
  else tech[branch] = level;
  s.tech = tech;
}

/** R-TURN-02: a class fights at night without penalties, or not. */
export function setNightCombat(scn: ScenarioDoc, side: number, cls: string, on: boolean) {
  const s = scn.sides[side];
  if (!s) return;
  const list = new Set((s.night_combat as string[] | undefined) ?? []);
  if (on) list.add(cls);
  else list.delete(cls);
  if (list.size) s.night_combat = [...list].sort();
  else delete s.night_combat;
}

/**
 * A side's new key: the side and its role in briefing.json (`roles` is by
 * side key) follow it. False if another side has the key.
 */
export function renameSide(scn: ScenarioDoc, briefing: Obj | null, side: number, key: string): boolean {
  const s = scn.sides[side];
  if (!s || scn.sides.some((x, i) => i !== side && x.key === key)) return false;
  const old = s.key;
  s.key = key;
  const roles = briefing?.roles as Record<string, string> | undefined;
  if (roles && old in roles && !(key in roles)) {
    // Keep the order of the roles: rebuild the object with the key replaced.
    briefing!.roles = Object.fromEntries(Object.entries(roles).map(([k, v]) => [k === old ? key : k, v]));
  }
  return true;
}

/** The flag being edited: stripes top to bottom (or left to right), the emblem kept as it was. */
export interface FlagEdit {
  stripes: Stripe[];
  vertical: boolean;
  emblem: unknown;
}

/** A side's flag as stripes to edit; a side without one starts from its colour. */
export function flagEdit(flag: unknown, color: string, book: FlagBook = {}): FlagEdit {
  const raw = typeof flag === "string" ? book[flag] : flag;
  const spec = parseFlag(raw, book) ?? plainFlag(color);
  const emblem = raw && typeof raw === "object" && !Array.isArray(raw) ? (raw as Obj).emblem : undefined;
  // Shares as written (two decimals), not normalised to 1.
  return { stripes: spec.stripes.map(([c, k]) => [c, Math.round(k * 100) / 100]), vertical: spec.vertical, emblem };
}

/** R-UI-03: the flag as scenario.json writes it — the stripe list, or an object when vertical or with an emblem. */
export function flagValue(f: FlagEdit): unknown {
  if (!f.vertical && f.emblem === undefined) return f.stripes;
  return { stripes: f.stripes, ...(f.vertical ? { vertical: true } : {}), ...(f.emblem !== undefined ? { emblem: f.emblem } : {}) };
}

const esc = (s: unknown) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

/** The «Свойства» tab: one input per field (`data-path`), empty optional fields mean the rules' defaults. */
export function propertiesHtml(scn: ScenarioDoc, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const rows = PROPERTY_FIELDS.map((f) => {
    const id = `es-${f.path.join("-")}`;
    const v = getPath(scn, f.path);
    const type = f.kind === "date" ? "date" : "number";
    const step = f.kind === "num" ? ' step="any"' : "";
    const bounds = `${f.min !== undefined ? ` min="${f.min}"` : ""}${f.max !== undefined ? ` max="${f.max}"` : ""}`;
    const hint = f.optional ? `<span class="muted"> ${esc(t(f.hint ?? "editor.scn.default"))}</span>` : "";
    return `<tr><td><label for="${id}">${esc(t(`editor.scn.${f.path.join(".")}`))}</label></td><td><input type="${type}" id="${id}" data-path="${f.path.join(".")}"${step}${bounds} value="${esc(v ?? "")}">${hint}</td></tr>`;
  });
  return `<table>${rows.join("")}</table>`;
}

/** What the «Стороны» tab offers. */
export interface SideOptions {
  /** Side keys with a common text (`side.<key>`). */
  keys: string[];
  /** Unit classes (night combat). */
  classes: string[];
  flagBook: FlagBook;
}

/** The «Стороны» tab: per side its key, colour, facing, flag with a preview, numbers, technology by branch, night combat. */
export function sidesHtml(scn: ScenarioDoc, ru: Locale, o: SideOptions): string {
  const t = (k: string) => ru[k] ?? k;
  const opt = (v: string | number, label: string, sel: boolean) => `<option value="${esc(v)}"${sel ? " selected" : ""}>${esc(label)}</option>`;
  const keyList = `<datalist id="es-side-keys">${o.keys.map((k) => `<option value="${esc(k)}">${esc(t(`side.${k}`))}</option>`).join("")}</datalist>`;
  const sides = scn.sides.map((s, i) => {
    const color = typeof s.color === "string" ? s.color : "#8a8478";
    const flag = flagEdit(s.flag, color, o.flagBook);
    const preview = flagSvg(parseFlag(flagValue(flag), o.flagBook) ?? plainFlag(color), 60, 40);
    const stripes = flag.stripes
      .map(
        ([c, k], j) =>
          `<div class="es-stripe"><input type="color" data-stripe="${j}" data-part="color" value="${esc(c)}" aria-label="${esc(t("editor.side.stripe_color"))}"><input type="number" data-stripe="${j}" data-part="share" min="0.01" step="0.01" value="${k}" aria-label="${esc(t("editor.side.stripe_share"))}"><button type="button" data-stripe-del="${j}"${flag.stripes.length < 2 ? " disabled" : ""}>−</button></div>`,
      )
      .join("");
    const tech = (s.tech as Record<string, number> | undefined) ?? {};
    const techRows = TECH_BRANCHES.map(
      (b) => `<tr><td>${esc(t(`tech.${b}`))}</td><td><select data-tech="${b}">${TECH_LEVELS.map((l) => opt(l, String(l), (tech[b] ?? 1) === l)).join("")}</select></td></tr>`,
    ).join("");
    const nums = SIDE_NUMBERS.map((f) => {
      const v = s[f.field] ?? f.fallback ?? "";
      const step = f.kind === "num" ? ' step="any"' : "";
      return `<tr><td>${esc(t(`editor.side.${f.field}`))}</td><td><input type="number" data-num="${f.field}"${step} min="${f.min}"${f.max !== undefined ? ` max="${f.max}"` : ""} value="${esc(v)}"></td></tr>`;
    }).join("");
    const night = new Set((s.night_combat as string[] | undefined) ?? []);
    const nightBoxes = o.classes.map((c) => `<label class="es-check"><input type="checkbox" data-night="${esc(c)}"${night.has(c) ? " checked" : ""}> ${esc(t(`unit.${c}`))}</label>`).join("");
    const named = ru[`side.${s.key}`];
    return `<fieldset class="es-side" data-side="${i}">
      <legend>${esc(t("editor.side.title").replace("{n}", String(s.id)))} — ${esc(named ?? s.key)}</legend>
      <table>
        <tr><td>${esc(t("editor.side.key"))}</td><td><input type="text" data-key list="es-side-keys" value="${esc(s.key)}"><div class="ep-resolved ${named ? "muted" : "bad"}">${esc(named ?? t("editor.no_text"))}</div></td></tr>
        <tr><td>${esc(t("editor.side.color"))}</td><td><input type="color" data-color value="${esc(color)}"></td></tr>
        <tr><td>${esc(t("editor.side.facing"))}</td><td><select data-facing>${opt("left", t("editor.side.facing_left"), s.facing !== "right")}${opt("right", t("editor.side.facing_right"), s.facing === "right")}</select></td></tr>
        <tr><td>${esc(t("editor.side.flag"))}</td><td><div class="es-flag" data-preview>${preview}</div>${stripes}
          <button type="button" data-stripe-add>${esc(t("editor.side.stripe_add"))}</button>
          <label class="es-check"><input type="checkbox" data-vertical${flag.vertical ? " checked" : ""}> ${esc(t("editor.side.vertical"))}</label></td></tr>
        ${nums}
      </table>
      <div class="es-sub">${esc(t("editor.side.tech"))}</div><table>${techRows}</table>
      <div class="es-sub">${esc(t("editor.side.night_combat"))}</div><div class="es-checks">${nightBoxes}</div>
    </fieldset>`;
  });
  return keyList + sides.join("");
}
