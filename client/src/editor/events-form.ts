// Stage 6, step 5: the «События» and «Решения» tabs of the scenario panel —
// markup only (events.ts holds the edits). Inputs say what they change:
// `data-ep` (a JSON path into events.json) with `data-et` (the field type),
// kind selects `data-ek` + `data-ecat`, buttons `data-ea` (an action) with
// `data-ep`; editor.ts wires them, each change one undo step.

import { EFFECTS, EFFECT_KINDS, PREDICATES, PREDICATE_KINDS, eventTurn, predicateText, type EventsDoc, type FieldType, type Obj, type Path, type RecordList } from "./events";
import type { ScenarioDoc, UnitDoc } from "./model";

const esc = (s: unknown) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

export interface FormContext {
  scn: ScenarioDoc;
  ru: Record<string, string>;
  nations: string[];
  /** Names of the scenario's units (`withdraw_unit`). */
  unitNames: string[];
  /** The core's issues of the scenario (`event`, `id` or `record` name the record). */
  issues: Record<string, unknown>[];
}

const p = (path: Path) => esc(JSON.stringify(path));

/** Issues of a record: by its id (`event` of events, `id` of duplicates and decision turns, `record` of nations). */
export function recordIssues(issues: Record<string, unknown>[], id: string): Record<string, unknown>[] {
  return issues.filter((i) => i.event === id || i.id === id || i.record === id);
}

export function issueText(i: Record<string, unknown>, ru: Record<string, string>): string {
  const { kind, ...rest } = i;
  return `${ru[`issue.${String(kind)}`] ?? String(kind)} ${JSON.stringify(rest)}`;
}

function sideName(c: FormContext, s: unknown): string {
  const side = c.scn.sides.find((x) => x.id === s);
  return side ? (c.ru[`side.${side.key}`] ?? side.key) : `? ${String(s)}`;
}

/** One input of a field; `value` as in the file. */
function field(c: FormContext, path: Path, type: FieldType, value: unknown, label: string): string {
  const t = (k: string) => c.ru[k] ?? k;
  const opt = (v: string | number, text: string, sel: boolean) => `<option value="${esc(v)}"${sel ? " selected" : ""}>${esc(text)}</option>`;
  const attrs = `data-ep="${p(path)}" data-et="${type}" aria-label="${esc(label)}"`;
  let input: string;
  switch (type) {
    case "side":
    case "opt_side":
      input = `<select ${attrs}>${type === "opt_side" ? opt("", t("editor.evt.any"), value === undefined || value === null) : ""}${c.scn.sides.map((s) => opt(s.id, sideName(c, s.id), s.id === value)).join("")}</select>`;
      break;
    case "nation":
    case "opt_nation": {
      const list = typeof value === "string" && !c.nations.includes(value) ? [value, ...c.nations] : c.nations;
      input = `<select ${attrs}>${type === "opt_nation" ? opt("", t("editor.evt.any"), !value) : ""}${list.map((n) => opt(n, c.ru[`nation.${n}`] ?? n, n === value)).join("")}</select>`;
      break;
    }
    case "hex": {
      const [col, row] = Array.isArray(value) ? (value as number[]) : [];
      input = `<input type="text" class="evb-hex" ${attrs} value="${esc(Array.isArray(value) ? `${col}, ${row}` : "")}"><button type="button" data-ea="pick" data-ep="${p(path)}" title="${esc(t("editor.evt.pick"))}">◎</button>`;
      break;
    }
    case "key": {
      const resolved = typeof value === "string" && value ? c.ru[value] : undefined;
      // The key's text from the locale; a key without text in red (an empty optional key — nothing).
      const line = typeof value === "string" && value ? `<div class="evb-resolved ${resolved ? "muted" : "bad"}">${esc(resolved ?? t("editor.no_text"))}</div>` : "";
      input = `<input type="text" ${attrs} value="${esc(value)}">${line}`;
      break;
    }
    case "unit_name":
      input = `<input type="text" ${attrs} list="evb-unit-names" value="${esc(value)}">`;
      break;
    case "text":
    case "id":
      input = `<input type="text" ${attrs} value="${esc(value)}">`;
      break;
    default:
      input = `<input type="number" ${attrs}${type === "float" ? ' step="0.05"' : ""}${type === "pct" ? ' min="0" max="100"' : type === "uint" || type === "opt_uint" ? ' min="0"' : ""} value="${esc(value)}">`;
  }
  return `<label class="evb-field"><span>${esc(label)}</span>${input}</label>`;
}

const fieldLabel = (c: FormContext, name: string) => c.ru[`editor.evt.f.${name}`] ?? name;

function kindSelect(c: FormContext, path: Path, cat: "pred" | "effect", kind: string): string {
  const kinds = cat === "pred" ? PREDICATE_KINDS : EFFECT_KINDS;
  const list = kinds.includes(kind) ? kinds : [kind, ...kinds];
  return `<select data-ek="${p(path)}" data-ecat="${cat}" aria-label="${esc(c.ru[`editor.evt.${cat}_kind`] ?? cat)}">${list.map((k) => `<option value="${esc(k)}"${k === kind ? " selected" : ""}>${esc(c.ru[`editor.evt.${cat}.${k}`] ?? k)}</option>`).join("")}</select>`;
}

const button = (action: string, path: Path, text: string, title = "") => `<button type="button" data-ea="${action}" data-ep="${p(path)}"${title ? ` title="${esc(title)}"` : ""}>${esc(text)}</button>`;

/** A predicate with its fields; groups hold their children (any depth). */
function predicateHtml(c: FormContext, pred: unknown, path: Path, removable: boolean): string {
  const t = (k: string) => c.ru[k] ?? k;
  const o = (pred && typeof pred === "object" ? pred : { kind: "?" }) as Obj;
  const kind = String(o.kind);
  const head = `<div class="evb-row">${kindSelect(c, path, "pred", kind)}${(PREDICATES[kind] ?? []).map(([name, type]) => field(c, [...path, name], type, o[name], fieldLabel(c, name))).join("")}${removable ? button("del", path, "×", t("editor.delete")) : ""}</div>`;
  let body = "";
  if (kind === "any_of" || kind === "all_of") {
    const of = Array.isArray(o.of) ? (o.of as unknown[]) : [];
    body = `${of.map((q, j) => predicateHtml(c, q, [...path, "of", j], true)).join("")}${button("add-of", [...path, "of"], `+ ${t("editor.evt.add_pred")}`)}`;
  } else if (kind === "not") body = predicateHtml(c, o.of, [...path, "of"], false);
  return `<div class="evb-pred">${head}${body ? `<div class="evb-group">${body}</div>` : ""}</div>`;
}

function unitLine(c: FormContext, u: UnitDoc): string {
  const name = typeof u.name === "string" ? (c.ru[u.name] ?? u.name) : (c.ru[`unit.${u.class}`] ?? u.class);
  return `${name} · ${sideName(c, u.side)} · [${u.hex?.[0]}, ${u.hex?.[1]}]`;
}

function effectsHtml(c: FormContext, effects: unknown, path: Path): string {
  const t = (k: string) => c.ru[k] ?? k;
  const list = Array.isArray(effects) ? (effects as Obj[]) : [];
  const rows = list
    .map((f, j) => {
      const at = [...path, j];
      const kind = String(f.kind);
      const fields = (EFFECTS[kind] ?? []).map(([name, type]) => field(c, [...at, name], type, f[name], fieldLabel(c, name))).join("");
      const units =
        kind === "reinforcements"
          ? `<ul class="evb-units">${((f.units as UnitDoc[] | undefined) ?? [])
              .map((u, k) => `<li>${button("sel-unit", [...at, "units", k], unitLine(c, u), t("editor.evt.unit_on_map"))} ${button("del", [...at, "units", k], "×", t("editor.delete"))}</li>`)
              .join("")}</ul>${button("add-unit", [...at, "units"], `+ ${t("editor.evt.unit_add")}`, t("editor.evt.unit_add_help"))}`
          : "";
      return `<div class="evb-effect"><div class="evb-row">${kindSelect(c, at, "effect", kind)}${fields}<span class="evb-tools">${button("up", at, "↑")}${button("down", at, "↓")}${button("del", at, "×", t("editor.delete"))}</span></div>${units}</div>`;
    })
    .join("");
  return `${rows || `<p class="muted">${esc(t("editor.evt.no_effects"))}</p>`}${button("add-effect", path, `+ ${t("editor.evt.add_effect")}`)}`;
}

/** The list of a tab: in file order, with the trigger in words and the issue count. */
function listHtml(c: FormContext, doc: EventsDoc, list: RecordList, selected: number | null): string {
  const t = (k: string) => c.ru[k] ?? k;
  const records = (doc[list] as Obj[] | undefined) ?? [];
  const name = (s: number) => sideName(c, s);
  const rows = records
    .map((e, i) => {
      const n = recordIssues(c.issues, String(e.id)).length;
      const what =
        list === "events"
          ? predicateText(e.trigger, c.ru, name)
          : `${sideName(c, e.side)} · ${t("editor.evt.f.from_turn")} ${String(e.from_turn ?? 1)}${e.until_turn !== undefined ? `–${String(e.until_turn)}` : ""}`;
      return `<li class="evb-item${i === selected ? " on" : ""}" data-ei="${i}"><button type="button" class="evb-pick" data-ea="rec-sel" data-ep="${p([list, i])}"><b>${esc(e.id)}</b> <span class="muted">${esc(what)}</span>${n ? ` <span class="bad">● ${n}</span>` : ""}</button>
        <span class="evb-tools">${button("rec-up", [list, i], "↑")}${button("rec-down", [list, i], "↓")}${button("rec-copy", [list, i], "⧉", t("editor.evt.copy"))}${button("rec-del", [list, i], "×", t("editor.delete"))}</span></li>`;
    })
    .join("");
  return `<ol class="evb-list" id="evb-${list}">${rows}</ol>${button("rec-add", [list], `+ ${t(list === "events" ? "editor.evt.add_event" : "editor.evt.add_decision")}`)}`;
}

function issuesHtml(c: FormContext, id: string): string {
  const own = recordIssues(c.issues, id);
  return own.length ? `<ul class="bad evb-issues">${own.map((i) => `<li>${esc(issueText(i, c.ru))}</li>`).join("")}</ul>` : "";
}

function playtestButton(c: FormContext, e: Obj, path: Path): string {
  const turn = eventTurn(e);
  const label = turn !== null ? (c.ru["editor.evt.playtest_turn"] ?? "{turn}").replace("{turn}", String(turn)) : (c.ru["editor.playtest"] ?? "");
  return button("playtest", path, label, c.ru["editor.evt.playtest_help"] ?? "");
}

function eventHtml(c: FormContext, e: Obj, i: number): string {
  const t = (k: string) => c.ru[k] ?? k;
  const at: Path = ["events", i];
  const w = (e.window && typeof e.window === "object" ? e.window : {}) as Obj;
  const check = (name: string) => `<label class="evb-field"><span>${esc(fieldLabel(c, name))}</span><input type="checkbox" data-ep="${p([...at, name])}" data-et="bool"${e[name] ? " checked" : ""}></label>`;
  const conditions = Array.isArray(e.conditions) ? (e.conditions as unknown[]) : [];
  return `<div class="evb-record" id="evb-record">
    <div class="evb-row">${field(c, [...at, "id"], "id", e.id, fieldLabel(c, "id"))}${field(c, [...at, "phase_of"], "opt_side", e.phase_of, fieldLabel(c, "phase_of"))}</div>
    <div class="es-sub">${esc(t("editor.evt.window"))}</div>
    <div class="evb-row">${check("important")}${check("repeatable")}${field(c, [...at, "window_group"], "text", e.window_group, fieldLabel(c, "window_group"))}</div>
    ${field(c, [...at, "window", "title"], "key", w.title, fieldLabel(c, "title"))}
    ${field(c, [...at, "window", "text"], "key", w.text, fieldLabel(c, "text"))}
    <div class="evb-row">${field(c, [...at, "window", "image"], "text", w.image, fieldLabel(c, "image"))}${button("preview", at, t("editor.evt.preview"))}</div>
    <div class="es-sub">${esc(t("editor.evt.trigger"))}</div>
    ${predicateHtml(c, e.trigger, [...at, "trigger"], false)}
    <div class="es-sub">${esc(t("editor.evt.conditions"))}</div>
    ${conditions.map((q, j) => predicateHtml(c, q, [...at, "conditions", j], true)).join("")}${button("add-cond", [...at, "conditions"], `+ ${t("editor.evt.add_pred")}`)}
    <div class="es-sub">${esc(t("editor.evt.effects"))}</div>
    ${effectsHtml(c, e.effects, [...at, "effects"])}
    ${issuesHtml(c, String(e.id))}
    <div class="evb-row">${playtestButton(c, e, at)}</div>
  </div>`;
}

function decisionHtml(c: FormContext, d: Obj, i: number): string {
  const t = (k: string) => c.ru[k] ?? k;
  const at: Path = ["decisions", i];
  const cost = (d.cost && typeof d.cost === "object" ? d.cost : {}) as Obj;
  const ai = d.ai && typeof d.ai === "object" ? (d.ai as Obj) : null;
  return `<div class="evb-record" id="evb-record">
    <div class="evb-row">${field(c, [...at, "id"], "id", d.id, fieldLabel(c, "id"))}${field(c, [...at, "side"], "side", d.side, fieldLabel(c, "side"))}</div>
    ${field(c, [...at, "title"], "key", d.title, fieldLabel(c, "title"))}
    ${field(c, [...at, "text"], "key", d.text, fieldLabel(c, "text"))}
    <div class="evb-row">${field(c, [...at, "from_turn"], "uint", d.from_turn ?? 1, fieldLabel(c, "from_turn"))}${field(c, [...at, "until_turn"], "opt_uint", d.until_turn, fieldLabel(c, "until_turn"))}</div>
    <div class="es-sub">${esc(t("editor.evt.cost"))}</div>
    <div class="evb-row">${field(c, [...at, "cost", "nm"], "opt_uint", cost.nm, fieldLabel(c, "nm"))}${field(c, [...at, "cost", "mpp"], "opt_uint", cost.mpp, fieldLabel(c, "mpp"))}${field(c, [...at, "cost", "last_turn_shift"], "opt_int", cost.last_turn_shift, fieldLabel(c, "last_turn_shift"))}</div>
    <div class="es-sub">${esc(t("editor.evt.effects"))}</div>
    ${effectsHtml(c, d.effects, [...at, "effects"])}
    <div class="es-sub"><label><input type="checkbox" data-ea-check="ai" data-ep="${p([...at, "ai"])}"${ai ? " checked" : ""}> ${esc(t("editor.evt.ai"))}</label></div>
    ${ai ? predicateHtml(c, ai.when, [...at, "ai", "when"], false) : `<p class="muted">${esc(t("editor.evt.ai_never"))}</p>`}
    ${issuesHtml(c, String(d.id))}
    <div class="evb-row">${playtestButton(c, d, at)}</div>
  </div>`;
}

/** The «События» or «Решения» tab: the list, then the selected record's builder. */
export function eventsTabHtml(c: FormContext, doc: EventsDoc, list: RecordList, selected: number | null): string {
  const t = (k: string) => c.ru[k] ?? k;
  const records = (doc[list] as Obj[] | undefined) ?? [];
  const rec = selected !== null ? records[selected] : undefined;
  const names = `<datalist id="evb-unit-names">${c.unitNames.map((n) => `<option value="${esc(n)}">`).join("")}</datalist>`;
  return `<p class="muted">${esc(t(list === "events" ? "editor.evt.help" : "editor.evt.help_decisions"))}</p>
    ${listHtml(c, doc, list, selected)}${names}
    ${rec ? (list === "events" ? eventHtml(c, rec, selected!) : decisionHtml(c, rec, selected!)) : ""}`;
}
