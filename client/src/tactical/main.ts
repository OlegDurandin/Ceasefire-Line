// Mobile tactical client (docs/tactical.md, T-UI-01/02, T-MODE-02): a
// separate Vite entry point (tactical.html), a portrait window (base
// 390 × 844). The player commands the attacker against the tactical AI.
//
// Readability redesign (2026-11-30, T3 part 1): finger-sized hexes (≥ 56 px
// across) on a map that pans (drag) and zooms (pinch, wheel) and starts
// framed on the player's units and the nearest key point, with «Вся карта»;
// the needed place (entry band, selected unit and target) kept above the
// sheet. The top strip in plain words (turn and clock, «Точки: 0 из 3 · до
// 20:00»; the score with its explanation behind «i»); the bottom sheet says
// what to do next, shows the selected unit, big action buttons and support
// calls with the number left, «Подтвердить» for a pending path, fire or call
// (a second tap still confirms); a first-time coach inside the sheet. Mouse: click = tap, a long press or the right button opens the
// card; dragging the sheet down (or Esc) cancels.
//
// T3 (2026-12-01): fingers — a long press opens the card while the finger is
// still down, the sheet follows a swipe down and cancels; the Telegram Mini
// App shell (telegram.ts, T-UI-03): MainButton «Закончить активацию» /
// «Закончить ход» (and «Подтвердить» for a pending order), BackButton back to
// the sheet or the battle menu (the briefing), haptics, the panels' light or
// dark theme, the unfinished battle saved after every order (save.ts: the
// seed and the player's commands, restored by replay). Inside Telegram the
// sheet and window buttons that MainButton or BackButton already give are
// hidden (designer's decision 2026-12-01; duplicateInTelegram).
//
// Phases and goals (designer's decisions 2026-12-06, after the T3 phone
// test): the turn is IGOUGO — the player's phase (every own unit acts once)
// and then the enemy's, played back with the camera on what the player sees;
// «Ваша фаза» / «Фаза противника» in the top bar and as a toast. The goal is
// always on top («Взять 2 из 3 точек к 20:00 · сейчас 0»), the briefing has
// a map of the objectives and how the score and the outcome are counted, the
// sheet's hint line names the next step (and selects its unit on a tap), and
// a six-step first-battle tutorial. MainButton: «Подтвердить» for a pending
// order, «Закончить действие юнита» with a unit selected, «Конец фазы» with
// nothing selected (confirmed if units have not acted). Saves carry the turn
// order: a save of alternating activations starts a new battle with a word.
//
// UI package P1 (audit and designer's decisions 2026-12-06): the top bar in
// one line where it fits («Ход 1/8 · 12:00», «⚑ 0 из 2 точек · к 20:00»);
// the sheet folded to ≤ 120 px (the unit, one line of what to do — or the
// tutorial's step — and three actions) and unfolded by a swipe up (support,
// the full card, the forecast's details; the long press's card); MainButton
// «Следующий батальон» → «Подтвердить» → «Конец фазы» (the early end in the
// sheet); the enemy phase's summary until a unit is selected, with «Показать
// ещё раз»; the forecast in words with big numbers and a red warning; an
// arrow at the map's edge to the nearest key point off screen; «Сдаться» and
// the tips switch in the battle menu.
//
// UI package P2 (designer's decisions 2026-12-06): without `?battle=` the page
// is the «Исторические бои» list (list-page.ts); the briefing has the sources
// in the player's language under «Подробнее» and «К списку боёв»; the result
// has the debrief — where the points came from, the key moments read from
// the battle's event journal, what happened in history — and the outcome is
// kept for the list's status (results.ts). «К цели» in the folded sheet with
// nothing selected brings the camera to the nearest key point not yet held.
//
// URL: tactical.html?battle=tel_faher67&seed=N&lang=en&fast=1 (fast: no AI pauses, no camera glides); tactical.html — the list.

import { Application, Assets, Container, type Texture } from "pixi.js";

import { ROOT } from "../paths";
import init, { TacticalGame } from "../wasm-tactical/ceasefire_tactical_wasm.js";
import { cellCenter, drawBoard, entryBand, hatchTexture, HEX, layout, makeLabels, pickCell, type Layout } from "./board";
import { boxOf, clampCam, ensureVisible, fitZoom, frame, lerpCam, pinch, placeClear, toScreen, toWorld, zoomAt, type Box, type Cam, type Point, type Zoom } from "./camera";
import { objectiveMapSvg } from "./briefmap";
import { coachStep, loadCoach, markDone, saveCoach, type CoachStep } from "./coach";
import { offsetToAxial } from "../hex";
import { cancel, EMPTY, LONG_PRESS_MS, simpleAction, tap, toggleAssault, type Selection } from "./gestures";
import { FLAG_ICON, INFO_ICON, SUPPORT_ICONS } from "./icons";
import {
  barGoal,
  barTurn,
  briefingBasics,
  briefingRules,
  compass,
  forecastText,
  goalNumbers,
  guideLine,
  hexCard,
  hintLine,
  objectiveBar,
  objectiveLine,
  phaseLabel,
  resultLines,
  scoreExplain,
  scoreLine,
  supportItems,
  t,
  unitCard,
  unitName,
  winLine,
  type HintUnit,
  type Locale,
} from "./text";
import { enemyPhaseSummary, type PhaseEvent, type PhaseLine, type PhaseStep } from "./enemy-phase";
import { pips } from "./tokens";
import { clearSave, readSave, replay, replayUntil, writeSave, type BattleSave } from "./save";
import { createShell, duplicateInTelegram, hapticFor, localKeyValue, mainAction, WINDOW_DUPLICATES, type KeyValue } from "./telegram";
import { debrief, type Debrief, type JournalEntry, type JournalEvent } from "./debrief";
import { bootList, pageUrl } from "./list-page";
import { readResults, recordResult, writeResults } from "./results";
import { sourceLines } from "./sources";
import { sourcesHtml } from "./battles";
import type { BattleFile, BattleView, CallKind, ForecastView, MoveView, Role, TacCommand, TacMapFile, TacRulesFile, TacSprites, TargetView, UnitView } from "./types";

const params = new URLSearchParams(location.search);
/** No battle in the URL: the «Исторические бои» list (P2 2026-12-06). */
const BATTLE_PARAM = params.get("battle");
const BATTLE = BATTLE_PARAM ?? "tel_faher67";
const LANG = params.get("lang") ?? "ru";
const FAST = params.get("fast") === "1";

/** Camera: zoom 1 = hexes 2 × HEX = 64 px across; never below 56 px except «Вся карта». */
const Z_DEFAULT = 1;
const Z_MIN_PLAY = 0.875;
const Z_MAX = 1.8;
/** A drag longer than this (px) pans instead of tapping. */
const DRAG_PX = 8;
const GLIDE_MS = 220;
/** The enemy phase lasts at least this long on screen (audit 2026-12-06, №25), ms. */
const ENEMY_MIN_MS = 2000;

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
  const tacRules = JSON.parse(tactical) as TacRulesFile;
  // T-SCALE-01: the generated map; without it the battle keeps the synthetic one.
  const mapText = battle.map ? await data(`tactical/${BATTLE}/${battle.map}`).catch(() => "") : "";
  const mapFile: TacMapFile = mapText ? (JSON.parse(mapText) as TacMapFile) : {};
  const sprites = JSON.parse(spritesText) as TacSprites;
  const minis = new Map((JSON.parse(minisText) as { id: string; anchor: [number, number] }[]).map((m) => [m.id, m.anchor]));
  document.documentElement.style.setProperty("--you", sprites.sides.attacker.ring);
  document.documentElement.style.setProperty("--enemy", sprites.sides.defender.ring);
  await init();
  // T-UI-03: Telegram's shell (or the stub), the panels' theme, the saves.
  const shell = createShell(window, location.search);
  const applyTheme = () => {
    document.documentElement.dataset.theme = shell.theme();
    const css = getComputedStyle(document.documentElement);
    shell.colors(css.getPropertyValue("--panel").trim(), { color: css.getPropertyValue("--bronze").trim(), text: css.getPropertyValue("--primary-text").trim() });
  };
  applyTheme();
  shell.onTheme(applyTheme);
  const stores: KeyValue[] = [localKeyValue(), ...(shell.cloud ? [shell.cloud] : [])];
  const urlSeed = params.get("seed");
  let seed = BigInt(urlSeed ?? String(battle.seed));
  const newGame = () => new TacticalGame(rules, terrain, units, tech, tactical, battleText, mapText, seed);
  let game = newGame();
  /** T-TURN-01: the turn order of this version (IGOUGO with overwatch); saves carry it. */
  const MODE = (JSON.parse(game.view()) as BattleView).mode;
  /** The player's commands since the start (the save, T-UI-03). */
  let cmds: TacCommand[] = [];
  const player: Role = "attacker";
  const enemyRole: Role = "defender";
  /**
   * The battle's event journal for the debrief (P2 2026-12-06): the events of
   * every applied command, AI step and surrender, in order. A restored battle
   * rebuilds it by the same deterministic replay that restores the state.
   */
  let journal: JournalEntry[] = [];
  let lastDebrief: Debrief | null = null;
  const parseEvents = (json: string): JournalEvent[] => {
    try {
      const v = JSON.parse(json) as JournalEvent[] | { events: JournalEvent[] };
      return Array.isArray(v) ? v : v.events;
    } catch {
      return [];
    }
  };
  let restored = 0;
  let notice = "";
  const over = (g: TacticalGame) => !!(JSON.parse(g.view()) as BattleView).result;
  {
    const saved = await readSave(stores);
    if (saved && saved.mode !== MODE) {
      // A battle of the old turn order (alternating activations) does not replay under phases.
      notice = "tac.ui.save_stale";
      await clearSave(stores);
    } else if (saved && saved.battle === BATTLE && (urlSeed === null || urlSeed === saved.seed) && saved.cmds.length) {
      seed = BigInt(saved.seed);
      const g = newGame();
      let ok = true;
      const rebuilt: JournalEntry[] = [];
      const logged = (role: Role, json: string) => {
        rebuilt.push({ role, events: parseEvents(json) });
        return json;
      };
      try {
        replay({ playerToAct: () => g.playerToAct(), apply: (c) => logged(player, g.apply(c)), aiStep: () => logged(enemyRole, g.aiStep()), over: () => over(g) }, saved.cmds);
      } catch {
        ok = false;
        notice = "tac.ui.save_stale";
      }
      // A battle that ended (the page closed during the AI's last moves) is not resumed.
      if (ok && !over(g)) {
        game.free();
        game = g;
        journal = rebuilt;
        cmds = [...saved.cmds];
        restored = cmds.length;
      } else {
        g.free();
        seed = BigInt(urlSeed ?? String(battle.seed));
        await clearSave(stores);
      }
    }
  }
  /** Saves are written one after another (the cloud answers asynchronously). */
  let saving: Promise<void> = Promise.resolve();
  function persist() {
    const done = !!(JSON.parse(game.view()) as BattleView).result;
    const s: BattleSave = { v: 2, mode: MODE, battle: BATTLE, seed: String(seed), cmds: [...cmds], at: Date.now() };
    saving = saving.then(() => (done || !cmds.length ? clearSave(stores) : writeSave(stores, s))).catch(() => {});
  }
  // PixiJS on the map area: the world (scaled and panned by the camera) and screen labels over it.
  const host = $("map");
  const app = new Application();
  await app.init({ resizeTo: host, backgroundAlpha: 0, antialias: true, resolution: Math.min(2, window.devicePixelRatio || 1), autoDensity: true });
  host.insertBefore(app.canvas, host.firstChild);
  const worldLayer = new Container();
  const labelLayer = new Container();
  app.stage.addChild(worldLayer, labelLayer);
  const hatch = hatchTexture();

  // Textures: terrain (the desktop's, scaled down) and the miniatures.
  const terrainTex = new Map<string, Texture | null>();
  for (const [id, file] of Object.entries(sprites.terrain_textures ?? {})) {
    terrainTex.set(id, await Assets.load<Texture>(`${ROOT}assets/tactical/terrain/${file}.jpg`).catch(() => null));
  }
  const textureCache = new Map<string, Texture | null>();
  const figure = async (role: Role, kind: string) => {
    const id = sprites.kinds[role]?.[kind];
    if (!id) return { tex: null, anchor: [0.5, 0.88] as [number, number] };
    const url = `${ROOT}assets/units_minis/${sprites.sides[role].folder}/${id}.png`;
    if (!textureCache.has(url)) textureCache.set(url, await Assets.load<Texture>(url).catch(() => null));
    return { tex: textureCache.get(url) ?? null, anchor: minis.get(id) ?? ([0.5, 0.88] as [number, number]) };
  };
  const figures = new Map<number, { tex: Texture | null; anchor: [number, number] }>();
  const kindFigures = new Map<string, { tex: Texture | null; anchor: [number, number] }>();
  const keyNames = new Map(battle.key_points.map((k) => [`${k.cell[0]},${k.cell[1]}`, t(loc, k.name)]));
  const sources = new Map<string, { source: string; confirmed: boolean }>(battle.units.map((u) => [u.name, u]));

  let view: BattleView = JSON.parse(game.view()) as BattleView;
  let sel: Selection = { ...EMPTY };
  let moves: MoveView[] = [];
  let targets: TargetView[] = [];
  let forecast: ForecastView | null = null;
  let card: string[] | null = null;
  let message = "";
  /** A neutral word in the sheet until the next redraw (the battle restored, a stale save). */
  let info = "";
  let busy = false;
  let acted = false;
  /** The unit the hint line names (a tap on the hint selects it). */
  let hintUnit: number | null = null;
  let coach = loadCoach();
  let coachShown: CoachStep | null = null;
  /** P1 2026-12-06: the sheet is collapsed (≤ 120 px: the unit, the hint, up to three buttons) or expanded (card, forecast details, support). */
  let expanded = false;
  /** The enemy phase's summary, shown in the sheet until a unit is selected (designer's decision 2026-12-06, variant A). */
  let summary: PhaseLine[] | null = null;
  /** How many of the player's commands preceded the last enemy phase («Показать ещё раз» replays it from there). */
  let lastEnemyFrom: number | null = null;
  let replaying = false;
  const aiTime = { maxStep: 0, turns: new Map<number, number>() };
  const lay: Layout = layout(view.cols, view.rows, HEX);
  let placeLabels: ((f: (p: Point) => Point) => void) | null = null;

  async function loadFigures() {
    for (const u of view.units) if (!figures.has(u.id)) figures.set(u.id, await figure(u.role, u.kind));
    for (const g of view.ghosts) if (!kindFigures.has(g.kind)) kindFigures.set(g.kind, await figure(enemyRole, g.kind));
  }

  // --- Camera -------------------------------------------------------------
  const world = { w: lay.w, h: lay.h };
  /** The part of the map above the sheet. */
  const viewSize = () => ({ w: host.clientWidth, h: Math.max(120, host.clientHeight - $("sheet").offsetHeight) });
  const zoomAll = (): Zoom => ({ min: Math.min(Z_MIN_PLAY, fitZoom(world, viewSize())), max: Z_MAX });
  let cam: Cam = { z: Z_DEFAULT, x: 0, y: 0 };
  let glide: { from: Cam; to: Cam; t0: number } | null = null;
  let wholeMap = false;
  let beforeWhole: Cam | null = null;
  /**
   * T-UI-01 (2026-11-30): what must stay in the visible part of the map
   * above the sheet — the entry band at the start, the selected unit and its
   * target, the coach's subject; in priority order (later wins). Re-applied
   * after every redraw (the sheet's height changes); dropped when the player
   * pans or zooms by hand.
   */
  let focus: { pts: Point[]; margin: number }[] = [];
  function keepFocus(c: Cam): Cam {
    const v = viewSize();
    let r = clampCam(c, world, v, zoomAll());
    if (wholeMap) return r;
    for (const f of focus) r = clampCam(ensureVisible(r, f.pts, v, f.margin), world, v, zoomAll());
    return r;
  }

  function applyCam() {
    worldLayer.scale.set(cam.z);
    worldLayer.position.set(cam.x, cam.y);
    placeLabels?.((p) => toScreen(cam, p));
    updateArrow();
  }
  /**
   * P1 2026-12-06 (audit №4): an arrow at the edge of the visible map towards
   * the nearest key point not yet held when it is off screen — «↑ Тель-Азазият · 8»
   * (hexes from the nearest own unit). It does not take taps: the hex under it stays playable.
   */
  function updateArrow() {
    const el = document.getElementById("goal-arrow");
    if (!el) return;
    const own = view.units.filter((u) => u.role === player && u.on_map);
    // Not over the small map above an unfolded sheet.
    const goal = !started || view.result || wholeMap || expanded ? null : nearestGoal(own.map((u) => center(u.col, u.row)));
    if (!goal) {
      el.style.display = "none";
      return;
    }
    const v = viewSize();
    const p = toScreen(cam, center(goal.col, goal.row));
    const m = 30;
    if (p.x > m && p.x < v.w - m && p.y > m && p.y < v.h - m) {
      el.style.display = "none";
      return;
    }
    const cx = v.w / 2;
    const cy = v.h / 2;
    const ang = Math.atan2(p.y - cy, p.x - cx);
    const dirs = ["→", "↘", "↓", "↙", "←", "↖", "↑", "↗"];
    const dir = dirs[(Math.round(ang / (Math.PI / 4)) + 8) % 8]!;
    const d = Math.min(...own.map((u) => hexDist(u, goal)));
    el.textContent = `${dir} ${keyNames.get(`${goal.col},${goal.row}`) ?? ""} · ${d}`;
    el.style.display = "block";
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    // P2 fixes 2026-12-06: inside the map above the sheet, clear of the compass and of «Вся карта» / «Меню» (the safe zones).
    const at = placeClear({ x: p.x - w / 2, y: p.y - h / 2 }, { w, h }, v, safeZones(), 6);
    el.style.left = `${at.x}px`;
    el.style.top = `${at.y}px`;
  }
  /** The controls over the map the edge arrow must not cover, in the map's coordinates. */
  function safeZones(): Box[] {
    const m = host.getBoundingClientRect();
    return ["compass", "map-tools"].flatMap((id) => {
      const el = document.getElementById(id);
      const r = el?.getBoundingClientRect();
      return r && r.width > 0 ? [{ x0: r.left - m.left, y0: r.top - m.top, x1: r.right - m.left, y1: r.bottom - m.top }] : [];
    });
  }
  const hexDist = (a: { col: number; row: number }, b: { col: number; row: number }) => {
    const p = offsetToAxial({ col: a.col, row: a.row });
    const q = offsetToAxial({ col: b.col, row: b.row });
    return (Math.abs(p.q - q.q) + Math.abs(p.r - q.r) + Math.abs(p.q + p.r - q.q - q.r)) / 2;
  };
  function setCam(c: Cam, animate = true) {
    const to = clampCam(c, world, viewSize(), zoomAll());
    if (!animate || FAST) {
      glide = null;
      cam = to;
      applyCam();
      return;
    }
    glide = { from: { ...cam }, to, t0: performance.now() };
  }
  app.ticker.add(() => {
    if (!glide) return;
    const k = Math.min(1, (performance.now() - glide.t0) / GLIDE_MS);
    cam = lerpCam(glide.from, glide.to, k);
    if (k >= 1) glide = null;
    applyCam();
  });
  const center = (col: number, row: number) => cellCenter(lay, col, row);
  const wholeCam = (): Cam => frame({ x0: 0, y0: 0, x1: world.w, y1: world.h }, viewSize(), zoomAll(), 0);
  /** Start framing: the player's units on the map and the nearest key point not yet held; the entry band and the units stay in view. */
  function startCam(): Cam {
    const own = view.units.filter((u) => u.role === player && u.on_map).map((u) => center(u.col, u.row));
    if (!own.length) return wholeCam();
    const goal = nearestGoal(own);
    const pts = goal ? [...own, center(goal.col, goal.row)] : own;
    const c = frame(boxOf(pts, HEX * 1.4), viewSize(), { min: Z_MIN_PLAY, max: Z_DEFAULT }, 8);
    const band = entryBand(lay, view.rows);
    focus = [
      { pts: [{ x: world.w / 2, y: band.y0 }, { x: world.w / 2, y: band.y1 }], margin: 0 },
      { pts: own, margin: HEX * 1.2 * c.z },
    ];
    return keepFocus(c);
  }
  function nearestGoal(from: Point[]) {
    const goals = view.cells.filter((c) => c.key_point && c.control !== player);
    if (!goals.length || !from.length) return null;
    const cx = from.reduce((a, p) => a + p.x, 0) / from.length;
    const cy = from.reduce((a, p) => a + p.y, 0) / from.length;
    return goals.reduce((a, b) => {
      const da = Math.hypot(center(a.col, a.row).x - cx, center(a.col, a.row).y - cy);
      const db = Math.hypot(center(b.col, b.row).x - cx, center(b.col, b.row).y - cy);
      return db < da ? b : a;
    });
  }
  /** «К цели»: the nearest key point not yet held into the visible map above the sheet (leaves «Вся карта»). */
  let toGoalUses = 0;
  function toGoal() {
    const own = view.units.filter((u) => u.role === player && u.on_map).map((u) => center(u.col, u.row));
    const goal = nearestGoal(own);
    if (!goal) return;
    if (wholeMap) {
      wholeMap = false;
      updateWholeButton();
    }
    toGoalUses++;
    reveal([center(goal.col, goal.row)]);
  }
  /** Smart framing: keep the points on screen (the first one first). */
  function reveal(points: Point[]) {
    if (wholeMap) return;
    focus = [{ pts: points, margin: Math.min(90, viewSize().h / 5) }];
    setCam(keepFocus(glide?.to ?? cam));
  }

  // --- Drawing ------------------------------------------------------------
  const unitById = (id: number | null) => view.units.find((u) => u.id === id) ?? null;

  function refreshOptions() {
    const u = unitById(sel.unit);
    moves = u && game.playerToAct() ? (JSON.parse(game.moves(u.id)) as MoveView[]) : [];
    targets = u && game.playerToAct() ? (JSON.parse(game.targets(u.id)) as TargetView[]) : [];
    forecast = null;
    if (u && sel.pending?.kind === "fire") forecast = JSON.parse(game.forecast(u.id, sel.pending.target, sel.pending.assault)) as ForecastView | null;
  }

  let redraws = 0;
  async function redraw() {
    redraws++;
    try {
      await renderFrame();
    } finally {
      redraws--;
    }
  }

  async function renderFrame() {
    view = JSON.parse(game.view()) as BattleView;
    await loadFigures();
    for (const c of [...worldLayer.children]) c.destroy({ children: true });
    for (const c of [...labelLayer.children]) c.destroy({ children: true });
    const { world: w, labels } = drawBoard({
      v: view,
      l: lay,
      sprites,
      player,
      terrain: terrainTex,
      figures,
      kindFigure: (k) => kindFigures.get(k) ?? { tex: null, anchor: [0.5, 0.88] },
      elevation: mapFile.elevation_m ?? null,
      marks: { selected: sel.unit, moves, targets, pending: sel.pending },
      names: keyNames,
      edges: { enemy: t(loc, "tac.ui.edge.enemy"), entry: t(loc, "tac.ui.edge.entry") },
      hatch,
    });
    worldLayer.addChild(w);
    const lb = makeLabels(labels);
    labelLayer.addChild(lb.layer);
    placeLabels = lb.place;
    renderHud();
    renderCoach();
    renderSheet();
    // The sheet's height may have changed: keep the needed place above it.
    setCam(keepFocus(glide?.to ?? cam), false);
    if (view.result) showResult();
    syncShell();
  }

  // --- Telegram: MainButton and BackButton follow the screen (T-UI-03) -----
  const isOpen = (id: string) => $(id).style.display === "flex";
  let started = false;
  function syncShell() {
    // BackButton: close the window on top, then the card, then the order; with nothing open — the battle menu.
    if (isOpen("reference")) shell.back(() => show("reference", false));
    else if (isOpen("score-win")) shell.back(() => show("score-win", false));
    else if (isOpen("result")) shell.back(() => goList());
    // Before the battle BackButton leads back to the list of battles (P2 2026-12-06).
    else if (isOpen("briefing")) shell.back(started ? () => show("briefing", false) : () => goList());
    else if (card || expanded || sel.unit !== null || sel.supportMode) shell.back(() => doCancel());
    else shell.back(() => openMenu());
    // MainButton: the window's main action, else the battle's (designer's decision 2026-12-06, variant A).
    if (isOpen("reference") || isOpen("score-win")) shell.main(null, null);
    else if (isOpen("result")) shell.main(t(loc, "tac.ui.result.again"), () => $("res-again").click());
    else if (isOpen("briefing")) shell.main($("br-start").textContent, () => $("br-start").click());
    else {
      const a = mainAction({ playerToAct: game.playerToAct(), busy, over: !!view.result, pending: !!sel.pending, selected: sel.unit !== null, readyUnits: readyUnits().length });
      if (a === "confirm") shell.main(t(loc, "tac.ui.confirm"), () => confirmPending());
      else if (a === "pick") shell.main(t(loc, "tac.ui.pick_order"), null, true);
      else if (a === "next_unit") shell.main(t(loc, "tac.ui.next_unit"), () => nextUnit());
      else if (a === "end_phase") shell.main(t(loc, "tac.ui.end_phase"), () => void endPhase());
      else shell.main(null, null);
    }
  }
  const readyUnits = () => view.units.filter((x) => x.role === player && x.on_map && !x.activated);

  /** MainButton «Следующий батальон»: the unit the hint names (else the first ready one), selected and framed. */
  function nextUnit() {
    if (busy || view.result || !game.playerToAct() || sel.unit !== null) return;
    const id = hintUnit ?? readyUnits()[0]?.id ?? null;
    const u = unitById(id);
    if (u) onTap(u.col, u.row, u.id);
  }

  /** T-TURN-01 «Конец фазы»: one pass ends the player's phase; asked first if units have not acted. */
  async function endPhase() {
    if (busy || view.result || !game.playerToAct()) return;
    const n = view.units.filter((x) => x.role === player && x.on_map && !x.activated).length;
    if (n && !(FAST && !shell.telegram) && !(await shell.confirm(t(loc, "tac.ui.end_phase_confirm", { n })))) return;
    if (coachShown === "end_phase") coachDone("end_phase");
    summary = null;
    sel = { ...EMPTY };
    await send({ type: "pass" });
  }

  /** The battle menu (BackButton with nothing selected): the briefing with «Продолжить» and «Начать заново». */
  function openMenu() {
    $("br-start").textContent = t(loc, "tac.ui.continue");
    $("br-restart").style.display = "";
    // «Сдаться» and the tips switch live in the battle menu (P1 2026-12-06), not in the sheet.
    $("br-resign").style.display = view.result ? "none" : "";
    $("br-coach-off").style.display = coach.off ? "none" : "";
    show("briefing", true);
    syncShell();
  }

  function renderHud() {
    const mine = view.active === player && !view.result;
    $("tb-phase").textContent = phaseLabel(loc, view, player);
    $("tb-phase").className = `phase ${mine ? "you" : "enemy"}`;
    $("tb-phase").style.visibility = view.result ? "hidden" : "";
    $("tb-turn").textContent = barTurn(loc, view, battle);
    $("tb-goal-text").textContent = barGoal(loc, view, battle, tacRules, player);
    $("tb-goal").setAttribute("aria-label", objectiveBar(loc, view, battle, tacRules, player));
  }

  /** «Ваша фаза · ход N» / «Фаза противника» over the map for a moment (T-TURN-01). */
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  const toastLog: string[] = [];
  function toast(text: string, enemySide: boolean) {
    toastLog.push(text);
    const el = $("phase-toast");
    el.textContent = text;
    el.className = enemySide ? "enemy show" : "you show";
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (el.className = el.className.replace(" show", "")), FAST ? 600 : 1500);
  }

  /** The hint line's view of the player's ready units (T-UI-01 «что делать сейчас»). */
  function hintUnits(): HintUnit[] {
    const goals = view.cells.filter((c) => c.key_point && c.control !== player);
    const ax = (col: number, row: number) => offsetToAxial({ col, row });
    const dist = (a: { col: number; row: number }, b: { col: number; row: number }) => {
      const p = ax(a.col, a.row);
      const q = ax(b.col, b.row);
      return (Math.abs(p.q - q.q) + Math.abs(p.r - q.r) + Math.abs(p.q + p.r - q.q - q.r)) / 2;
    };
    const enemies = view.units.filter((x) => x.role !== player && x.on_map);
    return view.units
      .filter((x) => x.role === player && x.on_map && !x.activated)
      .map((x) => ({
        id: x.id,
        name: unitName(loc, x),
        targets: (JSON.parse(game.targets(x.id)) as TargetView[]).length,
        goalDist: goals.length ? Math.min(...goals.map((g) => dist(x, g))) : null,
        suppressed: x.suppressed,
        threatened: enemies.some((e) => dist(x, e) === 1),
      }));
  }

  function callsLeft(kind: CallKind): number {
    const c = view.calls[0];
    const own = kind === "air" ? c.air : kind === "mortar" ? c.mortar : c.artillery;
    return own + c.any;
  }

  function pipsHtml(u: UnitView): string {
    return `<span class="pips">${pips(u.steps, u.max_steps, u.damage)
      .map((p) => `<i class="${p === "full" ? "" : p}"></i>`)
      .join("")}</span>`;
  }

  /** T-UI-03: a duplicate of MainButton or BackButton is hidden inside Telegram (` hidden`); outside — nothing. */
  const dup = (id: string, readyUnits = 0) => (shell.telegram && duplicateInTelegram(id, readyUnits) ? " hidden" : "");
  if (shell.telegram) for (const id of WINDOW_DUPLICATES) $(id).hidden = true;

  /**
   * The bottom sheet (T-UI-01, P1 2026-12-06). Collapsed (≤ 120 px): the
   * unit line, one line of what to do (or the tutorial's step in its place)
   * and up to three action buttons; with nothing selected — the enemy phase's
   * summary (until a unit is selected), the hint as a card-button (a tap
   * selects its unit), «Сходили N из M», «Поддержка · N» and the early
   * «Конец фазы». Expanded (a swipe up, the unit line, «Ещё», a long press):
   * the full card, the forecast's details, the support calls with their names.
   */
  function renderSheet() {
    const body = $("sheet-body");
    const parts: string[] = [];
    const u = unitById(sel.unit);
    const toAct = game.playerToAct();
    const ready = readyUnits();
    const onMap = view.units.filter((x) => x.role === player && x.on_map).length;
    const pendingKind = sel.pending ? (sel.pending.kind === "fire" ? (sel.pending.assault ? "assault" : "fire") : sel.pending.kind) : null;
    const goal = nearestGoal(u ? [center(u.col, u.row)] : view.units.filter((x) => x.role === player && x.on_map).map((x) => center(x.col, x.row)));
    const goalName = goal ? (keyNames.get(`${goal.col},${goal.row}`) ?? null) : null;
    const guide = guideLine(loc, {
      playerToAct: toAct && !view.result,
      selected: !!u,
      readyUnits: ready.length,
      moves: moves.length,
      targets: targets.length,
      pending: pendingKind,
      pathLength: sel.pending?.kind === "move" ? sel.pending.path.length : 0,
      supportMode: !!sel.supportMode,
      goal: goalName,
    });
    $("sheet").classList.toggle("expanded", expanded);
    const callsTotal = (() => {
      const c = view.calls[0];
      return c.artillery + c.mortar + c.air + c.any;
    })();
    if (toAct && !view.result && !u) {
      const hint = hintLine(loc, { playerToAct: true, ready: hintUnits(), goal: goalName, allHeld: !view.cells.some((c) => c.key_point && c.control !== player) });
      hintUnit = hint.unit;
    }
    if (view.result) {
      parts.push(`<div class="guide">${esc(t(loc, "tac.ui.result.title"))}</div>`);
    } else if (!toAct) {
      parts.push(`<div class="guide enemy" id="sh-enemy">${esc(t(loc, replaying ? "tac.ui.enemy.replaying" : "tac.ui.enemy.moving"))}</div>`);
      parts.push(coachHtml());
    } else if (card) {
      // The long press's card replaces the sheet's content (expanded) and never lands below its edge (audit №13).
      parts.push(
        `<div class="lines unitcard" id="sh-card"><div class="cardhead"><span class="title">${esc(card[0] ?? "")}</span><button id="sh-card-close" class="icon" aria-label="${esc(t(loc, "tac.ui.close"))}">×</button></div>${card
          .slice(1)
          .map((l) => `<div>${esc(l)}</div>`)
          .join("")}</div>`,
      );
    } else if (!u) {
      if (summary) {
        const max = expanded ? summary.length : 3;
        parts.push(
          `<div id="sh-summary"><div class="sumhead"><span class="title">${esc(t(loc, "tac.ui.enemy.title"))}</span>${
            lastEnemyFrom !== null ? `<button id="act-replay" class="small">${esc(t(loc, "tac.ui.enemy.replay"))}</button>` : ""
          }</div>${summary
            .slice(0, max)
            .map((l, i) => `<div class="ln ${l.tone}${l.at ? " tappable" : ""}" data-ln="${i}">${esc(l.text)}</div>`)
            .join("")}${summary.length > max ? `<div class="ln more tappable" id="sh-summary-more">+ ${summary.length - max} ›</div>` : ""}</div>`,
        );
      }
      if (coachShown) parts.push(coachHtml());
      else if (ready.length && hintUnit !== null) {
        const hint = hintLine(loc, { playerToAct: true, ready: hintUnits(), goal: goalName, allHeld: !view.cells.some((c) => c.key_point && c.control !== player) });
        parts.push(`<button class="hintcard" id="sh-guide"><span class="txt">${esc(message || hint.text)}</span><span class="chev">›</span></button>`);
      } else parts.push(`<div class="guide" id="sh-guide">${esc(message || t(loc, ready.length ? "tac.ui.hint.select" : "tac.ui.hint.end_phase"))}</div>`);
      // «К цели» (designer's decision 2026-12-06): the camera to the nearest key point not yet held; hidden when every point is held.
      const toGoalBtn = goal ? `<button id="act-goal" class="small">${esc(t(loc, "tac.ui.to_goal"))}</button>` : "";
      parts.push(
        `<div class="row"><span class="count" id="sh-count">${esc(t(loc, "tac.ui.done_count", { done: onMap - ready.length, m: onMap }))}</span>${toGoalBtn}<button id="act-support" class="small">${esc(
          t(loc, "tac.ui.support.button", { n: callsTotal }),
        )}</button><button id="act-end-phase" class="${ready.length ? "small" : "primary"}"${dup("act-end-phase", ready.length)}>${esc(t(loc, "tac.ui.end_phase"))}</button></div>`,
      );
      if (expanded) {
        parts.push(
          `<div id="sh-support" class="supinfo"><div class="title">${esc(t(loc, "tac.ui.support"))}</div>${supportItems(loc, view.calls[0])
            .map((i) => `<div class="supitem${i.n ? "" : " zero"}" id="sh-sup-${i.kind}">${SUPPORT_ICONS[i.kind]}<span>${esc(i.tip)}</span></div>`)
            .join("")}</div>`,
        );
      }
    } else {
      const chips: string[] = [];
      if (u.suppressed) chips.push(`<span class="chip bad">${esc(t(loc, "tac.ui.card.suppressed"))}</span>`);
      if (u.overwatch) chips.push(`<span class="chip info">${esc(t(loc, "tac.ui.card.overwatch"))}</span>`);
      parts.push(`<div class="unitline" id="sh-unit" role="button"><span class="title">${esc(unitName(loc, u))}</span>${pipsHtml(u)}${chips.join("")}<span class="chev">${expanded ? "⌄" : "›"}</span></div>`);
      if (sel.support) parts.push(`<div class="sub" id="sh-hint">${esc(t(loc, `tac.ui.support.${sel.support.kind}`))} ✓</div>`);
      parts.push(coachShown ? coachHtml() : `<div class="guide" id="sh-guide">${esc(guide)}</div>`);
      if (forecast) parts.push(forecastHtml(forecast, u));
      if (sel.pending) {
        const toggle =
          sel.pending.kind === "fire" && targets.find((x) => x.id === (sel.pending as { target: number }).target && x.fire && x.assault)
            ? `<button id="act-toggle" class="${sel.pending.assault ? "on" : ""}">${esc(t(loc, "tac.ui.action.assault"))}</button>`
            : "";
        parts.push(`<div class="row grow"><button id="act-confirm" class="primary"${dup("act-confirm")}>${esc(t(loc, "tac.ui.confirm"))}</button>${toggle}<button id="act-cancel"${dup("act-cancel")}>${esc(t(loc, "tac.ui.cancel"))}</button></div>`);
      } else if (sel.supportMode) {
        parts.push(`<div class="row grow"><button id="act-cancel"${dup("act-cancel")}>${esc(t(loc, "tac.ui.cancel"))}</button></div>`);
      } else {
        parts.push(
          `<div class="row grow"><button id="act-overwatch" ${u.suppressed ? "disabled" : ""}>${esc(t(loc, "tac.ui.action.overwatch"))}</button><button id="act-entrench">${esc(t(loc, "tac.ui.action.entrench"))}</button><button id="act-wait">${esc(
            t(loc, "tac.ui.action.wait"),
          )}</button><button id="act-more" class="more${expanded ? " on" : ""}" aria-label="${esc(t(loc, "tac.ui.expand"))}">${expanded ? "⌄" : "⌃"}</button></div>`,
        );
      }
      if (expanded) {
        // Unfolded: the support calls first (an action), then the full card.
        const support: string[] = [];
        for (const k of ["artillery", "smoke", "mortar", "air"] as CallKind[]) {
          const n = callsLeft(k);
          const on = sel.supportMode === k ? "on" : "";
          support.push(`<button id="sup-${k}" class="sup ${on}" ${n > 0 && !sel.support ? "" : "disabled"}>${SUPPORT_ICONS[k]}<span>${esc(t(loc, `tac.ui.support.${k}`))}</span><b>${n}</b></button>`);
        }
        parts.push(`<div class="title sup-title">${esc(t(loc, "tac.ui.support.title"))}</div><div class="row sups">${support.join("")}</div>`);
        const full = unitCard(loc, u, u.name ? (sources.get(u.name) ?? null) : null);
        parts.push(`<div class="lines unitcard" id="sh-detail">${full.slice(1).map((l) => `<div>${esc(l)}</div>`).join("")}</div>`);
      }
    }
    if (message && (u || card)) parts.push(`<div class="sub bad" id="sh-message">${esc(message)}</div>`);
    if (info) parts.push(`<div class="sub" id="sh-info">${esc(info)}</div>`);
    body.innerHTML = parts.join("");
    const on = (id: string, f: () => void) => document.getElementById(id)?.addEventListener("click", f);
    const toggleExpanded = () => {
      expanded = !expanded;
      void redraw();
    };
    on("act-end-phase", () => void endPhase());
    on("act-goal", () => toGoal());
    on("sh-guide", () => {
      // The hint names a unit: a tap selects it.
      if (u || hintUnit === null) return;
      const h = unitById(hintUnit);
      if (h) onTap(h.col, h.row, h.id);
    });
    on("sh-unit", toggleExpanded);
    on("act-more", toggleExpanded);
    on("act-support", toggleExpanded);
    on("sh-summary-more", toggleExpanded);
    on("sh-card-close", () => doCancel());
    on("act-replay", () => void replayEnemy());
    for (const el of body.querySelectorAll<HTMLElement>("#sh-summary .ln[data-ln]")) {
      el.addEventListener("click", () => {
        const at = summary?.[Number(el.dataset.ln)]?.at;
        if (at) reveal([center(at.col, at.row)]);
      });
    }
    on("act-overwatch", () => void send(simpleAction(sel, "overwatch")));
    on("act-entrench", () => void send(simpleAction(sel, "entrench")));
    on("act-wait", () => void send(simpleAction(sel, "wait")));
    on("act-cancel", () => doCancel());
    on("act-confirm", () => confirmPending());
    on("act-toggle", () => {
      sel = toggleAssault(sel, targets);
      refreshOptions();
      void redraw();
    });
    for (const k of ["artillery", "smoke", "mortar", "air"] as CallKind[]) {
      on(`sup-${k}`, () => {
        sel = { ...sel, supportMode: sel.supportMode === k ? null : k, pending: null };
        // The target is picked on the map: the sheet folds back.
        expanded = false;
        refreshOptions();
        void redraw();
      });
    }
  }

  /** The forecast in words with big numbers (designer's decision 2026-12-06); the shots and the hit chance only expanded. */
  function forecastHtml(f: ForecastView, u: UnitView): string {
    const x = forecastText(loc, f, { name: unitName(loc, u), steps: u.steps });
    const cell = (cls: string, label: string, l: { x: string; range: string }) => `<div class="fc ${cls}"><div class="lbl">${esc(label)}</div><div class="big">${esc(l.x)}</div><div class="rng">${esc(l.range)}</div></div>`;
    return (
      `<div id="sh-forecast"><div class="fcrow">${cell("them", t(loc, "tac.ui.forecast.enemy_loses"), x.enemy)}${x.you ? cell("you", t(loc, "tac.ui.forecast.you_lose"), x.you) : ""}</div>` +
      `<div class="notes">${esc(x.notes.join(" · "))}</div>` +
      (x.warn ? `<div class="warn" id="sh-warn">${esc(x.warn)}</div>` : "") +
      (expanded ? `<div class="notes" id="sh-forecast-detail">${x.detail.map((l) => `<div>${esc(l)}</div>`).join("")}</div>` : "") +
      `</div>`
    );
  }

  /** «Подтвердить»: the same as the second tap on the pending hex or target. */
  function confirmPending() {
    const p = sel.pending;
    if (!p) return;
    if (p.kind === "move" || p.kind === "support") {
      const call = p.kind === "support" ? p.call : null;
      const unit = call?.kind === "air" ? call.target : (view.units.find((x) => x.on_map && x.col === p.col && x.row === p.row)?.id ?? null);
      onTap(p.col, p.row, unit);
    } else {
      const u = unitById(p.target);
      if (u) onTap(u.col, u.row);
    }
  }

  // --- Coach: the tutorial's step stands in for the sheet's hint line ------
  function renderCoach() {
    const u = unitById(sel.unit);
    const step =
      view.result || replaying
        ? null
        : coachStep(coach, {
            playerToAct: game.playerToAct() && !busy,
            enemyPhase: !game.playerToAct(),
            selected: !!u,
            moves: moves.length,
            targets: targets.length,
            acted,
            readyUnits: readyUnits().length,
          });
    coachShown = step;
    if (step === "select" && !wholeMap && !focus.length) {
      focus = [{ pts: readyUnits().map((x) => center(x.col, x.row)), margin: HEX }];
    }
  }
  /** The step's text with the battle's own numbers (audit №9: no «до темноты» in a battle that ends at 16:00 or at dawn). */
  const coachHtml = () => (coachShown ? `<div id="coach"><div id="coach-text">${esc(t(loc, `tac.ui.coach.${coachShown}`, goalNumbers(view, battle, tacRules, player)))}</div></div>` : "");
  function coachDone(step: CoachStep | null) {
    if (!step) return;
    coach = markDone(coach, step);
    saveCoach(coach);
  }

  // --- Commands -----------------------------------------------------------
  /** Swipe down, Esc, BackButton: close the card, then fold the sheet, then cancel the order and the selection. */
  function doCancel() {
    if (card) card = null;
    else if (expanded) expanded = false;
    else sel = cancel(sel);
    expanded = false;
    message = "";
    refreshOptions();
    void redraw();
  }

  async function send(cmd: TacCommand | null) {
    if (!cmd || busy) return;
    message = "";
    let events: string;
    try {
      events = game.apply(JSON.stringify(cmd));
    } catch (e) {
      message = String(e instanceof Error ? e.message : e);
      shell.haptic("error");
      await redraw();
      return;
    }
    cmds.push(cmd);
    journal.push({ role: player, events: parseEvents(events) });
    // Saved at once: the AI's answer is replayed on restore (save.ts).
    persist();
    shell.haptic("confirm");
    feel(events);
    acted = true;
    sel = { ...EMPTY };
    card = null;
    expanded = false;
    summary = null;
    refreshOptions();
    await redraw();
    await enemy();
    // The battle may have ended on the AI's move: then the save goes.
    if (view.result) persist();
  }

  /** T-UI-03: a haptic for a hit or a lost step in a batch of events (JSON; `{events}` of an AI step too). */
  function feel(json: string) {
    try {
      const v = JSON.parse(json) as { type: string; hits?: number }[] | { events: { type: string; hits?: number }[] };
      const h = hapticFor(Array.isArray(v) ? v : v.events);
      if (h) shell.haptic(h);
    } catch {
      // Haptics are optional.
    }
  }

  /**
   * Where an AI order happened, as the player may see it: the units it names
   * (shooter, target, mover) that are in the player's view now, and the hex
   * of a support call.
   */
  function focusOf(step: string): Point[] {
    const pts: Point[] = [];
    try {
      const { events } = JSON.parse(step) as { events: { type: string; unit?: number; shooter?: number; target?: number; call?: { hex?: { q: number; r: number } } }[] };
      for (const e of events) {
        for (const id of [e.unit, e.target, e.shooter]) {
          const x = id === undefined ? null : view.units.find((u) => u.id === id && u.on_map);
          if (x) pts.push(center(x.col, x.row));
        }
        const h = e.type === "support" ? e.call?.hex : undefined;
        if (h) {
          const col = h.q;
          const row = h.r + (h.q - (h.q & 1)) / 2;
          pts.push(center(col, row));
        }
      }
    } catch {
      // No focus: the camera stays.
    }
    return pts;
  }

  /** The enemy's phase (T-TURN-01): its orders one by one, the camera on what the player sees, until the player's phase. */
  async function enemy() {
    if (view.result || game.playerToAct()) return;
    busy = true;
    if (!replaying) lastEnemyFrom = cmds.length;
    summary = null;
    toast(t(loc, "tac.ui.phase.enemy_toast"), true);
    const enemyTip = coachShown;
    const t0Phase = performance.now();
    // What the player sees of it, for the summary: own units before and after, the enemies in view around each order.
    const before = view.units.map((u) => ({ ...u }));
    const enemies = new Map<number, UnitView>();
    const steps: PhaseStep[] = [];
    const visibleEnemies = () => {
      const ids: number[] = [];
      for (const u of view.units) {
        if (u.role === player || !u.on_map) continue;
        ids.push(u.id);
        enemies.set(u.id, { ...u });
      }
      return ids;
    };
    try {
      while (!view.result && !game.playerToAct()) {
        const seenBefore = visibleEnemies();
        const t0 = performance.now();
        const step = game.aiStep();
        const dt = performance.now() - t0;
        // T-TECH-01 budget: an AI turn < 0.3 s (read by the e2e check).
        if (!replaying) {
          aiTime.maxStep = Math.max(aiTime.maxStep, dt);
          aiTime.turns.set(view.turn, (aiTime.turns.get(view.turn) ?? 0) + dt);
        }
        feel(step);
        await redraw();
        let events: PhaseEvent[] = [];
        try {
          events = (JSON.parse(step) as { events: PhaseEvent[] }).events;
        } catch {
          // No events: nothing to count.
        }
        steps.push({ events, seen: [...seenBefore, ...visibleEnemies()] });
        // The replay of a phase («Показать ещё раз») runs on a copy: the journal already has it.
        if (!replaying) journal.push({ role: enemyRole, events: events as JournalEvent[] });
        if (FAST) continue;
        const pts = focusOf(step);
        if (pts.length) {
          reveal(pts);
          await new Promise((r) => setTimeout(r, GLIDE_MS + 520));
        } else await new Promise((r) => setTimeout(r, 160));
      }
      // Audit №25: the phase lasts at least ~2 s, «Противник ходит…» in the sheet, so it is not missed.
      const left = ENEMY_MIN_MS - (performance.now() - t0Phase);
      if (!FAST && left > 0) await new Promise((r) => setTimeout(r, left));
    } finally {
      busy = false;
    }
    summary = enemyPhaseSummary(loc, {
      player,
      before,
      after: view.units,
      steps,
      enemies,
      keyPoints: battle.key_points.map((k) => ({ col: k.cell[0], row: k.cell[1], name: t(loc, k.name) })),
    });
    if (!replaying && (enemyTip === "enemy" || coachShown === "enemy")) coachDone("enemy");
    refreshOptions();
    await redraw();
    if (!view.result) {
      toast(t(loc, "tac.ui.phase.you_toast", { n: view.turn }), false);
      // Back to the player's units that are ready.
      const own = view.units.filter((x) => x.role === player && x.on_map && !x.activated).map((x) => center(x.col, x.row));
      if (own.length && !FAST) reveal(own);
    }
  }

  /**
   * «Показать ещё раз» (designer's decision 2026-12-06): the last enemy phase
   * played again from the deterministic log — a fresh game with the same seed
   * gets the player's commands up to that phase, the AI plays it on screen,
   * then the live game comes back (the same state; the save is untouched).
   */
  async function replayEnemy() {
    if (busy || lastEnemyFrom === null || view.result || !game.playerToAct()) return;
    const live = game;
    const g = newGame();
    try {
      replayUntil({ playerToAct: () => g.playerToAct(), apply: (c) => g.apply(c), aiStep: () => g.aiStep(), over: () => over(g) }, cmds, lastEnemyFrom);
    } catch {
      g.free();
      return;
    }
    const keep = { sel };
    sel = { ...EMPTY };
    game = g;
    replaying = true;
    refreshOptions();
    try {
      await redraw();
      await enemy();
    } finally {
      replaying = false;
      game = live;
      g.free();
      sel = keep.sel;
      refreshOptions();
      await redraw();
    }
  }

  function showCard(col: number, row: number) {
    const u = view.units.find((x) => x.on_map && x.col === col && x.row === row);
    const c = view.cells.find((x) => x.col === col && x.row === row);
    const gh = view.ghosts.find((g) => g.col === col && g.row === row);
    card = u ? unitCard(loc, u, u.name ? (sources.get(u.name) ?? null) : null) : c ? hexCard(loc, c, battle, gh ? gh.turn : null) : null;
    expanded = !!card;
    void redraw();
  }

  function onTap(col: number, row: number, unitOverride: number | null = null) {
    if (busy || view.result || !game.playerToAct()) return;
    card = null;
    message = "";
    const u = unitOverride !== null ? unitById(unitOverride) : view.units.find((x) => x.on_map && x.col === col && x.row === row);
    const before = sel.unit;
    const r = tap(sel, { col, row, unit: u?.id ?? null, own: u?.role === player }, { ready: (id) => !unitById(id)?.activated, moves, targets });
    sel = r.sel;
    if (r.command) return void send(r.command);
    if (u?.role === player && u.activated) message = t(loc, "tac.ui.unit_spent", { n: readyUnits().length });
    // The summary stays until a unit is selected; a new selection starts with the sheet folded.
    if (sel.unit !== null) summary = null;
    if (sel.unit !== before) expanded = false;
    if (sel.unit !== null && sel.unit !== before) shell.haptic("select");
    if (sel.unit !== before || sel.pending || sel.unit === null) refreshOptions();
    // Coach steps the player has just done.
    if (coachShown === "goal" && sel.unit !== null) coachDone("goal");
    if (coachShown === "select" && sel.unit !== null) coachDone("select");
    if (coachShown === "move" && sel.pending?.kind === "move") coachDone("move");
    if (coachShown === "fire" && sel.pending?.kind === "fire") coachDone("fire");
    void redraw().then(() => {
      // Smart framing: the selected unit and its targets; the pending hex or target.
      const su = unitById(sel.unit);
      if (!su) return;
      const pts: Point[] = [];
      const p = sel.pending;
      if (p?.kind === "move" || p?.kind === "support") pts.push(center(p.col, p.row));
      if (p?.kind === "fire") {
        const tu = unitById(p.target);
        if (tu) pts.push(center(tu.col, tu.row));
      }
      pts.push(center(su.col, su.row));
      if (sel.unit !== before) {
        for (const tg of targets) {
          const tu = unitById(tg.id);
          if (tu) pts.push(center(tu.col, tu.row));
        }
        // No targets: the reachable hex nearest the next key point, so the way forward is in view.
        const goal = nearestGoal([center(su.col, su.row)]);
        if (!targets.length && goal && moves.length) {
          const best = moves.reduce((a, b) => (hexDist(b, goal) < hexDist(a, goal) ? b : a));
          pts.push(center(best.col, best.row));
        }
      }
      reveal(pts);
    });
  }

  // --- Pointer: tap, long press, right button, drag to pan, pinch and wheel to zoom.
  const pointers = new Map<number, Point>();
  let down: { x: number; y: number; t: number; button: number; moved: boolean; long: boolean } | null = null;
  let pinchFrom: [Point, Point] | null = null;
  /** T-UI-02 on a phone: the card opens while the finger is still down (with a haptic tick), not on release. */
  let pressTimer: ReturnType<typeof setTimeout> | null = null;
  const stopPress = () => {
    if (pressTimer) clearTimeout(pressTimer);
    pressTimer = null;
  };
  const cellUnder = (p: Point) => {
    const w = toWorld(cam, p);
    const shown = view.units.filter((u) => u.on_map);
    const actionable = (c: number, r: number) => moves.some((m) => m.col === c && m.row === r);
    return pickCell(lay, w.x, w.y, view.cols, view.rows, shown, actionable);
  };
  const local = (e: PointerEvent | WheelEvent): Point => {
    const r = app.canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const canvas = app.canvas;
  canvas.addEventListener("contextmenu", (e) => e.preventDefault());
  canvas.addEventListener("pointerdown", (e) => {
    canvas.setPointerCapture?.(e.pointerId);
    pointers.set(e.pointerId, local(e));
    glide = null;
    if (pointers.size === 1) {
      const p = local(e);
      const d = { x: p.x, y: p.y, t: performance.now(), button: e.button, moved: false, long: false };
      down = d;
      stopPress();
      if (e.button === 0) {
        pressTimer = setTimeout(() => {
          pressTimer = null;
          if (down !== d || d.moved || pointers.size !== 1) return;
          const hit = cellUnder({ x: d.x, y: d.y });
          if (!hit) return;
          d.long = true;
          shell.haptic("select");
          showCard(hit.col, hit.row);
        }, LONG_PRESS_MS);
      }
    } else if (pointers.size === 2) {
      const [a, b] = [...pointers.values()];
      pinchFrom = [a!, b!];
      stopPress();
      if (down) down.moved = true;
    }
  });
  canvas.addEventListener("pointermove", (e) => {
    if (!pointers.has(e.pointerId)) return;
    const prev = pointers.get(e.pointerId)!;
    const p = local(e);
    pointers.set(e.pointerId, p);
    if (pointers.size >= 2 && pinchFrom) {
      const [a, b] = [...pointers.values()];
      focus = [];
      cam = clampCam(pinch(cam, pinchFrom[0], pinchFrom[1], a!, b!, zoomAll()), world, viewSize(), zoomAll());
      pinchFrom = [a!, b!];
      wholeMap = false;
      applyCam();
      updateWholeButton();
      return;
    }
    if (!down) return;
    if (!down.moved && !down.long && Math.hypot(p.x - down.x, p.y - down.y) > DRAG_PX) {
      down.moved = true;
      stopPress();
    }
    if (down.moved) {
      focus = [];
      cam = clampCam({ ...cam, x: cam.x + p.x - prev.x, y: cam.y + p.y - prev.y }, world, viewSize(), zoomAll());
      applyCam();
    }
  });
  const release = (e: PointerEvent) => {
    pointers.delete(e.pointerId);
    if (pointers.size < 2) pinchFrom = null;
    if (pointers.size > 0 || !down) return;
    const d = down;
    down = null;
    stopPress();
    if (d.moved || d.long) return;
    const long = d.button === 2 || performance.now() - d.t >= LONG_PRESS_MS;
    const hit = cellUnder(local(e));
    if (!hit) return;
    if (long) showCard(hit.col, hit.row);
    else onTap(hit.col, hit.row);
  };
  canvas.addEventListener("pointerup", release);
  canvas.addEventListener("pointercancel", (e) => {
    pointers.delete(e.pointerId);
    down = null;
    pinchFrom = null;
    stopPress();
  });
  canvas.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      const p = local(e);
      wholeMap = false;
      focus = [];
      setCam(zoomAt(glide?.to ?? cam, Math.exp(-e.deltaY * 0.0015), p.x, p.y, zoomAll()), false);
      updateWholeButton();
    },
    { passive: false },
  );

  // «Вся карта» ↔ back to the units.
  function updateWholeButton() {
    $("btn-whole").textContent = t(loc, wholeMap ? "tac.ui.back_to_units" : "tac.ui.whole_map");
  }
  $("btn-whole").addEventListener("click", () => {
    if (wholeMap) {
      wholeMap = false;
      setCam(beforeWhole && beforeWhole.z >= Z_MIN_PLAY ? beforeWhole : startCam());
    } else {
      beforeWhole = glide?.to ?? cam;
      wholeMap = true;
      setCam(wholeCam());
    }
    updateWholeButton();
  });
  updateWholeButton();
  $("compass").textContent = compass(loc, mapFile.bearing_deg ?? 0);

  // Sheet: a swipe down cancels (T-UI-02). The mouse by pointer events; a
  // finger by touch events, which keep coming while the sheet scrolls (pointer
  // events stop at the scroll). The sheet follows the finger when it is
  // scrolled to the top, and springs back.
  const sheet = $("sheet");
  const SWIPE_PX = 40;
  let sheetY: number | null = null;
  sheet.addEventListener("pointerdown", (e) => {
    if (e.pointerType === "mouse") sheetY = e.clientY;
  });
  /** P1 2026-12-06: a swipe up unfolds the sheet (card, forecast details, support). */
  const unfold = () => {
    if (expanded || busy || view.result) return;
    expanded = true;
    void redraw();
  };
  window.addEventListener("pointerup", (e) => {
    if (sheetY !== null && e.clientY - sheetY > SWIPE_PX) doCancel();
    else if (sheetY !== null && sheetY - e.clientY > SWIPE_PX) unfold();
    sheetY = null;
  });
  $("sheet-handle").addEventListener("click", () => (expanded ? doCancel() : unfold()));
  let touch: { y: number; top: boolean; dy: number } | null = null;
  sheet.addEventListener(
    "touchstart",
    (e) => {
      touch = e.touches.length === 1 ? { y: e.touches[0]!.clientY, top: sheet.scrollTop <= 0, dy: 0 } : null;
    },
    { passive: true },
  );
  sheet.addEventListener(
    "touchmove",
    (e) => {
      if (!touch || e.touches.length !== 1) return;
      touch.dy = e.touches[0]!.clientY - touch.y;
      if (touch.top && touch.dy > 0) sheet.style.transform = `translateY(${Math.min(120, touch.dy * 0.6)}px)`;
    },
    { passive: true },
  );
  const touchEnd = () => {
    sheet.style.transform = "";
    if (touch?.top && touch.dy > SWIPE_PX) doCancel();
    else if (touch && touch.dy < -SWIPE_PX && !expanded) unfold();
    touch = null;
  };
  sheet.addEventListener("touchend", touchEnd);
  sheet.addEventListener("touchcancel", touchEnd);
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") doCancel();
  });
  window.addEventListener("resize", () => setCam(glide?.to ?? cam, false));

  // Tooltips (support icons) and the score's explanation.
  const tip = $("tip");
  document.addEventListener("click", (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>("[data-tip]");
    if (!el) {
      tip.style.display = "none";
      return;
    }
    tip.textContent = el.dataset.tip ?? "";
    tip.style.display = "block";
    const r = el.getBoundingClientRect();
    tip.style.top = `${r.bottom + 6}px`;
    tip.style.left = `${Math.max(8, Math.min(window.innerWidth - tip.offsetWidth - 8, r.left + r.width / 2 - tip.offsetWidth / 2))}px`;
  });
  const show = (id: string, on: boolean) => {
    $(id).style.display = on ? "flex" : "none";
    syncShell();
  };
  $("tb-info").innerHTML = INFO_ICON;
  $("tb-goal-icon").innerHTML = FLAG_ICON;
  $("tb-info").setAttribute("aria-label", t(loc, "tac.ui.score.title"));
  $("score-title").textContent = t(loc, "tac.ui.score.title");
  $("score-close").textContent = t(loc, "tac.ui.close");
  $("tb-goal").addEventListener("click", () => $("tb-info").click());
  $("tb-info").addEventListener("click", () => {
    const sc = scoreLine(loc, view, player);
    $("score-lines").innerHTML =
      `<p class="score-goal">${esc(objectiveBar(loc, view, battle, tacRules, player))}</p><p class="score-now" id="score-now">${esc(sc.text)} · ${esc(sc.lead)}</p><p>${esc(objectiveLine(loc, battle, view.max_turns))}</p>` +
      scoreExplain(loc, view, tacRules, player)
        .map((l) => `<p>${esc(l)}</p>`)
        .join("");
    show("score-win", true);
  });
  $("score-close").addEventListener("click", () => show("score-win", false));

  // Objective, briefing, reference, result.
  // The briefing (designer's decision 2026-12-06): who you are, two lines of the story, «Чтобы победить, удержите N из M точек к ЧЧ:ММ», the map of points, two rules; the full text and the outcome thresholds under «Подробнее».
  const objective = objectiveLine(loc, battle, view.max_turns);
  $("br-title").textContent = t(loc, battle.title);
  $("br-goal-icon").innerHTML = FLAG_ICON;
  $("br-goal-text").textContent = winLine(loc, view, battle, tacRules, player);
  $("br-goal-bar").textContent = objective;
  $("br-map-title").textContent = t(loc, "tac.ui.brief.map_title");
  $("br-map").innerHTML = objectiveMapSvg({
    cols: view.cols,
    rows: view.rows,
    cells: view.cells,
    points: battle.key_points.map((k) => ({ col: k.cell[0], row: k.cell[1] })),
    terrain: sprites.terrain,
    ring: { attacker: sprites.sides.attacker.ring, defender: sprites.sides.defender.ring },
    size: 10,
  });
  $("br-points").innerHTML =
    `<div class="title">${esc(t(loc, "tac.ui.brief.points_title"))}</div>` +
    battle.key_points
      .map((k, i) => {
        const c = view.cells.find((x) => x.col === k.cell[0] && x.row === k.cell[1]);
        const held = c?.control === player ? "tac.ui.brief.held_by_you" : "tac.ui.brief.held_by_enemy";
        return `<div class="kp"><b>${i + 1}</b><span>${esc(t(loc, k.name))}<small>${esc(t(loc, held))}</small></span></div>`;
      })
      .join("") +
    `<div class="entry">${esc(t(loc, "tac.ui.brief.entry"))}</div>`;
  $("br-rules").innerHTML = briefingBasics(loc, tacRules)
    .map((l) => `<li>${esc(l)}</li>`)
    .join("");
  $("br-summary").textContent = t(loc, battle.summary ?? battle.briefing);
  $("br-text").textContent = battle.summary ? t(loc, battle.briefing) : "";
  $("br-thresholds-title").textContent = t(loc, "tac.ui.brief.thresholds");
  $("br-thresholds").innerHTML = [t(loc, "tac.ui.brief.score", { kp: tacRules.result.key_point, st: tacRules.result.step }), ...briefingRules(loc, tacRules).slice(1)].map((l) => `<li>${esc(l)}</li>`).join("");
  $("br-more").textContent = t(loc, "tac.ui.more");
  $("br-more").addEventListener("click", () => {
    const open = $("br-details").style.display === "block";
    $("br-details").style.display = open ? "none" : "block";
    $("br-summary").style.display = open || !battle.summary ? "" : "none";
    $("br-more").textContent = t(loc, open ? "tac.ui.more" : "tac.ui.less");
  });
  $("br-resign").textContent = t(loc, "tac.ui.resign");
  $("br-resign").style.display = "none";
  $("br-resign").addEventListener("click", () => {
    void (FAST && !shell.telegram ? Promise.resolve(true) : shell.confirm(t(loc, "tac.ui.resign_confirm"))).then((ok) => {
      if (!ok || view.result) return;
      show("briefing", false);
      journal.push({ role: player, events: parseEvents(game.resign()) });
      persist();
      void redraw();
    });
  });
  $("br-coach-off").textContent = t(loc, "tac.ui.coach.skip");
  $("br-coach-off").style.display = "none";
  $("br-coach-off").addEventListener("click", () => {
    coach = { ...coach, off: true };
    saveCoach(coach);
    $("br-coach-off").style.display = "none";
    void redraw();
  });
  $("btn-menu").textContent = t(loc, "tac.ui.menu");
  $("btn-menu").hidden = shell.telegram;
  $("btn-menu").addEventListener("click", () => openMenu());
  const att = battle.sides.find((s) => s.role === player);
  $("br-side").textContent = t(loc, "tac.ui.play_as", { side: att ? t(loc, att.name) : "" });
  $("br-start").textContent = t(loc, "tac.ui.start");
  // P2 2026-12-06: the battle is chosen on the «Исторические бои» page; the briefing leads back to it.
  $("br-list").textContent = t(loc, "tac.ui.list.back");
  $("br-list").addEventListener("click", () => goList());
  $("br-sources-title").textContent = t(loc, "tac.ui.sources.title");
  $("br-sources").innerHTML = sourcesHtml(loc, sourceLines(loc, `tac.${BATTLE}`, battle.sources ?? []));
  $("br-reference").textContent = t(loc, "tac.ui.reference");
  $("ref-title").textContent = t(loc, battle.title);
  $("ref-text").textContent = t(loc, battle.reference);
  $("ref-close").textContent = t(loc, "tac.ui.close");
  $("res-reference").textContent = t(loc, "tac.ui.reference");
  $("res-again").textContent = t(loc, "tac.ui.result.again");
  $("res-list").textContent = t(loc, "tac.ui.list.back");
  $("res-list").addEventListener("click", () => goList());
  $("br-restart").textContent = t(loc, "tac.ui.restart");
  $("br-restart").style.display = "none";
  $("br-start").addEventListener("click", () => {
    const first = !started;
    started = true;
    show("briefing", false);
    if (!first) return;
    wholeMap = false;
    updateWholeButton();
    setCam(startCam());
  });
  $("br-reference").addEventListener("click", () => show("reference", true));
  $("res-reference").addEventListener("click", () => show("reference", true));
  $("ref-close").addEventListener("click", () => show("reference", false));
  /** A new battle with the same seed (T-RES-04); the save is dropped. */
  function restart() {
    game.free();
    game = newGame();
    cmds = [];
    journal = [];
    lastDebrief = null;
    persist();
    sel = { ...EMPTY };
    card = null;
    expanded = false;
    summary = null;
    lastEnemyFrom = null;
    acted = false;
    felt = false;
    show("result", false);
    show("briefing", false);
    refreshOptions();
    void redraw().then(() => setCam(startCam()));
  }
  $("res-again").addEventListener("click", restart);
  $("br-restart").addEventListener("click", () => {
    void shell.confirm(t(loc, "tac.ui.restart_confirm")).then((ok) => ok && restart());
  });
  let felt = false;
  function showResult() {
    if (!view.result) return;
    const result = view.result;
    if (!felt) {
      felt = true;
      shell.haptic(result.outcome === "attacker_victory" || result.outcome === "attacker_decisive" ? "win" : "lose");
      // The list's status (P2 2026-12-06): the finished battle's outcome, kept locally and in the cloud.
      const outcome = result.outcome;
      void readResults(stores)
        .then((r) => writeResults(stores, recordResult(r, BATTLE, outcome, Date.now())))
        .catch(() => {});
    }
    const lines = resultLines(loc, result);
    $("res-title").textContent = lines[0]!;
    // The margin; the points and the points taken are in the debrief.
    $("res-lines").innerHTML = `<p>${esc(lines[1] ?? "")}</p>`;
    lastDebrief = debrief(loc, {
      player,
      journal,
      result,
      units: new Map(battle.units.map((u, i) => [i + 1, { role: u.role, name: t(loc, u.name) }])),
      keyPoints: battle.key_points.map((k) => ({ col: k.cell[0], row: k.cell[1], name: t(loc, k.name) })),
      rules: tacRules,
    });
    const history = loc[`tac.${BATTLE}.history_line`];
    const list = (id: string, xs: string[]) => `<ul id="${id}">${xs.map((l) => `<li>${esc(l)}</li>`).join("")}</ul>`;
    $("res-debrief").innerHTML =
      `<div class="subtitle">${esc(t(loc, "tac.ui.debrief.score_title"))}</div>${list("res-score", lastDebrief.score)}` +
      `<div class="subtitle">${esc(t(loc, "tac.ui.debrief.moments_title"))}</div>${list("res-moments", lastDebrief.moments)}` +
      (history ? `<div class="subtitle">${esc(t(loc, "tac.ui.debrief.history_title"))}</div><p id="res-history">${esc(history)}</p>` : "");
    show("result", true);
  }
  /** The «Исторические бои» list (P2 2026-12-06): the unfinished battle stays saved. */
  function goList() {
    location.assign(pageUrl(location.href, null));
  }
  if (restored) {
    // An unfinished battle came back (T-UI-03): straight to the map, a word in the sheet.
    started = true;
    info = t(loc, "tac.ui.restored", { turn: view.turn });
    refreshOptions();
    await redraw();
    info = "";
    setCam(startCam(), false);
  } else {
    if (notice) info = t(loc, notice);
    show("briefing", true);
    refreshOptions();
    await redraw();
    info = "";
    // Behind the briefing: the whole map.
    setCam(wholeCam(), false);
  }

  // Dev hook for the e2e check (client/e2e/tactical.mjs): the state and screen positions.
  (window as unknown as { __tac: unknown }).__tac = {
    view: () => JSON.parse(game.view()) as BattleView,
    moves: (id: number) => JSON.parse(game.moves(id)) as MoveView[],
    targets: (id: number) => JSON.parse(game.targets(id)) as TargetView[],
    playerToAct: () => game.playerToAct(),
    /** The selected unit (MainButton «Следующий батальон», P1 2026-12-06). */
    selected: () => sel.unit,
    /** The cell a tap at client (x, y) would pick, and whether the selected unit can move there. */
    pick: (x: number, y: number) => {
      const r = app.canvas.getBoundingClientRect();
      const hit = cellUnder({ x: x - r.left, y: y - r.top });
      return { hit, move: !!hit && moves.some((m) => m.col === hit.col && m.row === hit.row), moves: moves.length, pending: sel.pending?.kind ?? null };
    },
    /** The enemy phase's summary lines in the sheet, or null. */
    summary: () => summary?.map((l) => l.text) ?? null,
    /** T-TURN-01: the phase label and the toast shown last. */
    phase: () => ({ label: $("tb-phase").textContent, toasts: [...toastLog] }),
    busy: () => busy || redraws > 0,
    moving: () => glide !== null || redraws > 0,
    aiTime: () => ({ maxStepMs: aiTime.maxStep, maxTurnMs: Math.max(0, ...aiTime.turns.values()) }),
    log: () => game.log(),
    /** T-UI-03: the player's commands kept for the save, how many came back from one, the panels' theme. */
    commands: () => cmds.length,
    /** P2 2026-12-06: the debrief shown on the result, the journal's length, «К цели» presses. */
    debrief: () => lastDebrief,
    journal: () => journal.length,
    toGoalUses: () => toGoalUses,
    restored: () => restored,
    theme: () => document.documentElement.dataset.theme,
    /** Resolves when the queued saves are written. */
    saved: () => saving,
    /** Hex width on screen, px. */
    hexPx: () => 2 * HEX * cam.z,
    /** Client rectangle of the map part above the sheet. */
    viewRect: () => {
      const r = app.canvas.getBoundingClientRect();
      return { left: r.left, top: r.top, right: r.left + r.width, bottom: r.top + viewSize().h };
    },
    /** Client y of the entry band's top and bottom. */
    entryBand: () => {
      const b = entryBand(lay, view.rows);
      const r = app.canvas.getBoundingClientRect();
      return { top: r.top + toScreen(cam, { x: 0, y: b.y0 }).y, bottom: r.top + toScreen(cam, { x: 0, y: b.y1 }).y };
    },
    /** Client coordinates of a cell's centre. */
    at: (col: number, row: number) => {
      const p = toScreen(cam, cellCenter(lay, col, row));
      const r = app.canvas.getBoundingClientRect();
      return { x: r.left + p.x, y: r.top + p.y };
    },
  };
}

(BATTLE_PARAM ? boot() : bootList(LANG)).catch((e: unknown) => {
  document.body.innerHTML = `<pre style="color:#e08a7a;padding:12px">${String(e)}</pre>`;
  console.error(e);
});
