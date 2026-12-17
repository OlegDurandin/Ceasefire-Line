// Stage 6 step 7, «Проверка»: everything `sim check-data` says about one
// scenario. The check itself runs in WASM — crate ceasefire-package
// `review_scenario`, the same code as `sim check-data` and the package — on
// the folder's files with the editor's unsaved documents over them. Here:
// the files to check, where each finding leads (a hex, a unit, a tab and a
// record, a text) and the panel's markup.

import type { Off } from "./model";

export type Level = "error" | "warning";
/** Areas of `review_scenario`, plus «menu» (the start menu list — a check of the whole data folder). */
export type Area = "scenario" | "units" | "objectives" | "events" | "texts" | "names" | "card" | "tiles" | "roads" | "ai" | "menu";
export const AREAS: Area[] = ["menu", "scenario", "units", "objectives", "events", "texts", "names", "card", "tiles", "roads", "ai"];

export interface Finding {
  level: Level;
  area: Area;
  /** The text `sim check-data` prints (English; shown when the build has no text for `code`). */
  message: string;
  /** Designer 2026-12-17: the text `check.<code>` of the interface language (none — a core issue, named by `issue.<kind>`). */
  code?: string;
  /** Its placeholders `{name}`. */
  params?: Record<string, string>;
  /** The core's ScenarioIssue (`kind` and its fields). */
  issue?: Record<string, unknown>;
  hexes?: Off[];
  keys?: string[];
}

export interface Review {
  units: number | null;
  findings: Finding[];
}

/** Where a finding's link leads. */
export type Link =
  | { kind: "hex"; hex: Off }
  | { kind: "unit"; unit: number; hex: Off }
  | { kind: "tab"; tab: "props" | "sides" | "victory" | "briefing" }
  | { kind: "record"; list: "events" | "decisions"; index: number; id: string }
  | { kind: "text"; key: string }
  | { kind: "menu" };

/** How many text keys one finding links (a missing-texts finding may name hundreds). */
const KEY_LINKS = 8;

const encoder = new TextEncoder();

/**
 * The files to check: the folder's files as on disk, each editor document
 * over its file when it differs (by content: a file the editor did not
 * change keeps its bytes); a document without a file is added.
 */
export function checkFiles(disk: Map<string, Uint8Array>, docs: [string, unknown][]): Map<string, Uint8Array> {
  const out = new Map(disk);
  const decoder = new TextDecoder();
  for (const [path, doc] of docs) {
    if (doc === undefined) continue;
    const text = JSON.stringify(doc);
    const on = disk.get(path);
    if (on) {
      try {
        if (JSON.stringify(JSON.parse(decoder.decode(on))) === text) continue;
      } catch {
        // a file that does not parse: the document goes over it
      }
    }
    out.set(path, encoder.encode(JSON.stringify(doc, null, 2) + "\n"));
  }
  return out;
}

/**
 * Stage 6 step 7, «Проверка»: the files of a scenario folder the check reads
 * — as `sim check-data` (its JSON files and `locale/*.json`) plus the card
 * picture; tiles, hillshade pictures and licenses are not read.
 */
export function checkedFiles(paths: string[]): string[] {
  return paths.filter((p) => (!p.includes("/") && p.endsWith(".json")) || /^locale\/[^/]+\.json$/.test(p) || p === "card.webp");
}

/**
 * The start menu finding: `sim check-data` wants every scenario folder in
 * index.json (or the academy) — an error on the dev server. In the desktop
 * app the «menu» is «Пользовательские» (a warning: nothing requires it).
 */
export function menuFinding(listed: boolean, message: string, level: Level = "error"): Finding[] {
  return listed ? [] : [{ level, area: "menu", message }];
}

type Records = { events?: { id?: unknown }[]; decisions?: { id?: unknown }[] } | undefined;

/** A record of events.json by id: events first, then decisions. */
function recordLink(events: Records, id: string): Link | null {
  for (const list of ["events", "decisions"] as const) {
    const i = (events?.[list] ?? []).findIndex((r) => r.id === id);
    if (i >= 0) return { kind: "record", list, index: i, id };
  }
  return null;
}

/** The links of a finding: its unit, record, tab, hexes and text keys. */
export function findingLinks(f: Finding, units: { hex: Off }[], events: Records): Link[] {
  const out: Link[] = [];
  const i = f.issue ?? {};
  const kind = typeof i.kind === "string" ? i.kind : "";
  if (typeof i.unit === "number" && units[i.unit]) out.push({ kind: "unit", unit: i.unit, hex: units[i.unit]!.hex });
  const record = typeof i.event === "string" ? i.event : typeof i.record === "string" ? i.record : kind.includes("decision") || kind === "duplicate_event" ? (typeof i.id === "string" ? i.id : null) : null;
  if (record !== null) {
    const r = recordLink(events, record);
    if (r) out.push(r);
  }
  if (f.area === "objectives" && !(f.hexes ?? []).length) out.push({ kind: "tab", tab: "victory" });
  if (kind === "no_hq") out.push({ kind: "tab", tab: "sides" });
  if (kind === "last_turn_before_start") out.push({ kind: "tab", tab: "props" });
  if (f.area === "card") out.push({ kind: "tab", tab: "briefing" });
  if (f.area === "menu") out.push({ kind: "menu" });
  const unitHex = out.find((l): l is Extract<Link, { kind: "unit" }> => l.kind === "unit")?.hex;
  for (const hex of f.hexes ?? []) {
    if (!unitHex || unitHex[0] !== hex[0] || unitHex[1] !== hex[1]) out.push({ kind: "hex", hex });
  }
  for (const key of (f.keys ?? []).slice(0, KEY_LINKS)) out.push({ kind: "text", key });
  return out;
}

export interface CheckCounts {
  errors: number;
  warnings: number;
}

export function counts(findings: Finding[]): CheckCounts {
  return { errors: findings.filter((f) => f.level === "error").length, warnings: findings.filter((f) => f.level === "warning").length };
}

const esc = (s: unknown) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

/** Fills `{name}` placeholders in one pass (a value with braces is not substituted again). */
function fill(text: string, params: Record<string, string>): string {
  return text.replace(/\{([a-z_]+)\}/g, (all, name: string) => params[name] ?? all);
}

/**
 * A finding in the interface language: a coded one by `check.<code>` with
 * its params, a core issue by `issue.<kind>`; else the check-data message.
 */
export function findingText(f: Finding, t: (k: string, fallback?: string) => string): string {
  const kind = typeof f.issue?.kind === "string" ? f.issue.kind : null;
  if (kind) return t(`issue.${kind}`, kind);
  if (f.code) {
    const key = `check.${f.code}`;
    const text = t(key, key);
    if (text !== key) return fill(text, f.params ?? {});
  }
  return f.message;
}

export type CheckState = { state: "idle" } | { state: "running" } | { state: "done"; findings: Finding[]; units: number | null } | { state: "failed"; error: string };

/**
 * The «Проверка» tab: the summary, the findings grouped by area (errors
 * first in each), each with its links (`data-ck` — the link as JSON).
 * `t(key, fallback)` — the interface texts; `label(link)` — a link's caption.
 */
export function checkHtml(state: CheckState, t: (k: string, fallback?: string) => string, linksOf: (f: Finding) => Link[], label: (l: Link) => string): string {
  const run = `<button type="button" id="ck-run"${state.state === "running" ? " disabled" : ""}>${esc(t("editor.check.run"))}</button>`;
  const head = `<p class="muted">${esc(t("editor.check.intro"))}</p><div class="ev-hint-controls">${run}</div>`;
  if (state.state === "idle") return head;
  if (state.state === "running") return `${head}<p id="ck-summary" class="muted">${esc(t("editor.check.running"))}</p>`;
  if (state.state === "failed") return `${head}<p id="ck-summary" class="bad">${esc(t("editor.check.failed").replace("{error}", state.error))}</p>`;
  const c = counts(state.findings);
  const summary = c.errors
    ? `<p id="ck-summary" class="bad" data-errors="${c.errors}" data-warnings="${c.warnings}">${esc(t("editor.check.errors").replace("{errors}", String(c.errors)).replace("{warnings}", String(c.warnings)))}</p>`
    : `<p id="ck-summary" class="ok" data-errors="0" data-warnings="${c.warnings}">${esc(t(c.warnings ? "editor.check.ok_warnings" : "editor.check.ok").replace("{warnings}", String(c.warnings)).replace("{units}", String(state.units ?? 0)))}</p>`;
  const groups = AREAS.map((area) => {
    const list = state.findings.filter((f) => f.area === area).sort((a, b) => (a.level === b.level ? 0 : a.level === "error" ? -1 : 1));
    if (!list.length) return "";
    const items = list
      .map((f) => {
        const kind = typeof f.issue?.kind === "string" ? f.issue.kind : null;
        const text = findingText(f, t);
        const detail = kind ? ` <span class="muted ck-detail">${esc(f.message)}</span>` : "";
        const links = linksOf(f)
          .map((l) => `<button type="button" class="ck-go" data-ck='${esc(JSON.stringify(l))}'>${esc(label(l))}</button>`)
          .join("");
        return `<li class="ck-item ck-${f.level}" data-level="${f.level}" data-area="${f.area}"${kind ? ` data-kind="${esc(kind)}"` : ""}${f.code ? ` data-code="${esc(f.code)}"` : ""}><span class="ck-level">${esc(t(`editor.check.${f.level}`))}</span> ${esc(text)}${detail}${links ? `<div class="ck-links">${links}</div>` : ""}</li>`;
      })
      .join("");
    return `<h4 class="ck-area">${esc(t(`editor.check.area.${area}`, area))}</h4><ul class="ck-list" data-area="${area}">${items}</ul>`;
  }).join("");
  return `${head}${summary}${groups}`;
}
