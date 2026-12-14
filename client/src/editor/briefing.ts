// Stage 6, step 6 «Брифинг и тексты»: the scenario's own texts
// (`locale/ru.json`, `en.json`, designer 2026-12-07) and its briefing.json
// (R-UI-07) as the editor changes them. Pure functions: editor.ts wires the
// inputs, the WASM names check (crate ceasefire-package, the same as
// `sim check-data`) is handed in.

import { PLACEHOLDERS } from "./new-scenario";
import type { ScenarioDoc } from "./model";

export type Texts = Record<string, string>;
/** The scenario's own texts by language, as in its `locale/<lang>.json`. */
export interface OwnTexts {
  ru: Texts;
  en: Texts;
}
export const LANGS = ["ru", "en"] as const;
export type TextLang = (typeof LANGS)[number];

/** briefing.json fields that hold one text key each (R-UI-07). */
export const BRIEFING_FIELDS = ["title", "dates", "essay", "question"] as const;
export type BriefingField = (typeof BRIEFING_FIELDS)[number];
/** One-line texts (an input, not a text area). */
export const SHORT_FIELDS: readonly string[] = ["title", "dates"];

type Hex = [number, number];
type Obj = Record<string, unknown>;

/** Empty own texts for a scenario that has none yet. */
export const noTexts = (): OwnTexts => ({ ru: {}, en: {} });

/**
 * Sets the text of `key` in `lang`. A new key goes into both languages (the
 * texts check wants the same keys in each): the other one starts with the
 * same text, for the author to translate.
 */
export function setText(texts: OwnTexts, key: string, lang: TextLang, value: string) {
  texts[lang][key] = value;
  for (const other of LANGS) if (!(key in texts[other])) texts[other][key] = value;
}

/** Removes `key` from both languages. */
export function removeText(texts: OwnTexts, key: string) {
  for (const l of LANGS) delete texts[l][key];
}

/** The key's text in `lang`: own first, then the common texts; undefined — no text. */
export function textOf(common: Texts, texts: OwnTexts | undefined, key: string, lang: TextLang): string | undefined {
  return texts?.[lang][key] ?? (lang === "ru" ? common[key] : undefined);
}

/** A key of the common texts (data/locale): the editor shows it, it does not change it. */
export const isCommon = (common: Texts, texts: OwnTexts | undefined, key: string) => key in common && !(texts && key in texts.ru);

/** The briefing's text keys in the window's order: title, dates, essay, question, then each side's role. */
export function briefingKeys(briefing: Obj | undefined, scn: ScenarioDoc): { field: string; key: string | null; side?: string }[] {
  if (!briefing) return [];
  const roles = (briefing.roles ?? {}) as Record<string, unknown>;
  return [
    ...BRIEFING_FIELDS.map((f) => ({ field: f, key: typeof briefing[f] === "string" && briefing[f] ? (briefing[f] as string) : null })),
    ...scn.sides.map((s) => ({ field: "role", side: s.key, key: typeof roles[s.key] === "string" ? (roles[s.key] as string) : null })),
  ];
}

/** The key a briefing field gets when it has none: `briefing.<id>.<field>` (roles: `briefing.<id>.role.<side>`). */
export const briefingKey = (id: string, field: string, side?: string) => (side ? `briefing.${id}.role.${side}` : `briefing.${id}.${field}`);

/**
 * Gives a briefing field (or a side's role) its own key with a text: the
 * key `briefing.<id>.…` when the field had none.
 */
export function addBriefingText(briefing: Obj, texts: OwnTexts, id: string, field: string, value: string, side?: string): string {
  const key = briefingKey(id, field, side);
  if (side) briefing.roles = { ...((briefing.roles ?? {}) as Obj), [side]: key };
  else briefing[field] = key;
  setText(texts, key, "ru", value);
  return key;
}

/** briefing.json `sources`: one per non-empty line. */
export function setSources(briefing: Obj, lines: string) {
  briefing.sources = lines
    .split("\n")
    .map((s) => s.trim())
    .filter(Boolean);
}

/** The text of a new scenario's briefing that the author has not rewritten yet (stage 6 step 3 placeholders). */
export function isPlaceholder(text: string | undefined): boolean {
  if (!text) return false;
  return Object.values(PLACEHOLDERS).some((p) => p.ru === text || p.en === text);
}

/** `place.<id>.<c>_<r>`: the name of a hex on the map, in victory lines and windows. */
export const placeKey = (id: string, hex: Hex) => `place.${id}.${hex[0]}_${hex[1]}`;
const PLACE = /^place\.([a-z0-9_]+)\.(\d+)_(\d+)$/;

export interface Place {
  hex: Hex;
  /** What the hex is: cities, sources, objectives, key_hexes, exits, supply_vp; none — only its name. */
  roles: string[];
}

/**
 * The hexes that want a name (R-UI-02, R-NM-02): cities, supply sources,
 * objectives, key hexes, supply corridors, plus every hex the scenario's
 * texts already name — in map order (row, then column).
 */
export function places(scn: ScenarioDoc, texts: OwnTexts | undefined, id: string): Place[] {
  const out = new Map<string, Place>();
  const add = (hex: unknown, role?: string) => {
    if (!Array.isArray(hex) || hex.length !== 2) return;
    const h: Hex = [Number(hex[0]), Number(hex[1])];
    const k = `${h[0]},${h[1]}`;
    const p = out.get(k) ?? { hex: h, roles: [] };
    if (role && !p.roles.includes(role)) p.roles.push(role);
    out.set(k, p);
  };
  const s = scn as unknown as Record<string, unknown>;
  for (const list of ["cities", "sources", "objectives", "key_hexes", "supply_vp"]) for (const o of (s[list] as Obj[] | undefined) ?? []) add(o.hex, list);
  for (const key of Object.keys(texts?.ru ?? {})) {
    const m = PLACE.exec(key);
    if (m && m[1] === id) add([Number(m[2]), Number(m[3])]);
  }
  return [...out.values()].sort((a, b) => a.hex[1] - b.hex[1] || a.hex[0] - b.hex[0]);
}

/** A place's name in `lang`; both names empty — the key goes. */
export function setPlaceName(texts: OwnTexts, id: string, hex: Hex, lang: TextLang, value: string) {
  const key = placeKey(id, hex);
  const v = value.trim();
  if (v) return setText(texts, key, lang, v);
  if (!(key in texts.ru)) return;
  texts[lang][key] = "";
  if (LANGS.every((l) => !texts[l][key])) removeText(texts, key);
}

/** crates/package `key_like`: dotted segments of `a–z A–Z 0–9 _`, the first a namespace of the known keys. */
function keyLike(s: string, namespaces: Set<string>): boolean {
  const parts = s.split(".");
  return parts.length > 1 && namespaces.has(parts[0]!) && parts.slice(1).every((p) => /^[A-Za-z0-9_]+$/.test(p));
}

function collect(v: unknown, namespaces: Set<string>, out: Set<string>) {
  if (typeof v === "string") {
    if (keyLike(v, namespaces)) out.add(v);
  } else if (Array.isArray(v)) v.forEach((x) => collect(x, namespaces, out));
  else if (v && typeof v === "object") Object.values(v).forEach((x) => collect(x, namespaces, out));
}

/**
 * The keys the scenario's files name (as `check_texts` finds them: strings
 * shaped like a key of a known namespace, and `side.<key>` of each side).
 */
export function namedKeys(docs: unknown[], scn: ScenarioDoc, common: Texts, texts: OwnTexts | undefined): Set<string> {
  const namespaces = new Set([...Object.keys(common), ...Object.keys(texts?.ru ?? {})].map((k) => k.split(".")[0]!));
  const out = new Set<string>();
  for (const d of docs) collect(d, namespaces, out);
  for (const s of scn.sides) out.add(`side.${s.key}`);
  return out;
}

/** The keys the «Тексты» tab lists: the scenario's own, then every named key without a text anywhere. */
export function textRows(named: Set<string>, common: Texts, texts: OwnTexts | undefined): { key: string; missing: boolean }[] {
  const own = Object.keys(texts?.ru ?? {});
  const missing = [...named].filter((k) => !(k in common) && !own.includes(k)).sort();
  return [...missing.map((key) => ({ key, missing: true })), ...own.map((key) => ({ key, missing: false }))];
}

export interface NameHit {
  key: string;
  name: string;
}
/** The WASM check: forbidden real names in one language's texts (JSON object) — `data/names_check.json`. */
export type NamesCheck = (lang: TextLang, texts: string) => NameHit[];

/** Forbidden names in the scenario's own texts, by key: «ru: Даян». */
export function nameProblems(texts: OwnTexts | undefined, check: NamesCheck | undefined): Map<string, string[]> {
  const out = new Map<string, string[]>();
  if (!texts || !check) return out;
  for (const lang of LANGS) {
    for (const h of check(lang, JSON.stringify(texts[lang]))) out.set(h.key, [...(out.get(h.key) ?? []), `${lang}: ${h.name}`]);
  }
  return out;
}
