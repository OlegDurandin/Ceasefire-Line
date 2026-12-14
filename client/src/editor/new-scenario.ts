// Stage 6, step 3: «Новый сценарий» — a scenario folder made from a mapgen
// map folder (map + hillshade + tiles + license) or as a copy of an existing
// scenario under a new id. Pure functions on file contents: the dev server
// (client/save-path.ts) reads and writes the folders, the editor only sends
// the request. The core checks the result when the editor opens it.

/** crates/package `check_id`: `a–z 0–9 _`. */
export const SCENARIO_ID = /^[a-z0-9_]{1,64}$/;
const DATE = /^\d{4}-\d{2}-\d{2}$/;

/** What «Новый сценарий» asks for. */
export interface NewScenarioSpec {
  id: string;
  /** The scenario's name (`scenario.<id>.name`); English falls back to Russian. */
  name: { ru: string; en?: string };
  from: { kind: "map"; dir: string } | { kind: "copy"; scenario: string };
  /** A new scenario from a map: the first turn's date ("YYYY-MM-DD"). */
  startDate?: string;
  /** A new scenario from a map: the two sides' keys (`side.<key>` texts). */
  sides?: [string, string];
}

/** Side fields a new scenario takes from an existing side of the same key (colour, flag, facing). */
export interface SideLook {
  color?: string;
  flag?: unknown;
  facing?: string;
}

/** The spec's problems (empty — fine), as locale keys of `editor.new.bad.*`. */
export function specProblems(spec: NewScenarioSpec): string[] {
  const out: string[] = [];
  if (!SCENARIO_ID.test(spec.id)) out.push("id");
  if (!spec.name.ru.trim()) out.push("name");
  if (spec.from.kind === "map") {
    if (!spec.from.dir.trim()) out.push("dir");
    if (!spec.startDate || !DATE.test(spec.startDate)) out.push("date");
    const [a, b] = spec.sides ?? ["", ""];
    if (!a || !b || a === b || ![a, b].every((k) => /^[a-z0-9_]{1,32}$/.test(k))) out.push("sides");
  } else if (!SCENARIO_ID.test(spec.from.scenario) || spec.from.scenario === spec.id) out.push("copy");
  return out;
}

/** The files of a mapgen map folder a scenario takes (R-UI-01: map, hillshade, baked tiles, license). */
export function isMapFile(path: string): boolean {
  return ["map.json", "hillshade.json", "hillshade.png", "tiles.json", "LICENSE-DATA.md"].includes(path) || /^tiles\/\d+\/\d+_\d+\.(webp|png)$/.test(path);
}

/** Files of an academy lesson that a copy leaves behind (the copy is a plain scenario). */
const LESSON_FILES = ["tutorial.json", "solution.json"];

/** The looks of side keys in existing scenarios (the first scenario that has the key wins). */
export function sideLooks(scenarios: string[]): Record<string, SideLook> {
  const out: Record<string, SideLook> = {};
  for (const text of scenarios) {
    let s: { sides?: { key?: string; color?: string; flag?: unknown; facing?: string }[] };
    try {
      s = JSON.parse(text) as typeof s;
    } catch {
      continue;
    }
    for (const side of s.sides ?? []) {
      if (!side.key || out[side.key]) continue;
      const look: SideLook = {};
      if (side.color) look.color = side.color;
      if (side.flag !== undefined) look.flag = side.flag;
      if (side.facing) look.facing = side.facing;
      out[side.key] = look;
    }
  }
  return out;
}

const FALLBACK_COLORS = ["#9fb3bf", "#b59c63"];

/** R-SCALE-01: the scenario.json of a new scenario on a map (two sides, no units yet; the rest by the forms). */
export function skeletonScenario(spec: NewScenarioSpec, map: { geo?: { hex_km?: number } }, looks: Record<string, SideLook>, seed: number): Record<string, unknown> {
  const keys = spec.sides ?? ["a", "b"];
  return {
    id: spec.id,
    hex_km: map.geo?.hex_km ?? 10,
    seed,
    start_turn: 1,
    start_date: spec.startDate,
    last_turn: 10,
    sides: keys.map((key, id) => {
      const look = looks[key] ?? {};
      return {
        id,
        key,
        color: look.color ?? FALLBACK_COLORS[id],
        facing: look.facing ?? (id === 0 ? "right" : "left"),
        ...(look.flag !== undefined ? { flag: look.flag } : {}),
        tech: {},
        national_morale_pct: 100,
        mpp: 0,
        base_income: 0,
        loss_sensitivity: 1,
      };
    }),
    units: [],
  };
}

/** R-UI-07: the briefing.json of a new scenario — every text a key of the scenario's own locale. */
export function skeletonBriefing(id: string, sides: string[]): Record<string, unknown> {
  return {
    // No illustration: the window and the card show their plates; the «Брифинг» tab names one or adds card.webp.
    image: "",
    title: `briefing.${id}.title`,
    dates: `briefing.${id}.dates`,
    essay: `briefing.${id}.essay`,
    question: `briefing.${id}.question`,
    roles: Object.fromEntries(sides.map((k) => [k, `briefing.${id}.role.${k}`])),
    sources: [],
  };
}

/**
 * The placeholder texts of a new scenario's briefing (stage 6 step 3): the
 * author rewrites them on the «Брифинг» tab, which marks every text still
 * equal to one of them (step 6).
 */
export const PLACEHOLDERS = {
  essay: { ru: "Напишите здесь вступление к сценарию: что было до него и с чего он начинается.", en: "Write the scenario's introduction here: what came before and where it starts." },
  question: { ru: "Вопрос сценария: что решает партия?", en: "The scenario's question: what does the game decide?" },
  role: { ru: "Задача стороны и чем она располагает.", en: "The side's task and what it has." },
} as const;

/**
 * The scenario's own texts (designer 2026-12-07: `locale/<lang>.json`):
 * its name and the briefing's keys, in both languages (the texts check
 * wants every key in each). The briefing's texts start as placeholders
 * (`PLACEHOLDERS`) the author rewrites on the «Брифинг» tab. `labels` — the
 * map's label texts by language, if the map folder had them.
 */
export function skeletonTexts(spec: NewScenarioSpec, labels: Record<string, Record<string, string>> = {}): Record<string, Record<string, string>> {
  const id = spec.id;
  const sides = spec.sides ?? [];
  const lang = (l: "ru" | "en") => {
    const name = l === "en" && spec.name.en?.trim() ? spec.name.en.trim() : spec.name.ru.trim();
    const t: Record<string, string> = {
      [`scenario.${id}.name`]: name,
      [`briefing.${id}.title`]: name,
      [`briefing.${id}.dates`]: spec.startDate ?? "",
      [`briefing.${id}.essay`]: PLACEHOLDERS.essay[l],
      [`briefing.${id}.question`]: PLACEHOLDERS.question[l],
    };
    for (const k of sides) t[`briefing.${id}.role.${k}`] = PLACEHOLDERS.role[l];
    return { ...(labels[l] ?? {}), ...t };
  };
  return { ru: lang("ru"), en: lang("en") };
}

/** The label keys a map.json names (R-UI-02). */
export function mapLabelKeys(map: { labels?: { key?: string }[] }): string[] {
  return (map.labels ?? []).map((l) => l.key).filter((k): k is string => typeof k === "string");
}

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * A scenario's text keys under a new id: `<prefix>.<from>.<rest>` →
 * `<prefix>.<to>.<rest>` (scenario, briefing, event, place, label, …) in a
 * JSON file's text, and its `"id"` in scenario.json. Keys that do not name
 * the scenario (`formation.*`, `side.*`) stay.
 */
export function renameKeys(text: string, from: string, to: string): string {
  return text.replace(new RegExp(`(["\\s][a-z_]+)\\.${escape(from)}\\.`, "g"), `$1.${to}.`);
}

/**
 * The files of a copy of scenario `from` as `to`: every file of the folder
 * (lesson files left out), its JSON texts with the keys renamed, scenario.json
 * with the new id.
 */
export function copyFiles(files: Record<string, Uint8Array>, from: string, to: string): Record<string, Uint8Array> {
  const out: Record<string, Uint8Array> = {};
  const dec = new TextDecoder();
  const enc = new TextEncoder();
  for (const [path, bytes] of Object.entries(files)) {
    if (LESSON_FILES.includes(path)) continue;
    if (!path.endsWith(".json")) {
      out[path] = bytes;
      continue;
    }
    let text = renameKeys(dec.decode(bytes), from, to);
    if (path === "scenario.json") {
      const s = JSON.parse(text) as Record<string, unknown>;
      s.id = to;
      text = JSON.stringify(s, null, 2) + "\n";
    }
    out[path] = enc.encode(text);
  }
  return out;
}

const json = (v: unknown) => new TextEncoder().encode(JSON.stringify(v, null, 2) + "\n");

/** The texts `locale/<lang>.json` of a map folder's files, if it has them (its label texts). */
export function mapFolderTexts(files: Record<string, Uint8Array>): Record<string, Record<string, string>> {
  const out: Record<string, Record<string, string>> = {};
  for (const lang of ["ru", "en"]) {
    const b = files[`locale/${lang}.json`];
    if (b) out[lang] = JSON.parse(new TextDecoder().decode(b)) as Record<string, string>;
  }
  return out;
}

/**
 * The files of a new scenario on a map folder's files: the map's files as
 * they are, plus scenario.json, events.json (no events), briefing.json and
 * the scenario's texts. `mapTexts` — the map folder's `locale/<lang>.json`
 * if it has one (its label texts are kept).
 */
export function newFromMap(spec: NewScenarioSpec, mapFiles: Record<string, Uint8Array>, looks: Record<string, SideLook>, seed: number, mapTexts: Record<string, Record<string, string>> = {}): Record<string, Uint8Array> {
  const mapBytes = mapFiles["map.json"];
  if (!mapBytes) throw new Error("no map.json in the map folder");
  const map = JSON.parse(new TextDecoder().decode(mapBytes)) as { geo?: { hex_km?: number }; labels?: { key?: string }[] };
  const out: Record<string, Uint8Array> = {};
  for (const [path, bytes] of Object.entries(mapFiles)) if (isMapFile(path)) out[path] = bytes;
  const labels: Record<string, Record<string, string>> = {};
  for (const lang of ["ru", "en"]) {
    for (const k of mapLabelKeys(map)) {
      const t = mapTexts[lang]?.[k] ?? mapTexts.ru?.[k];
      if (t !== undefined) (labels[lang] ??= {})[k] = t;
    }
  }
  const texts = skeletonTexts(spec, labels);
  out["scenario.json"] = json(skeletonScenario(spec, map, looks, seed));
  out["events.json"] = json({ events: [] });
  out["briefing.json"] = json(skeletonBriefing(spec.id, spec.sides ?? []));
  out["locale/ru.json"] = json(texts.ru);
  out["locale/en.json"] = json(texts.en);
  return out;
}
