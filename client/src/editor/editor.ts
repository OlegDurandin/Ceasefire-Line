// Stage 2 map editor: terrain, hex sides, control, units (select, properties,
// move, duplicate), reference underlay, undo/redo, validation from the core
// shown on the map, save (dev server), play test and the way back (R-UI-01).

import { Container, Graphics, Sprite, Texture } from "pixi.js";

import type { Camera } from "../camera";
import { SQRT3, axialToOffset, hexCenter, hexCorners, offsetToAxial, pixelToAxial, type Point } from "../hex";
import { RIVER_RANKS, type ScenarioView } from "../view";
import {
  addUnit,
  paintEdge,
  type EdgeBrush,
  deleteUnit,
  duplicateUnit,
  moveUnit,
  nationsOf,
  newUnit,
  nextSelection,
  normalizeRoads,
  paintControl,
  paintTerrain,
  parseWhen,
  terrainAt,
  unitsAt,
  updateUnit,
  type MapDoc,
  type Off,
  type ScenarioDoc,
  type UnitDoc,
} from "./model";
import { download, exportScenario, fetchIO, installScenario, openScenario, type PackageCore } from "./package";
import { clearSession, playtestParams, readSession, writeSession, type EditorDocs, type Store } from "./session";
import { specProblems, type NewScenarioSpec } from "./new-scenario";
import {
  PROPERTY_FIELDS,
  SIDE_NUMBERS,
  flagEdit,
  flagValue,
  parseField,
  propertiesHtml,
  renameSide,
  setNightCombat,
  setPath,
  setSideField,
  setTech,
  sidesHtml,
  type FlagEdit,
} from "./scenario-form";
import type { FlagBook } from "../render/flag";
import { ROOT } from "../paths";

type Tool = "select" | "unit" | "erase" | "terrain" | "edge" | "control";
const TOOLS: Tool[] = ["select", "unit", "erase", "terrain", "edge", "control"];
type Locale = Record<string, string>;

export interface EditorHost {
  /** Rebuilds the map and units from a core view; returns when drawn. */
  render(view: ScenarioView): Promise<void>;
  world: Container;
  camera: Camera;
  hexSize: number;
  /** core.scenarioView(scenario, map, events) */
  view(scenario: string, map: string): ScenarioView;
  /** Scenario package export and import (WASM, crate ceasefire-package). */
  packages?: PackageCore;
}

export interface EditorData {
  terrains: { id: string; max_entrench: number }[];
  /** Classes the place tool offers (ground units). */
  placeClasses: string[];
  /** Every class of units.json (the properties panel). */
  allClasses: string[];
  /** sessionStorage: unsaved documents for the play test. */
  session: Store;
  /** data/flags.json (named flags of the «Стороны» tab). */
  flagBook?: FlagBook;
}

/** The scenario files the editor saves, in order (events and briefing: stage 6 step 3, only when changed). */
type DocFile = "map.json" | "scenario.json" | "events.json" | "briefing.json";

const ISSUE_COLOR = 0xe0453a;
const SELECT_COLOR = 0xffd23f;
const UNDO_LIMIT = 200;

const esc = (s: unknown) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

const pageUrl = (params: Record<string, string>) => {
  const url = new URL(location.href);
  url.search = new URLSearchParams(params).toString();
  return url.toString();
};

type FieldKind = "int" | "text" | "select-int" | "select-text" | "bool";

export class Editor {
  private tool: Tool = "select";
  private terrain = "plain";
  private edgeBrush: EdgeBrush = "cycle";
  private pass = false;
  private side = 0;
  private owner: number | null = 0;
  private unitClass = "infantry";
  private hqRating = 5;
  private sel: number | null = null;
  private pending: "duplicate" | null = null;
  private undo: string[] = [];
  private redo: string[] = [];
  private issuesLayer = new Graphics();
  private selLayer = new Graphics();
  private underlay: Sprite | null = null;
  private map: MapDoc;
  private scn: ScenarioDoc;
  /** events.json (stage 6 step 3: saved too; edited from step 5). */
  private events: unknown;
  /** briefing.json: its roles follow the sides' keys. */
  private briefing: Record<string, unknown> | undefined;
  /** Each file's document as on disk (JSON): events and briefing are saved only when they differ. */
  private onDisk: Partial<Record<DocFile, string>> = {};
  /** Stage 6 step 3: the scenario panel's tab, or closed. */
  private scnTab: "props" | "sides" | null = null;
  private scnPanel: HTMLDivElement;
  /** The documents as on disk (after road normalisation): the «unsaved» mark compares with it. */
  private baseline: string;
  private issues: Record<string, unknown>[] = [];
  private props: HTMLDivElement;
  private hover: HTMLDivElement;

  constructor(
    private host: EditorHost,
    saved: EditorDocs,
    private scenarioId: string,
    private ru: Locale,
    private data: EditorData,
  ) {
    normalizeRoads(saved.map);
    this.baseline = JSON.stringify({ map: saved.map, scn: saved.scn, events: saved.events, briefing: saved.briefing });
    this.onDisk = { "map.json": JSON.stringify(saved.map), "events.json": JSON.stringify(saved.events), "briefing.json": JSON.stringify(saved.briefing) };
    // R-UI-01: unsaved edits of this tab (a play test and back) come first.
    const kept = readSession(data.session, scenarioId);
    this.map = kept?.map ?? saved.map;
    this.scn = kept?.scn ?? saved.scn;
    this.events = kept?.events ?? saved.events;
    this.briefing = kept?.briefing ?? saved.briefing;
    normalizeRoads(this.map);
    host.camera.onTap = (x, y) => void this.tap(x, y);
    host.camera.onHover = (x, y) => this.onHover(x, y);
    this.props = this.panel("ed-props");
    this.hover = this.panel("ed-hover");
    this.scnPanel = this.panel("ed-scn");
    this.toolbar();
    window.addEventListener("keydown", (e) => void this.onKey(e));
  }

  private panel(id: string): HTMLDivElement {
    const el = document.createElement("div");
    el.id = id;
    el.className = "panel";
    document.body.appendChild(el);
    return el;
  }

  private t(k: string, fallback = k) {
    return this.ru[k] ?? fallback;
  }

  private docs() {
    return JSON.stringify({ map: this.map, scn: this.scn, events: this.events, briefing: this.briefing });
  }

  /** The documents for the session (play test and the way back). */
  private sessionDocs(): EditorDocs {
    return { map: this.map, scn: this.scn, ...(this.events !== undefined ? { events: this.events } : {}), ...(this.briefing !== undefined ? { briefing: this.briefing } : {}) };
  }

  private dirty() {
    return this.docs() !== this.baseline;
  }

  private snapshot() {
    return JSON.stringify({ map: this.map, scn: this.scn, events: this.events, briefing: this.briefing, sel: this.sel });
  }

  private restore(s: string) {
    const d = JSON.parse(s) as { map: MapDoc; scn: ScenarioDoc; events?: unknown; briefing?: Record<string, unknown>; sel?: number | null };
    this.map = d.map;
    this.scn = d.scn;
    this.events = d.events;
    this.briefing = d.briefing;
    this.sel = d.sel ?? null;
    if (this.sel !== null && !this.scn.units[this.sel]) this.sel = null;
  }

  private status(text: string) {
    const s = document.getElementById("ed-status");
    if (s) s.textContent = text;
  }

  async refresh() {
    const view = this.host.view(JSON.stringify(this.scn), JSON.stringify(this.map));
    // The host rebuilds (and destroys) the scene; keep the editor's own layers.
    this.host.world.removeChild(this.issuesLayer);
    this.host.world.removeChild(this.selLayer);
    if (this.underlay) this.host.world.removeChild(this.underlay);
    await this.host.render(view);
    this.host.world.addChild(this.issuesLayer);
    this.host.world.addChild(this.selLayer);
    if (this.underlay) this.host.world.addChildAt(this.underlay, 1);
    this.issues = view.issues;
    this.drawIssues(view);
    this.redraw();
  }

  /** Everything that follows the selection and the documents without a new core view. */
  private redraw() {
    this.drawSelection();
    this.renderProps();
    this.renderScn();
    this.sideNames();
    const mark = document.getElementById("ed-dirty");
    if (mark) mark.hidden = !this.dirty();
  }

  /** The documents changed (edit, undo, redo): keep them for the play test, or forget them. */
  private changed() {
    if (this.dirty()) writeSession(this.data.session, this.scenarioId, this.sessionDocs());
    else clearSession(this.data.session, this.scenarioId);
    this.redraw();
  }

  /** One undo step; a change the core cannot read is taken back with its error shown. */
  private async edit(change: () => void) {
    const before = this.snapshot();
    const docs = this.docs();
    change();
    if (this.docs() === docs) {
      this.redraw();
      return;
    }
    try {
      await this.refresh();
    } catch (e) {
      this.restore(before);
      await this.refresh();
      this.status(this.t("editor.rejected").replace("{error}", String(e)));
      return;
    }
    this.status("");
    this.undo.push(before);
    if (this.undo.length > UNDO_LIMIT) this.undo.shift();
    this.redo = [];
    this.changed();
  }

  private async step(from: string[], to: string[]) {
    const s = from.pop();
    if (!s) return;
    to.push(this.snapshot());
    this.restore(s);
    this.pending = null;
    await this.refresh();
    this.changed();
  }

  /** Selection only (no undo step). */
  private select(i: number | null) {
    this.sel = i;
    this.pending = null;
    // The unit card and the scenario panel share the right side.
    if (i !== null) this.scnTab = null;
    this.redraw();
  }

  /** Hex under a world point, and the neighbour across the nearest side. */
  private hexAndSide(w: Point): { hex: Off; across: Off | null } {
    const size = this.host.hexSize;
    const ax = pixelToAxial(w, size);
    const c = hexCenter(ax, size);
    const dx = w.x - c.x;
    const dy = w.y - c.y;
    const off = axialToOffset(ax);
    if (Math.hypot(dx, dy) < size * 0.45) return { hex: [off.col, off.row], across: null };
    // Flat-top: neighbour centres lie at 30° + 60°·k.
    const k = Math.round((Math.atan2(dy, dx) - Math.PI / 6) / (Math.PI / 3));
    const a = Math.PI / 6 + (k * Math.PI) / 3;
    const n = pixelToAxial({ x: c.x + SQRT3 * size * Math.cos(a), y: c.y + SQRT3 * size * Math.sin(a) }, size);
    const no = axialToOffset(n);
    return { hex: [off.col, off.row], across: [no.col, no.row] };
  }

  private inside([c, r]: Off) {
    return c >= 0 && r >= 0 && c < this.map.width && r < this.map.height;
  }

  private async tap(x: number, y: number) {
    const { hex, across } = this.hexAndSide(this.host.camera.toWorld(x, y));
    if (!this.inside(hex)) return;
    switch (this.tool) {
      case "terrain":
        return this.edit(() => paintTerrain(this.map, hex, this.terrain, this.pass && ["mountains", "high_mountains"].includes(this.terrain)));
      case "control":
        return this.edit(() => paintControl(this.map, hex, this.owner));
      case "edge":
        if (across && this.inside(across)) await this.edit(() => paintEdge(this.map, hex, across, this.edgeBrush));
        return;
      case "erase": {
        const i = unitsAt(this.scn, hex)[0];
        if (i === undefined) return;
        return this.edit(() => {
          deleteUnit(this.scn, i);
          this.sel = null;
        });
      }
      case "unit": {
        // An occupied hex selects its unit: placing never replaces one.
        if (unitsAt(this.scn, hex).length) return this.select(nextSelection(this.scn, hex, this.sel));
        return this.edit(() => {
          this.sel = addUnit(this.scn, newUnit(this.scn, this.unitClass, this.side, hex, this.hqRating));
        });
      }
      case "select": {
        const empty = !unitsAt(this.scn, hex).length;
        const sel = this.sel;
        if (sel !== null && empty) {
          if (this.pending === "duplicate") {
            this.pending = null;
            return this.edit(() => {
              this.sel = duplicateUnit(this.scn, sel, hex) ?? sel;
            });
          }
          return this.edit(() => void moveUnit(this.scn, sel, hex));
        }
        return this.select(nextSelection(this.scn, hex, sel));
      }
    }
  }

  private async onKey(e: KeyboardEvent) {
    const modal = document.getElementById("modal")!;
    if (modal.style.display === "flex") {
      if (e.key === "Escape") (document.getElementById("ed-leave-cancel") ?? document.getElementById("en-cancel"))?.click();
      return;
    }
    const target = e.target as HTMLElement | null;
    if (target && /^(INPUT|SELECT|TEXTAREA)$/.test(target.tagName)) {
      if (e.key === "Escape") target.blur();
      return;
    }
    if (e.key === "Escape") {
      if (this.pending) {
        this.pending = null;
        this.redraw();
      } else if (this.sel !== null) this.select(null);
      else if (this.scnTab) this.openScn(null);
      else this.leave();
    } else if ((e.key === "Delete" || e.key === "Backspace") && this.sel !== null) {
      e.preventDefault();
      await this.deleteSelected();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
      e.preventDefault();
      await (e.shiftKey ? this.step(this.redo, this.undo) : this.step(this.undo, this.redo));
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") {
      e.preventDefault();
      await this.step(this.redo, this.undo);
    }
  }

  private deleteSelected() {
    const i = this.sel;
    if (i === null) return;
    return this.edit(() => {
      deleteUnit(this.scn, i);
      this.sel = null;
    });
  }

  private unitLabel(u: UnitDoc) {
    const name = typeof u.name === "string" ? this.t(u.name, u.name) : null;
    const cls = this.t(`unit.${u.class}`, u.class);
    return name ? `${name} (${cls})` : cls;
  }

  /** R-UI-01: the cursor line — hex [col, row], terrain, the units there. */
  private onHover(x: number, y: number) {
    const { hex } = this.hexAndSide(this.host.camera.toWorld(x, y));
    const hint = `<div class="muted">${esc(this.t(this.pending ? "editor.hint.duplicate" : `editor.hint.${this.tool}`))}</div>`;
    if (!this.inside(hex)) {
      this.hover.innerHTML = hint;
      return;
    }
    const ter = terrainAt(this.map, hex);
    const units = unitsAt(this.scn, hex).map((i) => esc(this.unitLabel(this.scn.units[i]!)));
    this.hover.innerHTML = `<b>[${hex[0]}, ${hex[1]}]</b> ${ter ? esc(this.t(`terrain.${ter.terrain}`, ter.terrain)) : ""}${units.length ? ` · ${units.join("; ")}` : ""}${hint}`;
  }

  private drawSelection() {
    const g = this.selLayer;
    g.clear();
    const u = this.sel === null ? undefined : this.scn.units[this.sel];
    if (!u) return;
    const size = this.host.hexSize;
    const c = hexCenter(offsetToAxial({ col: u.hex[0], row: u.hex[1] }), size);
    const pts = hexCorners(c, size * 0.96).flatMap((p) => [p.x, p.y]);
    g.poly(pts).fill({ color: SELECT_COLOR, alpha: 0.12 }).stroke({ width: 5, color: SELECT_COLOR });
  }

  private drawIssues(view: ScenarioView) {
    const g = this.issuesLayer;
    g.clear();
    const size = this.host.hexSize;
    const list = document.getElementById("panel")!;
    const hexes: Off[] = [];
    for (const i of view.issues) {
      if (Array.isArray(i.hex)) hexes.push(i.hex as Off);
      else if (typeof i.unit === "number" && this.scn.units[i.unit]) hexes.push(this.scn.units[i.unit]!.hex);
    }
    for (const [col, row] of hexes) {
      const c = hexCenter(offsetToAxial({ col, row }), size);
      g.poly(hexCorners(c, size * 0.9).flatMap((p) => [p.x, p.y])).stroke({ width: 4, color: ISSUE_COLOR });
    }
    list.style.display = "block";
    list.innerHTML = view.issues.length
      ? `<p class="bad">${this.t("ui.validation.problems")}: ${view.issues.length}</p><ul>${view.issues.map((i) => this.issueHtml(i)).join("")}</ul>`
      : `<p class="ok">${this.t("ui.validation.ok")}</p>`;
  }

  private issueHtml(i: Record<string, unknown>) {
    const where = Array.isArray(i.hex) ? ` [${(i.hex as number[]).join(", ")}]` : "";
    const { kind, ...rest } = i;
    const detail = Object.keys(rest).length ? ` <span class="muted">${esc(JSON.stringify(rest))}</span>` : "";
    return `<li>${esc(this.t(`issue.${String(kind)}`, String(kind)))}${where}${detail}</li>`;
  }

  /** R-UI-01: the selected unit's fields; every change is one undo step. */
  private renderProps() {
    const i = this.sel;
    const u = i === null ? undefined : this.scn.units[i];
    if (i === null || !u) {
      this.props.style.display = "none";
      this.props.innerHTML = "";
      return;
    }
    const opt = (v: string, label: string, sel: boolean) => `<option value="${esc(v)}"${sel ? " selected" : ""}>${esc(label)}</option>`;
    const row = (field: string, input: string, extra = "") =>
      `<tr><td><label for="ep-${field}">${esc(this.t(`editor.field.${field}`))}</label></td><td>${input}${extra}</td></tr>`;
    const num = (field: string, min: number, max: number, extra = "") =>
      row(field, `<input type="number" id="ep-${field}" data-kind="int" min="${min}" max="${max}" value="${esc(u[field])}">`, extra);
    const text = (field: string, list?: string[], extra = "") =>
      row(
        field,
        `<input type="text" id="ep-${field}" data-kind="text" value="${esc(u[field])}"${list ? ` list="ep-${field}-list"` : ""}>` +
          (list ? `<datalist id="ep-${field}-list">${list.map((v) => `<option value="${esc(v)}">`).join("")}</datalist>` : ""),
        extra,
      );
    const resolved = (key: unknown) => {
      if (typeof key !== "string" || !key) return "";
      const r = this.ru[key] ?? this.ru[`formation.${key}`];
      return `<div class="ep-resolved ${r ? "muted" : "bad"}">${esc(r ?? this.t("editor.no_text"))}</div>`;
    };
    const uniq = (f: string) => [...new Set(this.scn.units.map((x) => x[f]).filter((v): v is string => typeof v === "string"))].sort();
    const ter = terrainAt(this.map, u.hex);
    const maxEntr = this.data.terrains.find((t) => t.id === ter?.terrain)?.max_entrench ?? 9;
    const nations = nationsOf(this.scn);
    const bases = ((this.scn.offmap_bases as { id: string }[] | undefined) ?? []).map((b) => b.id);
    const confirmed = u.confirmed === true ? "true" : u.confirmed === false ? "false" : "";
    const own = this.issues.filter((x) => x.unit === i);
    const classes = this.data.allClasses.includes(u.class) ? this.data.allClasses : [u.class, ...this.data.allClasses];
    this.props.style.display = "block";
    this.props.innerHTML = `
      <div class="ep-head"><b>${esc(this.unitLabel(u))}</b> <span class="muted">#${i} · [${u.hex[0]}, ${u.hex[1]}]</span>
        <button id="ep-close" title="Esc">×</button></div>
      <p class="muted ep-hint">${esc(this.t(this.pending ? "editor.hint.duplicate" : "editor.hint.move"))}</p>
      <table>
        ${row("class", `<select id="ep-class" data-kind="select-text">${classes.map((c) => opt(c, this.t(`unit.${c}`, c), c === u.class)).join("")}</select>`)}
        ${row("side", `<select id="ep-side" data-kind="select-int">${this.scn.sides.map((s) => opt(String(s.id), this.t(`side.${s.key}`, s.key), s.id === u.side)).join("")}</select>`)}
        ${row("nation", `<select id="ep-nation" data-kind="select-text">${opt("", this.t("ui.nobody"), !u.nation)}${nations.map((n) => opt(n, this.t(`nation.${n}`, n), n === u.nation)).join("")}</select>`)}
        ${num("strength", 1, 10, ` <span class="muted">${esc(this.t("editor.default_10"))}</span>`)}
        ${num("morale_pct", 0, 100)}
        ${num("exp", 0, 300)}
        ${num("entrenchment", 0, maxEntr, ` <span class="muted">≤ ${maxEntr}</span>`)}
        ${num("supply", 0, 10)}
        ${u.class === "hq" || u.hq_rating != null ? num("hq_rating", 5, 9) : ""}
        ${text("name", Object.keys(this.ru).filter((k) => k.startsWith("formation.")), resolved(u.name))}
        ${text("formation", uniq("formation"))}
        ${text("model", uniq("model"))}
        ${bases.length || u.offmap_base ? row("offmap_base", `<select id="ep-offmap_base" data-kind="select-text">${opt("", this.t("ui.nobody"), !u.offmap_base)}${bases.map((b) => opt(b, b, b === u.offmap_base)).join("")}</select>`) : ""}
        ${row("when", `<input type="text" id="ep-when" data-kind="when" placeholder='{"option": "value"}' value="${esc(u.when ? JSON.stringify(u.when) : "")}">`, `<div id="ep-when-bad" class="bad" hidden>${esc(this.t("editor.when_bad"))}</div>`)}
        ${row("confirmed", `<select id="ep-confirmed" data-kind="bool">${opt("", this.t("ui.nobody"), confirmed === "")}${opt("true", this.t("editor.yes"), confirmed === "true")}${opt("false", this.t("editor.no"), confirmed === "false")}</select>`)}
        ${text("source")}
        ${text("_comment")}
      </table>
      ${own.length ? `<p class="bad">${esc(this.t("editor.unit_issues"))}</p><ul>${own.map((x) => this.issueHtml(x)).join("")}</ul>` : ""}
      <div class="ep-actions"><button id="ep-dup">${esc(this.t("editor.duplicate"))}</button> <button id="ep-del">${esc(this.t("editor.delete"))}</button></div>`;
    document.getElementById("ep-close")!.onclick = () => this.select(null);
    document.getElementById("ep-dup")!.onclick = () => {
      this.pending = this.pending ? null : "duplicate";
      this.redraw();
    };
    document.getElementById("ep-del")!.onclick = () => void this.deleteSelected();
    for (const el of this.props.querySelectorAll<HTMLInputElement | HTMLSelectElement>("[data-kind]")) {
      el.onchange = () => void this.fieldChanged(i, el.id.slice(3), el.dataset.kind as FieldKind | "when", el.value);
    }
  }

  private fieldChanged(i: number, field: string, kind: FieldKind | "when", raw: string) {
    let value: unknown;
    const v = raw.trim();
    switch (kind) {
      case "int":
      case "select-int":
        value = v === "" ? undefined : Number(v);
        if (value !== undefined && !Number.isInteger(value)) return this.status(this.t("editor.rejected").replace("{error}", raw));
        break;
      case "bool":
        value = v === "" ? undefined : v === "true";
        break;
      case "when": {
        const w = parseWhen(v);
        const bad = document.getElementById("ep-when-bad");
        if (!w.ok) {
          if (bad) bad.hidden = false;
          return;
        }
        value = w.value;
        break;
      }
      default:
        value = v;
    }
    return this.edit(() => updateUnit(this.scn, i, field, value));
  }

  /** The toolbar's side lists follow the sides' keys (the «Стороны» tab may rename one). */
  private sideNames() {
    for (const id of ["ed-side", "ed-owner"]) {
      for (const o of document.querySelectorAll<HTMLOptionElement>(`#${id} option`)) {
        const s = o.value === "none" ? undefined : this.scn.sides.find((x) => String(x.id) === o.value);
        if (s) o.textContent = this.t(`side.${s.key}`, s.key);
      }
    }
  }

  /** Stage 6 step 3: the scenario panel — «Свойства» (scenario.json fields) and «Стороны». */
  private renderScn() {
    const p = this.scnPanel;
    if (!this.scnTab) {
      p.style.display = "none";
      p.innerHTML = "";
      return;
    }
    const tab = (id: "props" | "sides") =>
      `<button type="button" class="es-tab${this.scnTab === id ? " on" : ""}" id="es-tab-${id}" aria-pressed="${this.scnTab === id}">${esc(this.t(`editor.scn.tab_${id}`))}</button>`;
    const sideKeys = Object.keys(this.ru)
      .filter((k) => /^side\.[a-z0-9_]+$/.test(k))
      .map((k) => k.slice(5));
    const body = this.scnTab === "props" ? propertiesHtml(this.scn, this.ru) : sidesHtml(this.scn, this.ru, { keys: sideKeys, classes: this.data.allClasses, flagBook: this.data.flagBook ?? {} });
    // Keep the scroll position over a re-render (each change re-renders the panel).
    const scroll = p.scrollTop;
    p.style.display = "block";
    p.innerHTML = `<div class="ep-head"><b>${esc(this.t("editor.scn.title"))}</b> <span class="muted">${esc(this.scenarioId)}</span><button id="es-close" title="Esc">×</button></div>
      <div class="es-tabs">${tab("props")}${tab("sides")}</div><div class="es-body es-${this.scnTab}">${body}</div>`;
    p.scrollTop = scroll;
    document.getElementById("es-close")!.onclick = () => this.openScn(null);
    document.getElementById("es-tab-props")!.onclick = () => this.openScn("props");
    document.getElementById("es-tab-sides")!.onclick = () => this.openScn("sides");
    if (this.scnTab === "props") {
      for (const el of p.querySelectorAll<HTMLInputElement>("[data-path]")) {
        el.onchange = () => {
          const path = el.dataset.path!.split(".");
          const f = PROPERTY_FIELDS.find((x) => x.path.join(".") === el.dataset.path)!;
          const v = parseField(el.value, f);
          if (!v.ok) return this.status(this.t("editor.rejected").replace("{error}", `${el.dataset.path}: ${el.value}`));
          void this.edit(() => setPath(this.scn, path, v.value));
        };
      }
      return;
    }
    for (const box of p.querySelectorAll<HTMLElement>("fieldset[data-side]")) this.wireSide(box, Number(box.dataset.side));
  }

  private openScn(tab: "props" | "sides" | null) {
    this.scnTab = tab;
    if (tab) this.select(null);
    this.redraw();
  }

  /** The «Стороны» inputs of one side: each change is one undo step. */
  private wireSide(box: HTMLElement, i: number) {
    const side = () => this.scn.sides[i]!;
    const q = <T extends HTMLElement>(s: string) => [...box.querySelectorAll<T>(s)];
    const color = () => (typeof side().color === "string" ? (side().color as string) : "#8a8478");
    const flag = () => flagEdit(side().flag, color(), this.data.flagBook ?? {});
    const setFlag = (change: (f: FlagEdit) => void) =>
      void this.edit(() => {
        const f = flag();
        change(f);
        setSideField(this.scn, i, "flag", flagValue(f));
      });
    for (const el of q<HTMLInputElement>("[data-key]")) {
      el.onchange = () => {
        const key = el.value.trim();
        if (!/^[a-z0-9_]{1,32}$/.test(key)) return this.status(this.t("editor.rejected").replace("{error}", key));
        void this.edit(() => {
          if (!renameSide(this.scn, this.briefing ?? null, i, key)) this.status(this.t("editor.side.key_taken").replace("{key}", key));
        });
      };
    }
    for (const el of q<HTMLInputElement>("[data-color]")) el.onchange = () => void this.edit(() => setSideField(this.scn, i, "color", el.value));
    for (const el of q<HTMLSelectElement>("[data-facing]")) el.onchange = () => void this.edit(() => setSideField(this.scn, i, "facing", el.value));
    for (const el of q<HTMLInputElement>("[data-stripe]")) {
      el.onchange = () => {
        const j = Number(el.dataset.stripe);
        if (el.dataset.part === "color") return setFlag((f) => (f.stripes[j]![0] = el.value));
        const share = Number(el.value);
        if (!(share > 0)) return this.status(this.t("editor.rejected").replace("{error}", el.value));
        setFlag((f) => (f.stripes[j]![1] = share));
      };
    }
    for (const el of q<HTMLButtonElement>("[data-stripe-del]")) el.onclick = () => setFlag((f) => void f.stripes.splice(Number(el.dataset.stripeDel), 1));
    for (const el of q<HTMLButtonElement>("[data-stripe-add]")) el.onclick = () => setFlag((f) => void f.stripes.push(["#ffffff", 0.33]));
    for (const el of q<HTMLInputElement>("[data-vertical]")) el.onchange = () => setFlag((f) => (f.vertical = el.checked));
    for (const el of q<HTMLInputElement>("[data-num]")) {
      el.onchange = () => {
        const f = SIDE_NUMBERS.find((x) => x.field === el.dataset.num)!;
        const v = parseField(el.value, f);
        if (!v.ok) return this.status(this.t("editor.rejected").replace("{error}", `${f.field}: ${el.value}`));
        void this.edit(() => setSideField(this.scn, i, f.field, v.value));
      };
    }
    for (const el of q<HTMLSelectElement>("[data-tech]")) el.onchange = () => void this.edit(() => setTech(this.scn, i, el.dataset.tech!, Number(el.value)));
    for (const el of q<HTMLInputElement>("[data-night]")) el.onchange = () => void this.edit(() => setNightCombat(this.scn, i, el.dataset.night!, el.checked));
  }

  /** Stage 6 step 3, «Новый сценарий»: from a mapgen map folder or a copy, made by the dev server, then opened. */
  private async newScenario() {
    if (this.dirty()) return this.status(this.t("editor.package.save_first"));
    let ids: string[] = [];
    try {
      ids = JSON.parse(await (await fetch("/__editor/scenarios")).text()) as string[];
    } catch {
      ids = [this.scenarioId];
    }
    const sideKeys = Object.keys(this.ru)
      .filter((k) => /^side\.[a-z0-9_]+$/.test(k))
      .map((k) => k.slice(5));
    const opt = (v: string, label: string, sel = false) => `<option value="${esc(v)}"${sel ? " selected" : ""}>${esc(label)}</option>`;
    const keys = sideKeys.map((k) => opt(k, `${this.t(`side.${k}`)} (${k})`)).join("");
    const modal = document.getElementById("modal")!;
    const box = modal.querySelector(".panel")!;
    box.innerHTML = `<h2>${esc(this.t("editor.new.title"))}</h2>
      <form id="en-form" class="en-form" novalidate>
        <label>${esc(this.t("editor.new.id"))} <input type="text" id="en-id" pattern="[a-z0-9_]{1,64}" required></label>
        <label>${esc(this.t("editor.new.name_ru"))} <input type="text" id="en-name-ru" required></label>
        <label>${esc(this.t("editor.new.name_en"))} <input type="text" id="en-name-en"></label>
        <fieldset><legend>${esc(this.t("editor.new.source"))}</legend>
          <label class="es-check"><input type="radio" name="en-from" value="map" checked> ${esc(this.t("editor.new.from_map"))}</label>
          <label class="es-check"><input type="radio" name="en-from" value="copy"> ${esc(this.t("editor.new.from_copy"))}</label>
          <div id="en-map">
            <label>${esc(this.t("editor.new.dir"))} <input type="text" id="en-dir" placeholder="/path/to/mapgen-out"></label>
            <label>${esc(this.t("editor.new.date"))} <input type="date" id="en-date"></label>
            <label>${esc(this.t("editor.new.side0"))} <select id="en-side0">${keys}</select></label>
            <label>${esc(this.t("editor.new.side1"))} <select id="en-side1">${keys}</select></label>
          </div>
          <div id="en-copy" hidden><label>${esc(this.t("editor.new.copy_of"))} <select id="en-copy-of">${ids.map((id) => opt(id, id, id === this.scenarioId)).join("")}</select></label></div>
        </fieldset>
        <p class="help muted">${esc(this.t("editor.new.help"))}</p>
        <div id="en-error" class="bad"></div>
        <div class="menu"><button type="submit" id="en-create">${esc(this.t("editor.new.create"))}</button><button type="button" id="en-cancel">${esc(this.t("ui.cancel"))}</button></div>
      </form>`;
    modal.style.display = "flex";
    const val = (id: string) => (document.getElementById(id) as HTMLInputElement | HTMLSelectElement).value;
    const side1 = document.getElementById("en-side1") as HTMLSelectElement;
    if (side1.options.length > 1) side1.selectedIndex = 1;
    const mode = () => (document.querySelector<HTMLInputElement>('input[name="en-from"]:checked')?.value === "copy" ? "copy" : "map");
    for (const r of document.querySelectorAll<HTMLInputElement>('input[name="en-from"]')) {
      r.onchange = () => {
        document.getElementById("en-map")!.hidden = mode() !== "map";
        document.getElementById("en-copy")!.hidden = mode() !== "copy";
      };
    }
    const close = () => (modal.style.display = "none");
    document.getElementById("en-cancel")!.onclick = close;
    const error = (text: string) => (document.getElementById("en-error")!.textContent = text);
    (document.getElementById("en-form") as HTMLFormElement).onsubmit = async (e) => {
      e.preventDefault();
      const spec: NewScenarioSpec = {
        id: val("en-id").trim(),
        name: { ru: val("en-name-ru"), en: val("en-name-en") },
        from: mode() === "map" ? { kind: "map", dir: val("en-dir").trim() } : { kind: "copy", scenario: val("en-copy-of") },
        ...(mode() === "map" ? { startDate: val("en-date"), sides: [val("en-side0"), val("en-side1")] as [string, string] } : {}),
      };
      const bad = specProblems(spec);
      if (bad.length) return error(bad.map((b) => this.t(`editor.new.bad.${b}`)).join(" "));
      const r = await fetch("/__editor/new", { method: "POST", body: JSON.stringify(spec) });
      if (r.status === 409) return error(this.t("editor.new.exists").replace("{id}", spec.id));
      if (!r.ok) return error(this.t("editor.new.failed").replace("{error}", await r.text()));
      close();
      clearSession(this.data.session, spec.id);
      location.assign(pageUrl({ mode: "edit", scenario: spec.id }));
    };
    document.getElementById("en-id")!.focus();
  }

  private async save(): Promise<boolean> {
    try {
      const files: [DocFile, unknown][] = [
        ["map.json", this.map],
        ["scenario.json", this.scn],
        ["events.json", this.events],
        ["briefing.json", this.briefing],
      ];
      for (const [file, doc] of files) {
        // Stage 6 step 3: the map, events and briefing only when the editor changed them — the files keep their
        // bytes otherwise (a rewritten map.json turns `5.0` into `5`, and the baked tiles' fingerprint no longer matches).
        const text = JSON.stringify(doc);
        if (file !== "scenario.json") {
          if (doc === undefined || text === this.onDisk[file]) continue;
        }
        const r = await fetch(`/__editor/save?scenario=${this.scenarioId}&file=${file}`, { method: "POST", body: text });
        if (!r.ok) throw new Error(`${file}: ${await r.text()}`);
        this.onDisk[file] = text;
      }
      this.baseline = this.docs();
      clearSession(this.data.session, this.scenarioId);
      this.redraw();
      this.status(this.t("editor.saved"));
      return true;
    } catch (e) {
      this.status(String(e));
      return false;
    }
  }

  /** R-UI-01: the edited scenario in the game, without saving over the files. */
  private playtest() {
    if (this.issues.length) return this.status(this.t("editor.playtest_issues"));
    if (this.dirty() && !writeSession(this.data.session, this.scenarioId, this.sessionDocs())) {
      return this.status(this.t("editor.playtest_save_first"));
    }
    location.assign(pageUrl(playtestParams(this.scenarioId)));
  }

  /** Scenario package (designer 2026-12-05): the saved folder as a ZIP download. */
  private async exportPackage() {
    const core = this.host.packages;
    if (!core) return;
    if (this.dirty()) return this.status(this.t("editor.package.save_first"));
    try {
      const bytes = await exportScenario(fetchIO, core, ROOT, this.scenarioId);
      const name = `${this.scenarioId}.zip`;
      download(bytes, name);
      this.status(this.t("editor.package.exported").replace("{file}", name));
    } catch (e) {
      this.status(this.t("editor.package.export_failed").replace("{error}", e instanceof Error ? e.message : String(e)));
    }
  }

  /** Scenario package: checked in WASM before anything is written, then installed by the dev server and opened. */
  private async importPackage(file: File) {
    const core = this.host.packages;
    if (!core) return;
    if (this.dirty()) return this.status(this.t("editor.package.save_first"));
    try {
      const r = await openScenario(fetchIO, core, ROOT, new Uint8Array(await file.arrayBuffer()));
      if (!r.ok) return this.status(this.t("editor.package.refused").replace("{error}", r.error));
      if (r.warnings.length && !confirm(this.t("editor.package.warnings").replace("{id}", r.id).replace("{warnings}", r.warnings.join("\n")))) {
        return this.status(this.t("editor.package.cancelled"));
      }
      if ((await installScenario(fetchIO, r.id, r.files, false)) === "exists") {
        if (!confirm(this.t("editor.package.replace").replace("{id}", r.id))) return this.status(this.t("editor.package.cancelled"));
        await installScenario(fetchIO, r.id, r.files, true);
      }
      clearSession(this.data.session, r.id);
      location.assign(pageUrl({ mode: "edit", scenario: r.id }));
    } catch (e) {
      this.status(this.t("editor.package.refused").replace("{error}", e instanceof Error ? e.message : String(e)));
    }
  }

  /** The main menu; unsaved changes ask first (save / discard / cancel). */
  private leave() {
    const go = () => {
      clearSession(this.data.session, this.scenarioId);
      location.assign(pageUrl({ menu: "1" }));
    };
    if (!this.dirty()) return go();
    const modal = document.getElementById("modal")!;
    const box = modal.querySelector(".panel")!;
    box.innerHTML = `<p>${esc(this.t("editor.leave.text"))}</p>
      <div class="menu"><button id="ed-leave-save">${esc(this.t("editor.leave.save"))}</button>
      <button id="ed-leave-discard">${esc(this.t("editor.leave.discard"))}</button>
      <button id="ed-leave-cancel">${esc(this.t("ui.cancel"))}</button></div>`;
    modal.style.display = "flex";
    const close = () => (modal.style.display = "none");
    document.getElementById("ed-leave-save")!.onclick = async () => {
      close();
      if (await this.save()) go();
    };
    document.getElementById("ed-leave-discard")!.onclick = () => {
      close();
      go();
    };
    document.getElementById("ed-leave-cancel")!.onclick = close;
  }

  /** R-UI-01 reference underlay: a local image stretched over the map's bbox. */
  private async loadUnderlay(file: File, alpha: number) {
    const geo = this.map.geo;
    if (!geo?.size_km) return;
    const img = new Image();
    img.src = URL.createObjectURL(file);
    await img.decode();
    const s = new Sprite(Texture.from(img));
    const pxPerKm = this.host.hexSize / (geo.hex_km / SQRT3);
    s.position.set(-this.host.hexSize, (-this.host.hexSize * SQRT3) / 2);
    s.width = geo.size_km[0] * pxPerKm;
    s.height = geo.size_km[1] * pxPerKm;
    s.alpha = alpha;
    this.underlay?.destroy();
    this.underlay = s;
    await this.refresh();
  }

  /** Shows only the controls of the current tool (`data-tools`). */
  private showTools() {
    for (const el of document.querySelectorAll<HTMLElement>("#top [data-tools]")) {
      el.hidden = !el.dataset.tools!.split(" ").includes(this.tool) || (el.id === "ed-hq-wrap" && this.unitClass !== "hq");
    }
    this.hover.innerHTML = `<div class="muted">${esc(this.t(`editor.hint.${this.tool}`))}</div>`;
  }

  private toolbar() {
    const top = document.getElementById("top")!;
    top.classList.add("ed-top");
    const opt = (v: string, label: string, sel = false) => `<option value="${esc(v)}"${sel ? " selected" : ""}>${esc(label)}</option>`;
    const sides = this.scn.sides.map((s) => opt(String(s.id), this.t(`side.${s.key}`, s.key), s.id === this.side)).join("");
    const owners = this.scn.sides.map((s) => opt(String(s.id), this.t(`side.${s.key}`, s.key), s.id === this.owner)).join("");
    const geo = !!this.map.geo?.size_km;
    top.innerHTML = `
      <b>${esc(this.t("editor.title"))}</b>
      <select id="ed-tool">${TOOLS.map((t) => opt(t, this.t(`editor.tool.${t}`), t === this.tool)).join("")}</select>
      <select id="ed-edge" data-tools="edge" aria-label="${esc(this.t("editor.tool.edge"))}">${(["cycle", ...RIVER_RANKS, "rail", "river_bridge"] as const).map((edge) => opt(edge, this.t(`edge.${edge}`))).join("")}</select>
      <select id="ed-terrain" data-tools="terrain">${this.data.terrains.map((t) => opt(t.id, this.t(`terrain.${t.id}`, t.id), t.id === this.terrain)).join("")}</select>
      <label data-tools="terrain"><input type="checkbox" id="ed-pass"> ${esc(this.t("editor.pass"))}</label>
      <select id="ed-owner" data-tools="control">${owners}${opt("none", this.t("ui.nobody"))}</select>
      <select id="ed-side" data-tools="unit">${sides}</select>
      <select id="ed-class" data-tools="unit">${this.data.placeClasses.map((c) => opt(c, this.t(`unit.${c}`, c), c === this.unitClass)).join("")}</select>
      <label id="ed-hq-wrap" data-tools="unit">★ <input type="number" id="ed-hq" min="5" max="9" value="${this.hqRating}" style="width:3em"></label>
      ${geo ? `<label>${esc(this.t("editor.underlay"))} <input type="file" id="ed-under" accept="image/*"></label><input type="range" id="ed-alpha" min="0" max="1" step="0.05" value="0.5">` : ""}
      <button id="ed-undo" title="Ctrl+Z">↶</button><button id="ed-redo" title="Ctrl+Shift+Z">↷</button>
      <button id="ed-save">${esc(this.t("editor.save"))}<span id="ed-dirty" class="ed-dirty" title="${esc(this.t("editor.unsaved"))}" hidden> ●</span></button>
      <button id="ed-playtest">${esc(this.t("editor.playtest"))}</button>
      <button id="ed-scn-open">${esc(this.t("editor.scn.open"))}</button>
      <button id="ed-new">${esc(this.t("editor.new.open"))}</button>
      ${this.host.packages ? `<button id="ed-pkg-export">${esc(this.t("editor.package.export"))}</button><button id="ed-pkg-import">${esc(this.t("editor.package.import"))}</button><input type="file" id="ed-pkg-file" accept=".zip,application/zip" hidden>` : ""}
      <button id="ed-menu" title="Esc">${esc(this.t("ui.mm.to_main"))}</button>
      <span id="ed-status" class="muted"></span>`;
    const val = (id: string) => (document.getElementById(id) as HTMLInputElement | HTMLSelectElement).value;
    document.getElementById("ed-tool")!.onchange = () => {
      this.tool = val("ed-tool") as Tool;
      this.pending = null;
      this.showTools();
    };
    document.getElementById("ed-edge")!.onchange = () => (this.edgeBrush = val("ed-edge") as EdgeBrush);
    document.getElementById("ed-terrain")!.onchange = () => (this.terrain = val("ed-terrain"));
    document.getElementById("ed-pass")!.onchange = (e) => (this.pass = (e.target as HTMLInputElement).checked);
    document.getElementById("ed-owner")!.onchange = () => (this.owner = val("ed-owner") === "none" ? null : Number(val("ed-owner")));
    document.getElementById("ed-side")!.onchange = () => (this.side = Number(val("ed-side")));
    document.getElementById("ed-class")!.onchange = () => {
      this.unitClass = val("ed-class");
      this.showTools();
    };
    document.getElementById("ed-hq")!.onchange = () => (this.hqRating = Number(val("ed-hq")));
    document.getElementById("ed-undo")!.onclick = () => void this.step(this.undo, this.redo);
    document.getElementById("ed-redo")!.onclick = () => void this.step(this.redo, this.undo);
    document.getElementById("ed-save")!.onclick = () => void this.save();
    document.getElementById("ed-playtest")!.onclick = () => this.playtest();
    document.getElementById("ed-scn-open")!.onclick = () => this.openScn(this.scnTab ? null : "props");
    document.getElementById("ed-new")!.onclick = () => void this.newScenario();
    document.getElementById("ed-menu")!.onclick = () => this.leave();
    if (this.host.packages) {
      document.getElementById("ed-pkg-export")!.onclick = () => void this.exportPackage();
      const input = document.getElementById("ed-pkg-file") as HTMLInputElement;
      document.getElementById("ed-pkg-import")!.onclick = () => input.click();
      input.onchange = () => {
        const f = input.files?.[0];
        input.value = "";
        if (f) void this.importPackage(f);
      };
    }
    if (geo) {
      const alpha = () => Number(val("ed-alpha"));
      document.getElementById("ed-under")!.onchange = (e) => {
        const f = (e.target as HTMLInputElement).files?.[0];
        if (f) void this.loadUnderlay(f, alpha());
      };
      document.getElementById("ed-alpha")!.oninput = () => {
        if (this.underlay) this.underlay.alpha = alpha();
      };
    }
    this.showTools();
  }
}
