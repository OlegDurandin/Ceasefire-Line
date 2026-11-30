// Mobile tactical client, stage T2 (docs/tactical.md, T-UI-01/02, T-MODE-02):
// a separate Vite entry point (tactical.html), the desktop's PixiJS figure
// renderer, a portrait window (base 390 × 844). The player commands the
// attacker against the tactical AI. Mouse: click = tap, a second click on the
// same hex or target confirms, a long press or the right button opens the
// card; dragging the sheet down (or Esc) cancels. No Telegram wrapper (T3).
//
// URL: tactical.html?battle=tel_faher67&seed=N&lang=en&fast=1 (fast: no AI pauses).

import { Application, Assets, Container, type Texture } from "pixi.js";

import { ROOT } from "../paths";
import { parseFlag } from "../render/flag";
import init, { TacticalGame } from "../wasm-tactical/ceasefire_tactical_wasm.js";
import { cellAt, cellCenter, drawBoard, layout, type Layout } from "./board";
import { cancel, EMPTY, LONG_PRESS_MS, simpleAction, tap, toggleAssault, type Selection } from "./gestures";
import { forecastLines, hexCard, resultLines, t, topStrip, unitCard, unitName, type Locale } from "./text";
import type { BattleFile, BattleView, CallKind, ForecastView, MoveView, TacCommand, TacSprites, TargetView } from "./types";

const params = new URLSearchParams(location.search);
const BATTLE = params.get("battle") ?? "tel_faher67";
const LANG = params.get("lang") ?? "ru";
const FAST = params.get("fast") === "1";

const $ = (id: string) => document.getElementById(id)!;
const text = (url: string) =>
  fetch(url).then((r) => {
    if (!r.ok) throw new Error(`${url}: ${r.status}`);
    return r.text();
  });
const data = (p: string) => text(`${ROOT}data/${p}`);
const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);

async function boot() {
  const [ruText, langText, rules, terrain, units, tech, tactical, battleText, spritesText, minisText] = await Promise.all([
    data("tactical/locale/ru.json"),
    LANG === "ru" ? Promise.resolve(null) : data(`tactical/locale/${LANG}.json`).catch(() => null),
    data("rules.json"),
    data("terrain.json"),
    data("units.json"),
    data("tech.json"),
    data("tactical.json"),
    data(`tactical/${BATTLE}/battle.json`),
    data("tactical/sprites.json"),
    text(`${ROOT}assets/units_minis/manifest.json`).catch(() => "[]"),
  ]);
  const loc: Locale = { ...(JSON.parse(ruText) as Locale), ...(langText ? (JSON.parse(langText) as Locale) : {}) };
  document.documentElement.lang = LANG;
  document.title = t(loc, "tac.ui.title");
  const battle = JSON.parse(battleText) as BattleFile;
  // T-SCALE-01: the generated map; without it the battle keeps the synthetic one.
  const mapText = battle.map ? await data(`tactical/${BATTLE}/${battle.map}`).catch(() => "") : "";
  const sprites = JSON.parse(spritesText) as TacSprites;
  const minis = new Map((JSON.parse(minisText) as { id: string; anchor: [number, number] }[]).map((m) => [m.id, m.anchor]));
  await init();
  const seed = BigInt(params.get("seed") ?? String(battle.seed));
  const newGame = () => new TacticalGame(rules, terrain, units, tech, tactical, battleText, mapText, seed);
  let game = newGame();
  const player = "attacker" as const;

  // PixiJS on the map area.
  const host = $("map");
  const app = new Application();
  await app.init({ resizeTo: host, backgroundAlpha: 0, antialias: true });
  host.appendChild(app.canvas);
  const flags = [parseFlag(sprites.sides.attacker.flag), parseFlag(sprites.sides.defender.flag)];
  const textures = new Map<number, Texture | null>();
  const anchors = new Map<number, [number, number]>();
  const textureCache = new Map<string, Texture | null>();
  const keyNames = new Map(battle.key_points.map((k) => [`${k.cell[0]},${k.cell[1]}`, t(loc, k.name)]));
  const sources = new Map<string, { source: string; confirmed: boolean }>(battle.units.map((u) => [u.name, u]));

  let view: BattleView = JSON.parse(game.view()) as BattleView;
  let sel: Selection = { ...EMPTY };
  let moves: MoveView[] = [];
  let targets: TargetView[] = [];
  let forecast: ForecastView | null = null;
  let card: string[] | null = null;
  let message = "";
  let busy = false;
  const aiTime = { maxStep: 0, turns: new Map<number, number>() };
  let lay: Layout = layout(view.cols, view.rows, host.clientWidth, host.clientHeight);
  let layer: Container | null = null;

  async function loadTextures() {
    for (const u of view.units) {
      if (textures.has(u.id)) continue;
      const side = sprites.sides[u.role];
      const id = sprites.kinds[u.role]?.[u.kind];
      if (!id) {
        textures.set(u.id, null);
        continue;
      }
      const url = `${ROOT}assets/units_minis/${side.folder}/${id}.png`;
      if (!textureCache.has(url)) textureCache.set(url, await Assets.load<Texture>(url).catch(() => null));
      textures.set(u.id, textureCache.get(url) ?? null);
      anchors.set(u.id, minis.get(id) ?? [0.5, 0.88]);
    }
  }

  const unitById = (id: number | null) => view.units.find((u) => u.id === id) ?? null;

  function refreshOptions() {
    const u = unitById(sel.unit);
    moves = u && game.playerToAct() ? (JSON.parse(game.moves(u.id)) as MoveView[]) : [];
    targets = u && game.playerToAct() ? (JSON.parse(game.targets(u.id)) as TargetView[]) : [];
    forecast = null;
    if (u && sel.pending?.kind === "fire") forecast = JSON.parse(game.forecast(u.id, sel.pending.target, sel.pending.assault)) as ForecastView | null;
  }

  async function redraw() {
    view = JSON.parse(game.view()) as BattleView;
    await loadTextures();
    lay = layout(view.cols, view.rows, host.clientWidth, host.clientHeight);
    if (layer) {
      app.stage.removeChild(layer);
      layer.destroy({ children: true });
    }
    layer = drawBoard(view, lay, sprites, textures, anchors, flags, { selected: sel.unit, moves, targets, pending: sel.pending }, keyNames);
    app.stage.addChild(layer);
    const strip = topStrip(loc, view, battle, player);
    $("tb-turn").textContent = strip[0]!;
    $("tb-clock").textContent = strip[1]!;
    $("tb-score").textContent = strip[2]!;
    $("tb-calls").textContent = strip[3]!;
    renderSheet();
    if (view.result) showResult();
  }

  function callsLeft(kind: CallKind): number {
    const c = view.calls[0];
    const own = kind === "air" ? c.air : kind === "mortar" ? c.mortar : c.artillery;
    return own + c.any;
  }

  function renderSheet() {
    const body = $("sheet-body");
    const sheet = $("sheet");
    const parts: string[] = [];
    const u = unitById(sel.unit);
    const open = !!card || !!forecast;
    sheet.classList.toggle("open", open);
    if (view.result) {
      parts.push(`<div class="title">${esc(t(loc, "tac.ui.result.title"))}</div>`);
    } else if (!game.playerToAct()) {
      parts.push(`<div class="title" id="sh-enemy">${esc(t(loc, "tac.ui.enemy_activation"))}</div>`);
    } else if (!u) {
      parts.push(`<div class="title">${esc(t(loc, "tac.ui.your_activation"))}</div><div class="hint">${esc(t(loc, "tac.ui.select_unit"))}</div>`);
      parts.push(`<div class="row"><button id="act-pass">${esc(t(loc, "tac.ui.pass"))}</button><button id="act-resign">${esc(t(loc, "tac.ui.resign"))}</button></div>`);
    } else {
      parts.push(`<div class="title" id="sh-unit">${esc(unitName(loc, u))} · ${esc(t(loc, "tac.ui.card.steps", { s: u.steps }))}</div>`);
      let hint = "";
      if (sel.supportMode) hint = t(loc, "tac.ui.support.pick_target");
      if (sel.pending) hint = t(loc, "tac.ui.tap_again");
      if (sel.pending?.kind === "move") hint = `${t(loc, "tac.ui.forecast.move", { n: sel.pending.path.length })} · ${hint}`;
      if (sel.support) hint = `${t(loc, `tac.ui.support.${sel.support.kind}`)} ✓ ${hint}`;
      if (hint) parts.push(`<div class="hint" id="sh-hint">${esc(hint)}</div>`);
      if (forecast) {
        parts.push(`<div class="title">${esc(t(loc, "tac.ui.forecast"))}</div><div class="lines" id="sh-forecast">${forecastLines(loc, forecast).map((l) => `<div>${esc(l)}</div>`).join("")}</div>`);
      }
      const row: string[] = [];
      if (sel.pending?.kind === "fire") {
        const tv = targets.find((x) => x.id === (sel.pending as { target: number }).target);
        if (tv?.fire && tv.assault) row.push(`<button id="act-toggle" class="${sel.pending.assault ? "on" : ""}">${esc(t(loc, "tac.ui.action.assault"))}</button>`);
      }
      row.push(`<button id="act-overwatch" ${u.suppressed ? "disabled" : ""}>${esc(t(loc, "tac.ui.action.overwatch"))}</button>`);
      row.push(`<button id="act-entrench">${esc(t(loc, "tac.ui.action.entrench"))}</button>`);
      row.push(`<button id="act-wait">${esc(t(loc, "tac.ui.action.wait"))}</button>`);
      const support: string[] = [];
      for (const k of ["artillery", "smoke", "mortar", "air"] as CallKind[]) {
        const n = callsLeft(k);
        const on = sel.supportMode === k ? "on" : "";
        support.push(`<button id="sup-${k}" class="${on}" ${n > 0 && !sel.support ? "" : "disabled"}>${esc(t(loc, `tac.ui.support.${k}`))} ${n}</button>`);
      }
      parts.push(`<div class="row">${row.join("")}</div><div class="row">${support.join("")}<button id="act-cancel">✕</button></div>`);
    }
    if (card) parts.push(`<div class="lines" id="sh-card">${card.map((l, i) => `<div${i === 0 ? ' class="title"' : ""}>${esc(l)}</div>`).join("")}</div>`);
    if (message) parts.push(`<div class="hint" style="color: var(--bad)">${esc(message)}</div>`);
    body.innerHTML = parts.join("");
    const on = (id: string, f: () => void) => document.getElementById(id)?.addEventListener("click", f);
    on("act-pass", () => void send({ type: "pass" }));
    on("act-resign", () => {
      if (FAST || confirm(t(loc, "tac.ui.resign_confirm"))) {
        game.resign();
        void redraw();
      }
    });
    on("act-overwatch", () => void send(simpleAction(sel, "overwatch")));
    on("act-entrench", () => void send(simpleAction(sel, "entrench")));
    on("act-wait", () => void send(simpleAction(sel, "wait")));
    on("act-cancel", () => doCancel());
    on("act-toggle", () => {
      sel = toggleAssault(sel, targets);
      refreshOptions();
      void redraw();
    });
    for (const k of ["artillery", "smoke", "mortar", "air"] as CallKind[]) {
      on(`sup-${k}`, () => {
        sel = { ...sel, supportMode: sel.supportMode === k ? null : k, pending: null };
        refreshOptions();
        void redraw();
      });
    }
  }

  function doCancel() {
    sel = cancel(sel);
    card = null;
    message = "";
    refreshOptions();
    void redraw();
  }

  async function send(cmd: TacCommand | null) {
    if (!cmd || busy) return;
    message = "";
    try {
      game.apply(JSON.stringify(cmd));
    } catch (e) {
      message = String(e instanceof Error ? e.message : e);
      await redraw();
      return;
    }
    sel = { ...EMPTY };
    card = null;
    refreshOptions();
    await redraw();
    await enemy();
  }

  /** The AI's activations until the player's turn comes back (T-TURN-01). */
  async function enemy() {
    busy = true;
    try {
      while (!view.result && !game.playerToAct()) {
        const t0 = performance.now();
        game.aiStep();
        const dt = performance.now() - t0;
        // T-TECH-01 budget: an AI turn < 0.3 s (read by the e2e check).
        aiTime.maxStep = Math.max(aiTime.maxStep, dt);
        aiTime.turns.set(view.turn, (aiTime.turns.get(view.turn) ?? 0) + dt);
        await redraw();
        if (!FAST) await new Promise((r) => setTimeout(r, 280));
      }
    } finally {
      busy = false;
    }
    refreshOptions();
    await redraw();
  }

  function showCard(col: number, row: number) {
    const u = view.units.find((x) => x.on_map && x.col === col && x.row === row);
    const c = view.cells.find((x) => x.col === col && x.row === row);
    card = u ? unitCard(loc, u, u.name ? (sources.get(u.name) ?? null) : null) : c ? hexCard(loc, c, battle) : null;
    void redraw();
  }

  function onTap(col: number, row: number) {
    if (busy || view.result || !game.playerToAct()) return;
    card = null;
    message = "";
    const u = view.units.find((x) => x.on_map && x.col === col && x.row === row);
    const before = sel.unit;
    const r = tap(sel, { col, row, unit: u?.id ?? null, own: u?.role === player }, { ready: (id) => !unitById(id)?.activated, moves, targets });
    sel = r.sel;
    if (r.command) return void send(r.command);
    if (u?.role === player && u.activated) message = t(loc, "tac.ui.unit_spent");
    if (sel.unit !== before || sel.pending || sel.unit === null) refreshOptions();
    void redraw();
  }

  // Pointer: tap, long press, right button (T-UI-02 with a mouse).
  let down: { x: number; y: number; t: number; button: number } | null = null;
  app.canvas.addEventListener("contextmenu", (e) => e.preventDefault());
  app.canvas.addEventListener("pointerdown", (e) => {
    down = { x: e.offsetX, y: e.offsetY, t: performance.now(), button: e.button };
  });
  app.canvas.addEventListener("pointerup", (e) => {
    if (!down) return;
    const long = down.button === 2 || performance.now() - down.t >= LONG_PRESS_MS;
    const hit = cellAt(lay, e.offsetX, e.offsetY, view.cols, view.rows);
    down = null;
    if (!hit) return;
    if (long) showCard(hit.col, hit.row);
    else onTap(hit.col, hit.row);
  });
  // Swipe the sheet down: cancel.
  let sheetY: number | null = null;
  $("sheet").addEventListener("pointerdown", (e) => {
    sheetY = e.clientY;
  });
  window.addEventListener("pointerup", (e) => {
    if (sheetY !== null && e.clientY - sheetY > 40) doCancel();
    sheetY = null;
  });
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") doCancel();
  });
  window.addEventListener("resize", () => void redraw());

  // Briefing, reference, result.
  const show = (id: string, on: boolean) => ($(id).style.display = on ? "flex" : "none");
  $("br-title").textContent = t(loc, battle.title);
  $("br-text").textContent = t(loc, battle.briefing);
  const att = battle.sides.find((s) => s.role === player);
  $("br-side").textContent = t(loc, "tac.ui.play_as", { side: att ? t(loc, att.name) : "" });
  $("br-start").textContent = t(loc, "tac.ui.start");
  $("br-reference").textContent = t(loc, "tac.ui.reference");
  $("ref-title").textContent = t(loc, battle.title);
  $("ref-text").textContent = t(loc, battle.reference);
  $("ref-close").textContent = t(loc, "tac.ui.close");
  $("res-reference").textContent = t(loc, "tac.ui.reference");
  $("res-again").textContent = t(loc, "tac.ui.result.again");
  $("br-start").addEventListener("click", () => show("briefing", false));
  $("br-reference").addEventListener("click", () => show("reference", true));
  $("res-reference").addEventListener("click", () => show("reference", true));
  $("ref-close").addEventListener("click", () => show("reference", false));
  $("res-again").addEventListener("click", () => {
    game.free();
    game = newGame();
    sel = { ...EMPTY };
    card = null;
    show("result", false);
    textures.clear();
    refreshOptions();
    void redraw();
  });
  function showResult() {
    if (!view.result) return;
    const lines = resultLines(loc, view.result);
    $("res-title").textContent = lines[0]!;
    $("res-lines").innerHTML = lines
      .slice(1)
      .map((l) => `<p>${esc(l)}</p>`)
      .join("");
    show("result", true);
  }
  show("briefing", true);
  refreshOptions();
  await redraw();

  // Dev hook for the e2e check (client/e2e/tactical.mjs): the state and screen positions.
  (window as unknown as { __tac: unknown }).__tac = {
    view: () => JSON.parse(game.view()) as BattleView,
    moves: (id: number) => JSON.parse(game.moves(id)) as MoveView[],
    targets: (id: number) => JSON.parse(game.targets(id)) as TargetView[],
    playerToAct: () => game.playerToAct(),
    busy: () => busy,
    aiTime: () => ({ maxStepMs: aiTime.maxStep, maxTurnMs: Math.max(0, ...aiTime.turns.values()) }),
    log: () => game.log(),
    /** Client coordinates of a cell's centre. */
    at: (col: number, row: number) => {
      const p = cellCenter(lay, col, row);
      const r = app.canvas.getBoundingClientRect();
      return { x: r.left + p.x, y: r.top + p.y };
    },
  };
}

boot().catch((e: unknown) => {
  document.body.innerHTML = `<pre style="color:#e08a7a;padding:12px">${String(e)}</pre>`;
  console.error(e);
});
