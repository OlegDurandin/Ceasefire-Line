// Hotseat play on a scenario (stage 3): select, move, attack, forecast,
// reinforce, transfer, HQ pins, bridges, purchases, tech boosts, reports,
// end phase, outcome. All rules run in the core (WASM); actions are enabled
// by the core's own dry run (`Game.check`). The HUD follows the approved mock
// (R-UI-04): top bar, action bar, bottom window in attack or hex mode.

import { appStorage } from "./storage";
import { Assets, Container, Graphics, type Texture } from "pixi.js";

import type { Camera, View } from "./camera";
import type { AirForecast, AirTarget, AirUnitView, BaseView, BridgeTarget, EconomyView, Forecast, GameStateView, HeliTarget, LiveUnit, Reach, Target, TransferTargets } from "./game-view";
import { axialToOffset, hexCenter, hexCorners, offsetToAxial, pixelToAxial } from "./hex";
import { attrText, num, turnDate, type Rules } from "./explain";
import { applyFacing, faceEnemy, type Facing } from "./facing";
import { encodeSave, type SaveDifficulty } from "./save";
import { PhaseReplays, ReplayCursor, type ReplaySave, type ReplaySpan } from "./replay";
import { fill, formatEvent, type UnitRef } from "./log";
import { ceasefireAt, closedBorderHexes, closedBorderSides, closedHexes, drawClosedBorder, drawControl, veilHexes } from "./render/control";
import { decisionsHtml, decisionState } from "./ui/decisions";
import { drawHqLinks, drawIntent, drawObjectives, drawPlaces, drawSupply, drawTrail, drawUmbrellas, drawZoc, placeLines, type AiPlanView, type MapPlace } from "./render/layers";
import { drawLabels, type MapLabel } from "./render/labels";
import { aiTiming, devMode, eventShown, isOn, storeSetting, type AiSpeed, type EventWindows, type Lang, type Settings } from "./settings";
import { editOptions, pageUrl } from "./start";
import { optionsFrom, settingsOf } from "./ui/options-screen";
import { focusOf, trailOf, type TrailMark } from "./trail";
import { PhaseLog } from "./phase-summary";
import { phaseSummaryHtml } from "./ui/phase-summary";
import { AttackWindow, lossInt, type AirCardData, type CardData, type Explained } from "./ui/attack-window";
import { ACTIONS, actionBarHtml, DEV_LAYERS, layerForKey, layerKeysHelp, type ActionId, type ActionState } from "./ui/action-bar";
import { hexCardHtml, type CanalSide, type HexFacts, type TerrainInfo } from "./ui/hex-info";
import { Minimap, type Rect } from "./ui/minimap";
import { refusalText } from "./ui/refusal";
import { flagCss, topBarHtml, type Layer, type Tab } from "./ui/top-bar";
import { drawBridges, setGridActive, type MapTextures } from "./render/map";
import { drawMapObjects, drawSmoke, mapObjectDraws, type MapObjectData } from "./render/objects";
import { viewAt, warLegendHtml, WarMap, warSwitch, warView, WAR_CLICK_SCALE, WAR_SWITCH_PAUSE_MS, type Biome, type TerrainEdgeLayers } from "./render/warmap";
import { drawAim, drawOverlays, drawPath } from "./render/overlays";
import type { FlagStripes } from "./render/token-geom";
import { airTokenCenter, airTokenRadius, drawAirTokens, drawUnits, expStars, readiness, stackedVesselPoint, type AirToken, type Token } from "./render/units";
import { app6TokenHtml, tokenHtml } from "./ui/token-svg";
import { nextUnitStyle, pickSprite, styledSprite, type MiniIndex, type SpritesFile, type UnitStyle } from "./sprites";
import { effectLine, paragraphs, showStory, type Effect, type EventWindow } from "./history";
import { academyWindowHtml, lockCss, nextPlayable, resultHtml, type AcademyCard, type AcademyCatalog, type AcademyStatus, type LessonResult } from "./ui/academy";
import { glowCss, type LessonMeta, type TutorialStatus } from "./ui/tutorial";
import type { HexView } from "./view";
import type { Game } from "./wasm/ceasefire_wasm.js";
import { ROOT } from "./paths";

type Locale = Record<string, string>;

interface Selection {
  unit: LiveUnit;
  reach: Reach[];
  targets: Target[];
  /** Target picked for the forecast; a second tap or the button confirms. */
  aimed: Target | null;
}

type Cell = { col: number; row: number };
type GameEvent = { type: string } & Record<string, unknown>;
/** Hide replays of operations that produced no information for the watching side. */
function replayActions(start: Game, journal: unknown[], fog: boolean): unknown[][] {
  if (!fog) return journal.map((command) => [command]);
  const probe = start.forkReplay();
  try {
    let previous = probe.state();
    const actions: unknown[][] = [];
    let batch: unknown[] = [];
    for (const command of journal) {
      batch.push(command);
      const events = JSON.parse(probe.apply(JSON.stringify(command))) as GameEvent[];
      const current = probe.state();
      if (current !== previous || events.some((event) => event.type !== "fog_action")) {
        actions.push(batch);
        batch = [];
      }
      previous = current;
    }
    const last = actions.at(-1);
    if (last) last.push(...batch);
    return actions;
  } finally {
    probe.free();
  }
}

type ReplaySpeed = Exclude<AiSpeed, "instant">;

interface ReplayFrame {
  state: GameStateView;
  facing: Map<number, Facing>;
  trail: TrailMark[];
}

interface ReplayPosition {
  game: Game;
  frame: ReplayFrame;
}

interface ReplaySession {
  cursor: ReplayCursor<ReplayPosition, unknown[], GameEvent[]>;
  start: Game;
  view: View;
  selected: number | null;
  air: number | null;
  toolbar: HTMLElement;
}


/** Data the panels explain numbers with (R-UI-04). */
export interface PlayContext {
  rules: Rules;
  /** R-UI-02: map objects of the scenario and their pictures by asset id. */
  mapObjects?: MapObjectData[];
  objectTextures?: Map<string, Texture>;
  /** R-UI-07: the scenario briefing (menu «Брифинг»), event windows by event id, reference keys. */
  history?: {
    briefing?: () => Promise<void>;
    events: Map<string, EventWindow>;
    /** Class → localisation key of its note (units.json `info`). */
    classInfo: Map<string, string>;
    /** Unit picture id → localisation key of its note (sprites.json `model_info`). */
    modelInfo: Record<string, string>;
    /** R-UI-07 «Окна событий» (`?story=0`: notices only, for checks). */
    windows: EventWindows;
  };
  /** Terrain id → max entrenchment (data/terrain.json). */
  maxEntrench: Map<string, number>;
  startDate?: string;
  suddenDeathPct: number;
  /** R-UI-03: unit pictures — miniatures (default) or medallions. */
  style: UnitStyle;
  /** Key of the autosave in the client storage (storage.ts). */
  saveKey: string;
  /** Key of the client settings in the client storage (storage.ts). */
  settingsKey: string;
  /** R-UI-05: speed of the AI's phase on screen. */
  aiSpeed: AiSpeed;
  /** Options screen switches (stored per browser). */
  settings: Settings;
  /** R-UI-05: the interface language in use (`ru` holds its strings over Russian). */
  lang: Lang;
  /** Menu «Главное меню» and the outcome's «Новая игра»: the main menu. */
  newGame: () => Promise<void>;
  /** GDD section 16: the difficulty kept in the save (level and the core's options). */
  difficulty: SaveDifficulty;
  /** R-ECO-01: a resumed old save's income bonus (kept so the save still replays). */
  oldAiBonus: number;
  /** R-UI-03: default facing per side id (scenario.json `sides[].facing`). */
  sideFacing: Facing[];
  /** R-UI-03: facing restored from the save (unit id → facing). */
  savedFacing: Map<number, Facing>;
  savedReplay: ReplaySave | null;
  legacyReplayMidPhase: boolean;
  replayStart: (commands: string) => Game;
  /** R-AI-01: the side the computer plays, or null for hotseat. */
  aiSide: number | null;
  /** R-AI-01: the game's AI seed (kept in the save). */
  aiSeed: number;
  /** R-UI-03: flag stripes per side id (scenario.json `sides[].flag`). */
  flags: (FlagStripes | null)[];
  /** Class → full AP (data/units.json), for «AP тек. / макс.». */
  classAp: Map<string, number>;
  minis: MiniIndex;
  /** R-UI-04 hex mode: the map's hexes by "col,row", hexes with a road or a track. */
  hexes: Map<string, HexView>;
  roadHexes: Set<string>;
  trackHexes: Set<string>;
  /** R-MOVE-02: canal sides of the map (offset hexes), for the hex card. */
  canals?: { a: [number, number]; b: [number, number] }[];
  rivers: TerrainEdgeLayers["rivers"];
  rails: TerrainEdgeLayers["rails"];
  /** data/terrain.json per terrain id, road and track AP. */
  terrain: Map<string, TerrainInfo>;
  roadAp: number;
  trackAp: number;
  terrainTexture: (terrain: string) => string | null;
  /** Minimap: the world rect of the map and the baked overview image. */
  minimap: { world: Rect; image: { url: string; rect: Rect } | null };
  /** R-UI-02: the map's biome for the war map colours (map.json `geo.biome`; DEM maps — desert). */
  biome?: Biome;
  /** R-UI-02: named places for the map labels (cities, supply sources, objectives). */
  places: MapPlace[];
  /** R-UI-04: inline CSS of a hex card's thumbnail cut from the baked map (null: none). */
  hexPicture?: (col: number, row: number) => string | null;
  /** R-UI-02: text labels of seas and regions (map.json `labels`). */
  labels: MapLabel[];
  /** R-TUT-02…10: an academy lesson (the game has `setTutorial`); its own save, no briefing. */
  tutorial?: TutorialContext;
  /** Stage 4b: nations — of each tagged hex ("col,row" → id) and their sides (scenario.json `nations`). */
  nations?: { hexes: Map<string, string>; sides: Map<string, number> };
  /** R-EVT-02: each decision's effects (events.json `decisions[].effects`), for the «Эффект» line. */
  decisionEffects?: Map<string, Effect[]>;
  /** «Отчёт о целях войны» again from the in-game menu (scenarios with a role text). */
  warAims?: () => Promise<void>;
}

/** R-TUT-03: what the lesson window needs besides the core's status. */
export interface TutorialContext {
  id: string;
  meta: LessonMeta;
  /** Another lesson by id (the result screen's «следующий урок»). */
  open: (id: string) => void;
  /** R-ACAD-01…07: the academy lesson — its card, the objectives, the progress hooks. */
  academy: AcademyRun;
}

/** R-ACAD-01…07: what the academy lesson window and its result screen need. */
export interface AcademyRun {
  card: AcademyCard;
  catalog: AcademyCatalog;
  /** tutorial.json objectives (id, text key), for the result screen. */
  objectives: { id: string; text: string }[];
  /** The progress: the step reached, the finished attempt. */
  step: (index: number) => void;
  finish: (r: LessonResult) => void;
  /** A new attempt (the lesson's game forgotten), the academy screen. */
  restart: () => void;
  toCatalog: () => void;
}

const NIGHT_TINT = 0x8796c4;
const LOG_LIMIT = 300;
/** R-UI-04: how long the actual losses stay in the attack window. */
const RESULT_MS = 1100;
/** Short notices («Партия сохранена») and scenario messages (story text, longer to read). */
const NOTICE_MS = 2500;
const MESSAGE_MS = 7000;
/** Facing snapshots kept for «Отменить» (only movements are undone, so a few suffice). */
const FACING_UNDO_LIMIT = 50;
/** Command JSON for the core: hexes are axial. */
const hex = ([col, row]: [number, number]) => offsetToAxial({ col, row });
const attr = (v: unknown) => encodeURIComponent(JSON.stringify(v));
const key = (col: number, row: number) => `${col},${row}`;
/** Axial neighbour offsets (flat-top, Red Blob Games). */
const HEX_DIRS: [number, number][] = [[1, 0], [1, -1], [0, -1], [-1, 0], [-1, 1], [0, 1]];
const css = (c: number) => `#${c.toString(16).padStart(6, "0")}`;
/** A side colour mixed with white for the NM bars, as on the mock. */
const light = (c: number, k = 0.45) => {
  const m = (s: number) => Math.round(((c >> s) & 0xff) * (1 - k) + 255 * k);
  return css((m(16) << 16) | (m(8) << 8) | m(0));
};

export class Play {
  private state!: GameStateView;
  private opponentPhases: PhaseReplays;
  private replay: ReplaySession | null = null;
  private replaySpeed: ReplaySpeed = "x1";
  private replayBusy = false;
  private replayPlaying = false;
  private replayTimer: number | undefined;
  private liveRuns = 0;

  private get game(): Game {
    return this.replay?.cursor.state.game ?? this.liveGame;
  }
  private selection: Selection | null = null;
  private unitsLayer = new Container();
  private overlay = new Graphics();
  /** SC UI item 2: the path of the move under the pointer. */
  private pathG = new Graphics();
  private control = new Graphics();
  private fogShade = new Graphics();
  /** R-UI-02: place names, objective and supply-source lines, city plates (as in SC). */
  private placesLayer = new Container();
  private platesLayer = new Container();
  /** R-UI-02: seas and regions, under everything that moves. */
  private labelsLayer = new Container();
  private bridges = new Container();
  /** R-UI-02: map objects (oil fields), above the tiles and under the units. */
  private objectsLayer = new Container();
  private smoke: Graphics[] = [];
  private textures = new Map<string, Texture>();
  /** Units ever seen, so the log can name destroyed ones. */
  private known = new Map<number, UnitRef>();
  private log: string[] = [];
  private tab: Tab = "map";
  /** R-EVT-02: the decision whose «Принять» waits for the confirmation. */
  private decisionConfirm: string | null = null;
  /** R-ECO-02 variant `arrival_choice`: the source chosen on the purchase screen. */
  private arrivalAt: [number, number] | null = null;
  /** R-MOVE-05: transfer mode for the selected unit. */
  private transfer: TransferTargets | null = null;
  /** R-AIR-04: helicopter transfer mode for the selected unit. */
  private heli: HeliTarget[] | null = null;
  /** R-AIR-01: rebase mode for the selected aircraft. */
  private rebase: BaseView[] | null = null;
  /** R-UI-03: where each unit faces after its last move or attack. */
  private facing = new Map<number, Facing>();
  /** Facing before each command, so «Отменить» turns the unit back too. */
  private facingUndo: Map<number, Facing>[] = [];
  /** R-UI-02 map layers the player switched on. */
  private layers = new Set<Layer>(["objectives"]);
  /** R-UI-05 «следы хода»: marks of the phase going on and of the previous one. */
  private trailNow: TrailMark[] = [];
  private trailLast: TrailMark[] = [];
  /** R-UI-04 «Итоги фазы противника»: summaries of finished phases. */
  private phases = new PhaseLog();
  private aw: AttackWindow;
  /** The target the pointer is over (preview without aiming). */
  private hovered: number | null = null;
  /** Selection and targets the tokens were last drawn with. */
  private haloKey = "";
  private layerBox = new Container();
  /** R-UI-04: the bottom window shows the unit (attack mode) or hexes. */
  private info: "unit" | "hex" = "unit";
  /** Hex mode: the selected hex and the hex under the pointer. */
  private picked: Cell | null = null;
  private pointer: Cell | null = null;
  /** The line bottom left: the hex last hovered, tapped or long-pressed. */
  private lineCell: Cell | null = null;
  /** Own supply and enemy ZOC of the active side, per refresh (hex mode). */
  private supplyHere: Map<string, number> | null = null;
  /** Supply of each side by hex, for a city's holder share (idle hex card). */
  private supplyBySide = new Map<number, Map<string, number>>();
  private placeAt: Map<string, MapPlace> | null = null;
  private zocHere: Set<string> | null = null;
  /** R-SUP-04: supply after entering hexes that are not own, by `key`. */
  private forecastHere = new Map<string, number>();
  private minimap: Minimap;
  /** A result is on show in the attack window (the window stays in attack mode). */
  private showingResult = false;
  /** R-AI-01: the AI is playing its phase. */
  private aiRunning = false;
  /** R-AIR-01/02: the selected aircraft, its targets and the aimed one. */
  private airSel: { a: AirUnitView; targets: AirTarget[]; aimed: AirTarget | null } | null = null;
  private airLayer = new Container();
  private airRing = new Graphics();
  private portMarks = new Graphics();
  private navalAction: { mode: "embark" | "land"; hexes: [number, number][] } | null = null;
  /** R-UI-04: the forecast on the map (line, ring, odds label). */
  private aimLayer = new Container();
  /** Air tokens on the map, for hit tests. */
  private airSpots: { id: number; x: number; y: number }[] = [];
  /** R-TUT-03: the lesson's status, the pulsing hex, the forecast target on screen. */
  private tut: TutorialStatus | null = null;
  private tutHex = new Graphics();
  private tutFolded = false;
  private tutDone = false;
  /** R-TUT-02, R-ACAD-02: the academy window — explanation open, task shown (independent), the step whose actions ran. */
  private tutExplain = false;
  private tutHint = false;
  private tutActed: number | null = null;
  private forecastTarget: number | null = null;
  /** R-UI-02 / R-UI-04 «Карта войны»: its layers, the normal view to go back to while it is open. */
  private war: WarMap;
  private warFrom: View | null = null;
  /** Wheel / pinch steps are ignored until then (ms, after a switch). */
  private warPauseUntil = 0;

  constructor(
    private liveGame: Game,
    private world: Container,
    private camera: Camera,
    private sprites: SpritesFile,
    private ru: Locale,
    private sideKeys: string[],
    private colors: number[],
    private size: number,
    private mapTex: MapTextures,
    private ctx: PlayContext,
  ) {
    world.addChild(this.bridges);
    world.addChild(this.control);
    world.addChild(this.fogShade);
    world.addChild(this.labelsLayer);
    world.addChild(this.objectsLayer);
    world.addChild(this.layerBox);
    world.addChild(this.overlay);
    world.addChild(this.pathG);
    world.addChild(this.platesLayer);
    world.addChild(this.unitsLayer);
    world.addChild(this.portMarks);
    // Names over the tokens, as in SC (a token never hides its town's name or objective line).
    world.addChild(this.placesLayer);
    world.addChild(this.airRing);
    world.addChild(this.airLayer);
    world.addChild(this.aimLayer);
    world.addChild(this.tutHex);
    if (ctx.tutorial) {
      // R-TUT-03: the step's hex pulses (alpha only; the hex is redrawn on step change).
      const pulse = (t: number) => {
        this.tutHex.alpha = 0.7 + 0.3 * Math.sin(t / 240);
        requestAnimationFrame(pulse);
      };
      requestAnimationFrame(pulse);
      document.getElementById("tutorial")!.addEventListener("click", (ev) => this.tutorialClick(ev));
    }
    // R-UI-02: smoke over burning fields drifts up (a still picture with reduced motion).
    const still = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!still) {
      const drift = (t: number) => {
        for (const g of this.smoke) drawSmoke(g, this.size, t);
        requestAnimationFrame(drift);
      };
      requestAnimationFrame(drift);
    }
    this.facing = new Map(ctx.savedFacing);
    this.opponentPhases = new PhaseReplays(ctx.savedReplay, ctx.legacyReplayMidPhase);
    // Against the AI its moves are traced on the map by default.
    if (ctx.aiSide !== null && isOn(ctx.settings, "trail")) this.layers.add("trail");
    camera.onTap = (x, y) => this.tap(x, y);
    this.war = new WarMap(
      [...ctx.hexes.values()].map((h) => ({ col: h.col, row: h.row, terrain: h.terrain })),
      size,
      colors,
      ctx.flags,
      ctx.biome ?? "desert",
      ctx,
    );
    world.parent?.addChild(this.war.root);
    camera.onZoom = (f, x, y) => this.zoomSwitch(f, x, y);
    // The free area changes with the window: the war map is fitted again.
    window.addEventListener("resize", () => {
      if (this.warFrom) requestAnimationFrame(() => this.fitWar());
    });
    window.addEventListener("keydown", (e) => this.key(e));
    this.aw = new AttackWindow(document.getElementById("attack")!, ru, ctx.rules);
    // R-UI-07: «i» on a unit card opens its reference note.
    document.getElementById("attack")!.addEventListener("click", (ev) => {
      const b = (ev.target as HTMLElement).closest<HTMLElement>(".aw-about");
      const u = b ? this.state.units.find((x) => String(x.id) === b.dataset.unit) : undefined;
      if (u) this.unitInfo(u);
    });
    camera.onHover = (x, y) => this.hover(x, y);
    // Touch: a long press is the hover («гекс под курсором» and a target's forecast).
    camera.onLongPress = (x, y) => this.hover(x, y);
    const mm = ctx.minimap;
    this.minimap = new Minimap(mm.world, mm.image?.rect ?? null, mm.image?.url ?? null, this.t("ui.minimap"), (x, y) => {
      if (this.warFrom) {
        const a = this.camera.area();
        this.closeWar(viewAt(x, y, a.x + a.w / 2, a.y + a.h / 2, Math.max(this.warFrom.scale, WAR_CLICK_SCALE)));
      } else this.camera.centerOn(x, y);
    });
  }

  private t(key: string, fallback = key): string {
    return this.ru[key] ?? fallback;
  }

  /** A place's name at an axial hex (locale `place.<scenario>.<col>_<row>`), else its offset. */
  private placeName(h: { q: number; r: number }): string {
    const o = axialToOffset(h);
    return this.ctx.places.find((p) => p.hex[0] === o.col && p.hex[1] === o.row)?.name ?? `[${o.col}, ${o.row}]`;
  }

  private sideName(id: number | null): string {
    if (id === null) return this.t("ui.nobody", "—");
    const key = this.sideKeys[id];
    return key ? this.t(`side.${key}`, key) : String(id);
  }

  /** Stage 4b: the nations out of the war (none in older saves' views). */
  private get ceasefires() {
    return this.state.ceasefires ?? [];
  }

  /** A nation's name (locale `nation.<id>`, else the id). */
  private nationName(id: string): string {
    return this.ru[`nation.${id}`] ?? id;
  }

  /** The side whose eyes the map is drawn for: the player against the AI, else the side to move. */
  private get viewer(): number {
    if (this.state.fog) return this.state.fog.viewer;
    const ai = this.ctx.aiSide;
    return ai === null ? this.state.active_side : (this.state.sides.find((x) => x.id !== ai)?.id ?? this.state.active_side);
  }

  /** R-EVT-01: the ceasefire nation of a unit (its nation, or the frozen hex it stands in), else null. */
  private frozenNation(u: { nation: string | null; col: number; row: number }): string | null {
    const c = this.ceasefires;
    if (!c.length) return null;
    if (u.nation && c.some((x) => x.nation === u.nation)) return u.nation;
    return ceasefireAt(c).get(key(u.col, u.row)) ?? null;
  }

  private frozen(u: LiveUnit): boolean {
    return this.frozenNation(u) !== null;
  }

  /** R-MOVE-06: hexes the viewer's ground units may not enter through a closed border ("col,row" → nation). */
  private closedHere(): Map<string, string> {
    const n = this.ctx.nations;
    if (!n || !(this.state.closed_borders ?? []).length) return new Map();
    const own = new Map(this.state.control.map(([[c, r], side]) => [key(c, r), side] as const));
    return closedHexes(this.viewer, this.state.closed_borders, n.hexes, n.sides, own, this.ceasefires);
  }

  private get mapUnits(): LiveUnit[] {
    return this.state.naval?.length ? [...this.state.units, ...this.state.naval] : this.state.units;
  }

  private drawFog() {
    this.fogShade.clear();
    if (!this.state.fog) return;
    const visible = new Set(this.state.fog.visible_hexes.map(([col, row]) => key(col, row)));
    for (const [id, hex] of this.ctx.hexes) {
      if (visible.has(id)) continue;
      const polygon = hexCorners(hexCenter(offsetToAxial(hex), this.size), this.size)
        .flatMap(({ x, y }) => [x, y]);
      this.fogShade.poly(polygon).fill({ color: 0x121821, alpha: 0.32 });
    }
  }

  private openHandoff(side: number) {
    const shield = document.createElement("section");
    shield.id = "fog-handoff";
    shield.setAttribute("role", "dialog");
    shield.setAttribute("aria-modal", "true");
    shield.setAttribute("aria-labelledby", "fog-handoff-title");
    const title = document.createElement("h2");
    title.id = "fog-handoff-title";
    title.textContent = fill(this.t("ui.fog.handoff"), { side: this.sideName(side) });
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = this.t("ui.fog.ready");
    button.disabled = true;
    button.onclick = () => {
      shield.remove();
      document.body.classList.remove("fog-handoff-open");
      document.getElementById("open-replay")?.focus();
    };
    shield.append(title, button);
    document.body.classList.add("fog-handoff-open");
    document.body.append(shield);
  }

  private drawInfrastructure() {
    this.portMarks.clear();
    for (const port of this.state.ports ?? []) {
      const c = hexCenter(offsetToAxial({ col: port.hex[0], row: port.hex[1] }), this.size);
      const x = c.x - this.size * 0.6;
      const y = c.y - this.size * 0.37;
      const r = this.size * 0.21;
      const color = port.blockaded ? 0xffaa85 : 0xeff9ff;
      this.portMarks.circle(x, y, r).fill(0x193949).stroke({ width: 1.5, color });
      this.portMarks.moveTo(x, y - r * 0.54).lineTo(x, y + r * 0.55)
        .moveTo(x - r * 0.53, y).lineTo(x + r * 0.53, y)
        .moveTo(x - r * 0.54, y + r * 0.23).quadraticCurveTo(x, y + r * 0.94, x + r * 0.54, y + r * 0.23)
        .stroke({ width: 1.6, color });
    }
    for (const fort of this.state.fortifications ?? []) {
      const c = hexCenter(offsetToAxial({ col: fort.hex[0], row: fort.hex[1] }), this.size);
      const x = c.x - this.size * 0.62;
      const y = c.y - this.size * 0.39;
      const r = this.size * 0.22;
      const color = fort.completed ? 0xf1d697 : 0xe7d5ac;
      this.portMarks.roundRect(x - r, y - r, 2 * r, 2 * r, r * 0.26)
        .fill(0x302a1b).stroke({ width: 1.5, color });
      this.portMarks.moveTo(x - r * 0.57, y + r * 0.5).lineTo(x - r * 0.57, y - r * 0.45)
        .lineTo(x - r * 0.19, y - r * 0.45).lineTo(x - r * 0.19, y - r * 0.05)
        .lineTo(x + r * 0.19, y - r * 0.05).lineTo(x + r * 0.19, y - r * 0.45)
        .lineTo(x + r * 0.57, y - r * 0.45).lineTo(x + r * 0.57, y + r * 0.5)
        .stroke({ width: 1.6, color, alpha: fort.completed ? 1 : 0.55 });
    }
  }

  private fortAt(col: number, row: number) {
    return this.state.fortifications?.find(({ hex: [c, r] }) => col === c && row === r);
  }

  async refresh() {
    this.state = this.replay?.cursor.state.frame.state ?? JSON.parse(this.game.state()) as GameStateView;
    this.supplyHere = null;
    this.supplyBySide.clear();
    this.zocHere = null;
    this.forecastHere.clear();
    if (!this.replay) for (const u of this.mapUnits) this.known.set(u.id, { class: u.class, side: u.side });
    this.bridges.removeChildren().forEach((c) => c.destroy({ children: true }));
    const building = (this.state.pending_bridges ?? []).map((p) => ({ a: p.a, b: p.b, state: "building" as const }));
    this.bridges.addChild(drawBridges([...this.state.bridges, ...building], this.mapTex, this.size));
    this.objectsLayer.removeChildren().forEach((c) => c.destroy({ children: true }));
    this.smoke = [];
    const objects = mapObjectDraws(this.ctx.mapObjects ?? [], this.state.objectives);
    if (objects.length) this.objectsLayer.addChild(drawMapObjects(objects, this.ctx.objectTextures ?? new Map(), this.size, this.smoke));
    await this.drawUnits();
    this.drawInfrastructure();
    const owners = new Map(this.state.control.map(([[c, r], s]) => [`${c},${r}`, s] as const));
    // R-EVT-01: nations in ceasefire under the same grey veil as neutral territory;
    // R-MOVE-06: a dashed red line along a closed border, seen by both sides.
    drawControl(this.control, this.size, owners, this.colors, veilHexes(this.state.neutral, this.ceasefires), isOn(this.ctx.settings, "sideColors"));
    this.drawFog();
    const n = this.ctx.nations;
    const closed = n ? closedBorderHexes(this.state.closed_borders ?? [], n.hexes, n.sides, owners, this.ceasefires) : new Map<string, string>();
    const nationSide = (k: string) => this.ctx.nations?.sides.get(closed.get(k) ?? "");
    drawClosedBorder(this.control, this.size, closedBorderSides(closed, (from, to) => (this.ctx.terrain.get(this.ctx.hexes.get(to)?.terrain ?? "")?.ap ?? 0) > 0 && owners.get(to as `${number},${number}`) !== nationSide(from)));
    for (const [layer, part] of [[this.platesLayer, "plates"], [this.placesLayer, "names"]] as const) {
      layer.removeChildren().forEach((c) => c.destroy({ children: true }));
      layer.addChild(drawPlaces(this.size, this.ctx.places, owners, this.colors, this.ru, part));
    }
    this.labelsLayer.removeChildren().forEach((c) => c.destroy({ children: true }));
    const at = (col: number, row: number) => hexCenter(offsetToAxial({ col, row }), this.size);
    this.labelsLayer.addChild(
      drawLabels(
        this.size,
        this.ctx.labels,
        this.ru,
        this.state.units.map((u) => at(u.col, u.row)),
        this.ctx.places.filter((p) => p.name || placeLines(p, this.ru).length).map((p) => at(p.hex[0], p.hex[1])),
      ),
    );
    this.drawLayers();
    this.drawTop();
    this.world.tint = this.state.night ? NIGHT_TINT : 0xffffff;
    if (this.warFrom) this.drawWar();
    if (this.airSel) {
      const plane = this.state.air.find((a) => a.id === this.airSel!.a.id);
      if (plane && plane.side === this.state.active_side) this.selectAir(plane);
      else this.deselect();
    } else if (this.selection) {
      const still = this.mapUnits.find((u) => u.id === this.selection!.unit.id);
      if (still && still.side === this.state.active_side) this.select(still);
      else this.deselect();
    } else {
      this.drawActionBar();
      this.showWindow();
    }
    if (this.replay) return;
    this.drawPanel();
    this.tutorialSync();
    // R-ACAD-04: a lesson over before its last step shows its result («не пройден»).
    if (this.state.outcome && !this.tutDone && this.ctx.tutorial) this.academyResult(this.ctx.tutorial.academy);
    else if (this.state.outcome && !this.tutDone) this.showOutcome();
    else if (this.aiTurn()) void this.playAi();
  }

  /** R-AI-01: it is the computer's phase (input is blocked). */
  private aiTurn(): boolean {
    return this.ctx.aiSide !== null && this.state?.active_side === this.ctx.aiSide;
  }

  /** R-AI-01, R-UI-05: the AI plays its phase one command at a time; at
   * ×1/×2/×4 the camera follows the action and combats show their result. */
  private async playAi() {
    if (this.aiRunning || this.replay) return;
    // R-ACAD-02: a passive lesson opponent comes from the core; the live AI (`opponent: ai`) plays as in a game.
    if (this.ctx.tutorial && this.ctx.tutorial.meta.opponent !== "ai") return this.playLessonOpponent();
    this.aiRunning = true;
    this.deselect();
    this.toast(`${this.t("ui.ai_turn")}: ${this.sideName(this.state.active_side)}`);
    const timing = aiTiming(this.ctx.aiSpeed);
    const wait = (ms: number) => (ms > 0 ? new Promise((r) => window.setTimeout(r, ms)) : Promise.resolve());
    try {
      const max = this.game.aiMaxCommands();
      for (let k = 0; k < max && this.aiTurn() && !this.state.outcome; k++) {
        const json = this.game.aiNext();
        const cmd = JSON.parse(json) as { type: string } & Record<string, unknown>;
        const end = cmd.type === "end_phase";
        if (timing.follow) this.focusAction(cmd);
        await wait(timing.stepMs);
        const cards = this.fightCards(cmd);
        const events = await this.run(() => this.game.apply(json), end);
        if (end) break;
        // R-MODE-01: an opaque AI order can fail or emit no visible events.
        // The policy has received any refusal and may choose another unit.
        if (!events.length) {
          if (cmd.type === "fog_ai") continue;
          await this.run(() => this.game.endPhase(), true);
          break;
        }
        if (cards && timing.resultMs > 0) await this.showAiResult(events, cards[0]!, cards[1]!, timing.resultMs);
      }
      if (this.aiTurn() && !this.state.outcome) await this.run(() => this.game.endPhase(), true);
    } finally {
      this.aiRunning = false;
    }
    if (this.aiTurn() && !this.state.outcome) void this.playAi();
    // Back to the player: what the AI's phase did.
    else if (this.state.outcome) {
      if (!this.ctx.tutorial) this.showOutcome();
    } else {
      this.drawTop();
      if (isOn(this.ctx.settings, "summary") && this.phases.lastOpponent(this.state.active_side)) this.showSummary();
    }
  }

  /** R-ACAD-02: the lesson's opponent (passive: it ends its phase) — commands from the core. */
  private async playLessonOpponent() {
    this.aiRunning = true;
    try {
      for (let k = 0; k < 100 && this.aiTurn() && !this.state.outcome; k++) {
        const json = this.game.tutorialOpponent();
        if (json === "null") break;
        const end = (JSON.parse(json) as { type: string }).type === "end_phase";
        const events = await this.run(() => this.game.apply(json), end);
        if (!events.length) break;
      }
    } finally {
      this.aiRunning = false;
    }
  }

  /** R-TUT-02: the client's facts to the core's tracker, then the lesson window. */
  private tutorialSync() {
    if (!this.ctx.tutorial || !this.state || this.replay) return;
    const facts = { layers: [...this.layers], selected: this.selection?.unit.id ?? null, forecast: this.forecastTarget, tab: this.tab };
    this.tut = JSON.parse(this.liveGame.tutorialFacts(JSON.stringify(facts))) as TutorialStatus;
    this.drawTutorial();
  }

  /** R-TUT-03: lesson window, pulsing hex, glowing button; the end screen once finished. */
  private drawTutorial() {
    const tc = this.ctx.tutorial;
    const s = this.tut;
    if (!tc || !s) return;
    const box = document.getElementById("tutorial")!;
    let style = document.getElementById("tut-glow-style");
    if (!style) {
      style = document.createElement("style");
      style.id = "tut-glow-style";
      document.head.appendChild(style);
    }
    if (s.finished) {
      box.style.display = "none";
      style.textContent = "";
      this.tutHex.clear();
      if (!this.tutDone) this.academyResult(tc.academy);
      return;
    }
    const was = box.dataset.step;
    box.dataset.step = String(s.index);
    const ac = tc.academy;
    const as = s as AcademyStatus;
    // R-TUT-02: the step's actions once, when it starts: camera, layers; the explanation opens in the guided mode.
    const key = as.waiting ? -1 - s.index : s.index;
    if (this.tutActed !== key) {
      this.tutActed = key;
      this.tutHint = false;
      // On a phone the explanation stays behind its button: the window must not cover the map.
      this.tutExplain = as.mode === "guided" && !!as.explain && !as.waiting && window.innerWidth > 760;
      if (!as.waiting) {
        ac.step(s.index);
        this.stepActions(as);
      }
    }
    box.innerHTML = academyWindowHtml(ac.card, as, this.ru, { collapsed: this.tutFolded, explain: this.tutExplain, hint: this.tutHint });
    box.style.display = "block";
    // R-ACAD-02: the independent mode lights nothing until the player asks for the hint.
    const light = as.mode !== "independent" || this.tutHint;
    style.textContent = (light ? glowCss(s.ui) : "") + lockCss(as.lock ?? []);
    this.tutHex.clear();
    if (s.hex && light) {
      const c = hexCenter(offsetToAxial({ col: s.hex[0], row: s.hex[1] }), this.size);
      const pts = hexCorners(c, this.size * 0.92).flatMap((p) => [p.x, p.y]);
      this.tutHex.poly(pts).fill({ color: 0xffd76a, alpha: 0.18 }).stroke({ width: 5, color: 0xffd76a, alpha: 1 });
      if (was !== String(s.index)) this.camera.ensureVisible(c.x, c.y);
    }
  }

  /** R-TUT-02: a step's actions — the camera to its hex, its layers on. */
  private stepActions(s: AcademyStatus) {
    if (s.focus) {
      const c = hexCenter(offsetToAxial({ col: s.focus[0], row: s.focus[1] }), this.size);
      this.camera.ensureVisible(c.x, c.y, 0.3);
    }
    const add = (s.layers ?? []).filter((l) => !this.layers.has(l as Layer));
    if (add.length) {
      for (const l of add) this.layers.add(l as Layer);
      this.drawActionBar();
      this.drawLayers();
    }
  }

  private tutorialClick(ev: Event) {
    const b = (ev.target as HTMLElement).closest<HTMLElement>("button");
    const tc = this.ctx.tutorial;
    if (!b || !tc || this.replay) return;
    if (b.id === "tut-attempt" && this.tut?.attempt) {
      const a = this.tut.attempt;
      void this.run(() => this.game.apply(JSON.stringify({ type: "air_strike", unit: a.unit, target: a.target })));
    } else if (b.id === "tut-restart") tc.academy.restart();
    else if (b.id === "tut-exit") tc.academy.toCatalog();
    else if (b.id === "tut-explain") {
      this.tutExplain = !this.tutExplain;
      this.drawTutorial();
    } else if (b.id === "tut-hint") {
      this.tutHint = true;
      this.drawTutorial();
    } else if (b.id === "tut-skip") {
      this.tut = JSON.parse(this.liveGame.tutorialSkip()) as TutorialStatus;
      this.drawTutorial();
    } else if (b.id === "tut-fold") {
      this.tutFolded = !this.tutFolded;
      this.drawTutorial();
    }
  }


  /** R-ACAD-04: the academy's result screen — the player's result, the tasks, the mechanics, the history apart. */
  private academyResult(ac: AcademyRun) {
    this.tutDone = true;
    const r = JSON.parse(this.game.tutorialResult()) as LessonResult;
    ac.finish(r);
    document.getElementById("tutorial")!.style.display = "none";
    const next = r.finished ? nextPlayable(ac.catalog, ac.card.id) : null;
    const modal = document.getElementById("modal")!;
    modal.querySelector(".panel")!.innerHTML = resultHtml(ac.card, r, ac.objectives, this.ru, next);
    modal.style.display = "flex";
    const on = (id: string, f: () => void) => {
      const b = document.getElementById(id);
      if (b) b.onclick = f;
    };
    on("ar-next", () => next && this.ctx.tutorial!.open(next.id));
    on("ar-replay", () => ac.restart());
    on("ar-catalog", () => ac.toCatalog());
  }

  /** R-UI-04 «Итоги фазы противника» (key L); hexes take the camera there. */
  private showSummary() {
    const s = this.phases.lastOpponent(this.state.active_side);
    if (!s) {
      this.modal(`<h2>${this.t("ui.summary.title")}</h2><p class="muted">${this.t("ui.summary.none")}</p>`);
      return;
    }
    const unit = (id: number) => {
      const u = this.known.get(id);
      return u ? `${this.t(`unit.${u.class}`, u.class)} (${this.sideName(u.side)})` : `#${id}`;
    };
    this.modal(phaseSummaryHtml(s, this.state.active_side, { side: (id) => this.sideName(id), unit }, this.ru));
    for (const b of document.querySelectorAll<HTMLButtonElement>("#modal [data-cell]")) {
      b.onclick = () => {
        const [col, row] = b.dataset.cell!.split(",").map(Number) as [number, number];
        document.getElementById("modal")!.style.display = "none";
        const p = hexCenter(offsetToAxial({ col, row }), this.size);
        this.camera.centerOn(p.x, p.y);
        this.picked = { col, row };
        this.showWindow();
      };
    }
  }

  private focusAction(command: GameEvent, units = this.mapUnits) {
    const focus = focusOf(command, units);
    if (!focus) return;
    const p = hexCenter(offsetToAxial({ col: focus[0], row: focus[1] }), this.size);
    this.camera.ensureVisible(p.x, p.y);
  }

  private fightCards(command: GameEvent): [CardData, CardData] | null {
    if (!["attack", "bombard", "naval_bombard"].includes(command.type)) return null;
    const attacker = this.mapUnits.find((unit) => unit.id === command.unit);
    const defender = this.mapUnits.find((unit) => unit.id === command.target);
    return attacker && defender ? [this.card(attacker), this.card(defender)] : null;
  }

  /** R-UI-05: combat result shared by live AI and replay. */
  private presentCombat(events: unknown[], att: CardData, def: CardData, ms: number, done: () => void): boolean {
    const combat = events.find((e) => (e as { type: string }).type === "combat_resolved") as
      | { attacker_losses: number; defender_losses: number }
      | undefined;
    const bombard = events.find((e) => ["bombarded", "naval_bombarded"].includes((e as { type: string }).type)) as { losses: number } | undefined;
    if (!combat && !bombard) return false;
    const now = (c: CardData) => {
      const u = this.state.units.find((x) => x.id === c.unit.id);
      return u ? this.card(u) : c;
    };
    this.aw.showResult(now(att), now(def), combat?.attacker_losses ?? 0, combat?.defender_losses ?? bombard!.losses, ms, done);
    return true;
  }

  private showAiResult(events: unknown[], att: CardData, def: CardData, ms: number): Promise<void> {
    return new Promise((done) => {
      if (!this.presentCombat(events, att, def, ms, () => { this.showWindow(); done(); })) done();
    });
  }

  /** R-UI-05: a lesson offers the replay too; it stays outside the lesson's steps. */
  private availableReplay() {
    if (this.replay || this.aiRunning) return null;
    if (this.state.outcome && this.aiTurn()) {
      const viewer = this.state.sides.find((side) => side.id !== this.ctx.aiSide)?.id;
      return viewer === undefined ? null : this.opponentPhases.forSide(viewer);
    }
    return this.state.outcome || this.aiTurn() ? null : this.opponentPhases.forSide(this.state.active_side);
  }

  private async openReplay() {
    const span = this.availableReplay();
    if (!span || this.liveRuns || this.replayBusy) return;
    let start: Game | undefined;
    try {
      const log = JSON.parse(this.liveGame.commands()) as unknown[];
      start = this.ctx.replayStart(JSON.stringify(log.slice(0, span.start)));
      if (this.state.fog) start.setObserver(span.viewer);
      const original = JSON.parse(start.state()) as GameStateView;
      if (original.active_side !== span.side) throw new Error("replay phase does not match the saved command range");
      const phaseStart = start;
      const cursor = new ReplayCursor(
        replayActions(phaseStart, log.slice(span.start, span.end), !!original.fog),
        (): ReplayPosition => ({
          game: phaseStart.forkReplay(),
          frame: { state: original, facing: new Map(span.facing), trail: [] },
        }),
        ({ game, frame }, command) => {
          const before = [...frame.state.units, ...(frame.state.naval ?? [])];
          const events = command.flatMap((entry) => JSON.parse(game.apply(JSON.stringify(entry))) as GameEvent[]);
          const units = new Map(before.map((unit) => [unit.id, unit]));
          applyFacing(frame.facing, events, (id) => units.get(id)?.col, (id) => this.ctx.sideFacing[units.get(id)?.side ?? 0] ?? "left");
          frame.trail.push(...trailOf(events, before));
          frame.state = JSON.parse(game.state()) as GameStateView;
          return events;
        },
        ({ game }) => game.free(),
        ({ game, frame }) => ({
          game: game.forkReplay(),
          frame: { state: frame.state, facing: new Map(frame.facing), trail: [...frame.trail] },
        }),
      );
      if (this.warFrom) this.closeWar();
      const toolbar = this.makeReplayToolbar(span);
      this.replay = {
        cursor, start, toolbar,
        view: { ...this.camera.current },
        selected: this.selection?.unit.id ?? null,
        air: this.airSel?.a.id ?? null,
      };
      this.replayBusy = true;
      if (this.state.outcome) document.getElementById("modal")!.style.display = "none";
      this.deselect();
      this.aw.hide();
      this.replayMode(true);
      this.updateReplayToolbar();
      await this.refresh();
      toolbar.querySelector<HTMLButtonElement>("#replay-toggle")?.focus();
    } catch (error) {
      if (this.replay) {
        this.replayBusy = false;
        await this.closeReplay();
      } else start?.free();
      console.warn("[client] replay could not start:", error);
      this.toast(this.t("ui.replay.unavailable"));
    } finally {
      this.replayBusy = false;
      this.updateReplayToolbar();
    }
  }

  private makeReplayToolbar(span: ReplaySpan) {
    const toolbar = document.createElement("section");
    toolbar.id = "replay-controls";
    toolbar.className = "panel";
    toolbar.setAttribute("aria-label", this.t("ui.replay.title"));
    toolbar.innerHTML = `
      <div class="replay-heading"><b>${attrText(this.t("ui.replay.title"))} · ${attrText(this.sideName(span.side))}</b>
      <output id="replay-position"></output></div>
      <input id="replay-seek" type="range" min="0" value="0" aria-label="${attrText(this.t("ui.replay.position_label"))}">
      <div class="replay-buttons">
        <button id="replay-back" type="button" aria-label="${attrText(this.t("ui.replay.back"))}" title="${attrText(this.t("ui.replay.back"))}">←</button>
        <button id="replay-toggle" type="button"></button>
        <button id="replay-next" type="button" aria-label="${attrText(this.t("ui.replay.next"))}" title="${attrText(this.t("ui.replay.next"))}">→</button>
        <label>${attrText(this.t("ui.replay.speed"))}
          <select id="replay-speed"><option value="x1">×1</option><option value="x2">×2</option><option value="x4">×4</option></select>
        </label>
        <button id="replay-exit" type="button">${attrText(this.t("ui.replay.exit"))}</button>
      </div>`;
    const button = (name: string) => toolbar.querySelector<HTMLButtonElement>(`#replay-${name}`)!;
    button("back").onclick = () => this.replayStep(-1);
    button("next").onclick = () => this.replayStep(1);
    button("exit").onclick = () => void this.closeReplay();
    button("toggle").onclick = () => {
      if (this.replayPlaying) this.pauseReplay();
      else {
        this.replayPlaying = true;
        this.queueReplay();
      }
      this.updateReplayToolbar();
    };
    const speed = toolbar.querySelector<HTMLSelectElement>("#replay-speed")!;
    speed.value = this.replaySpeed;
    toolbar.querySelector<HTMLInputElement>("#replay-seek")!.onchange = (event) => {
      this.pauseReplay();
      void this.showReplayStep((event.target as HTMLInputElement).valueAsNumber);
    };
    speed.onchange = () => {
      this.replaySpeed = speed.value as ReplaySpeed;
      if (this.replayPlaying) this.queueReplay();
    };
    document.body.appendChild(toolbar);
    return toolbar;
  }

  private replayMode(active: boolean) {
    document.body.classList.toggle("replay-active", active);
    // R-UI-05: the lesson window waits too — its tracker belongs to the live game.
    for (const id of ["top", "hud-bottom", "panel", "tutorial"]) {
      const panel = document.getElementById(id);
      if (panel) panel.inert = active;
    }
  }

  private updateReplayToolbar() {
    const replay = this.replay;
    if (!replay) return;
    const { position, commands } = replay.cursor;
    const { toolbar } = replay;
    const button = (name: string) => toolbar.querySelector<HTMLButtonElement>(`#replay-${name}`)!;
    toolbar.querySelector<HTMLOutputElement>("#replay-position")!.value = fill(this.t("ui.replay.position"), { position, total: commands.length });
    const seek = toolbar.querySelector<HTMLInputElement>("#replay-seek")!;
    seek.max = String(commands.length);
    seek.value = String(position);
    seek.disabled = this.replayBusy;
    button("back").disabled = this.replayBusy || position === 0;
    button("next").disabled = this.replayBusy || position === commands.length;
    button("toggle").disabled = !this.replayPlaying && (this.replayBusy || position === commands.length);
    button("toggle").textContent = this.t(this.replayPlaying ? "ui.replay.pause" : "ui.replay.play");
    button("exit").disabled = this.replayBusy;
  }

  private pauseReplay() {
    window.clearTimeout(this.replayTimer);
    this.replayPlaying = false;
  }

  private queueReplay(extra = 0) {
    window.clearTimeout(this.replayTimer);
    if (!this.replayPlaying || this.replayBusy || !this.replay) return;
    this.replayTimer = window.setTimeout(
      () => void this.showReplayStep(this.replay!.cursor.position + 1),
      extra + aiTiming(this.replaySpeed).stepMs,
    );
  }

  private replayStep(direction: number) {
    if (!this.replay || this.replayBusy) return;
    this.pauseReplay();
    void this.showReplayStep(this.replay.cursor.position + direction);
  }

  private async showReplayStep(position: number) {
    const replay = this.replay;
    if (!replay || this.replayBusy) return;
    const { cursor } = replay;
    if (position < 0 || position > cursor.commands.length) return;
    this.replayBusy = true;
    this.updateReplayToolbar();
    let extra = 0;
    try {
      const forward = position === cursor.position + 1;
      const entry = cursor.commands[position - 1]?.at(-1);
      const command = entry && typeof entry === "object" ? entry as GameEvent : null;
      const cards = forward && command ? this.fightCards(command) : null;
      this.aw.hide();
      const events = cursor.seek(position);
      const { frame } = cursor.state;
      if (command) this.focusAction(command, forward ? this.mapUnits : [...frame.state.units, ...(frame.state.naval ?? [])]);
      else if (position === 0) this.camera.setView(replay.view);
      else if (forward && frame.state.fog) {
        const previous = new Map(this.mapUnits.map((unit) => [unit.id, unit]));
        const contact = frame.state.units.find((unit) => {
          const old = previous.get(unit.id);
          return unit.fog_contact && (!old || old.col !== unit.col || old.row !== unit.row);
        });
        if (contact) {
          const p = hexCenter(offsetToAxial(contact), this.size);
          this.camera.ensureVisible(p.x, p.y);
        }
      }
      await this.refresh();
      const resultMs = aiTiming(this.replaySpeed).resultMs;
      if (cards && events && this.presentCombat(events, ...cards, resultMs, () => this.showWindow())) extra = resultMs;
    } catch (error) {
      this.replayBusy = false;
      await this.closeReplay();
      console.warn("[client] replay could not advance:", error);
      this.toast(this.t("ui.replay.unavailable"));
    } finally {
      this.replayBusy = false;
      if (cursor.position === cursor.commands.length) this.pauseReplay();
      this.updateReplayToolbar();
      this.queueReplay(extra);
    }
  }

  /** Dev E2E seam: read the displayed position independently of the live game. */
  replayState(): string | null {
    return this.replay?.cursor.state.game.state() ?? null;
  }

  private async closeReplay() {
    const replay = this.replay;
    if (!replay || this.replayBusy) return;
    this.pauseReplay();
    this.aw.hide();
    this.replay = null;
    replay.cursor.close();
    replay.start.free();
    replay.toolbar.remove();
    this.replayMode(false);
    this.camera.setView(replay.view);
    await this.refresh();
    const unit = this.mapUnits.find((unit) => unit.id === replay.selected);
    const air = this.state.air.find((air) => air.id === replay.air);
    if (unit) this.select(unit);
    if (air) this.selectAir(air);
    document.getElementById(this.state.outcome ? "outcome-replay" : "open-replay")?.focus();
  }

  /** The camera moved: the minimap's frame follows. */
  onCamera() {
    this.war.root.position.copyFrom(this.world.position);
    this.war.root.scale.copyFrom(this.world.scale);
    this.drawMinimap();
  }

  /** R-UI-02: the war map is open. */
  get warOpen(): boolean {
    return this.warFrom !== null;
  }

  /** R-UI-04 «Карта войны»: the whole theatre in the free area, flat colours, flags and stars. */
  private openWar() {
    if (this.warFrom) return;
    this.warFrom = this.camera.current;
    this.warPauseUntil = performance.now() + WAR_SWITCH_PAUSE_MS;
    this.camera.locked = true;
    this.world.visible = false;
    this.war.root.visible = true;
    this.fitWar();
    this.drawTop();
  }

  /** Back to the normal map: at `to` (a click, a zoom in) or where it was. */
  private closeWar(to?: View) {
    const from = this.warFrom;
    if (!from) return;
    this.warFrom = null;
    this.warPauseUntil = performance.now() + WAR_SWITCH_PAUSE_MS;
    this.camera.locked = false;
    this.world.visible = true;
    this.war.root.visible = false;
    document.getElementById("warmap-legend")?.remove();
    this.camera.setView(to ?? from);
    this.drawTop();
  }

  private fitWar() {
    if (!this.warFrom) return;
    this.camera.setView(warView(this.ctx.minimap.world, this.camera.area()));
    this.drawWar();
  }

  private drawWar() {
    const s = this.state;
    this.war.update(
      {
        owners: new Map(s.control.map(([[c, r], side]) => [key(c, r), side] as const)),
        neutral: veilHexes(s.neutral, this.ceasefires),
        units: this.mapUnits.map((u) => ({ col: u.col, row: u.row, side: u.side, hq: u.hq_rating != null })),
        objectives: s.objectives.map((o) => ({ hex: o.hex, owner: o.owner })),
        air: (s.air ?? []).flatMap((a) => (a.base.kind === "hex" ? [{ col: a.base.hex[0], row: a.base.hex[1], side: a.side }] : [])),
      },
      this.camera.current.scale,
    );
    // The legend in the free area's lower left corner.
    let el = document.getElementById("warmap-legend");
    if (!el) {
      el = document.createElement("div");
      el.id = "warmap-legend";
      el.className = "panel";
      const side = this.state.active_side;
      const air = (s.air ?? []).some((a) => a.base.kind === "hex");
      el.innerHTML = warLegendHtml(this.war.terrain.types, this.ctx.flags[side] ?? null, this.colors[side] ?? 0xb08d57, this.ru, this.war.biome, air, this.ctx);
      document.body.appendChild(el);
    }
    const a = this.camera.area();
    el.style.left = `${a.x + 8}px`;
    el.style.bottom = `${window.innerHeight - (a.y + a.h) + 8}px`;
  }

  /** R-UI-02: the war map's auto-switch on wheel or pinch (setting «Карта войны при отдалении»). */
  private zoomSwitch(factor: number, x: number, y: number): boolean {
    if (performance.now() < this.warPauseUntil) return true;
    const to = warSwitch(!!this.warFrom, this.camera.current.scale, factor, this.size, isOn(this.ctx.settings, "warMap"));
    if (to === "war") {
      this.openWar();
      return true;
    }
    if (to === "normal") {
      // The world point under the pointer stays under it, at the zoom the map had.
      const w = this.camera.toWorld(x, y);
      this.closeWar(viewAt(w.x, w.y, x, y, this.warFrom!.scale));
      return true;
    }
    return false;
  }

  /** A click on the war map: the normal map centred there. */
  private warClick(x: number, y: number) {
    const w = this.camera.toWorld(x, y);
    const a = this.camera.area();
    this.closeWar(viewAt(w.x, w.y, a.x + a.w / 2, a.y + a.h / 2, Math.max(this.warFrom!.scale, WAR_CLICK_SCALE)));
  }

  private async drawUnits() {
    const tokens: Token[] = [];
    const tex = new Map<number, Texture | null>();
    for (const u of this.mapUnits) {
      const tech = this.state.sides.find((s) => s.id === u.side)?.tech ?? {};
      const base = u.naval === "transport" ? null : pickSprite(this.sprites, u.class, u.nation, tech, this.ctx.startDate ? Number(this.ctx.startDate.slice(0, 4)) : undefined, u.model);
      const ref = base ? styledSprite(base, this.ctx.style, this.sprites, this.ctx.minis) : null;
      // APP-6 is drawn by code: no picture to load.
      if (ref && ref.style !== "app6" && !this.textures.has(ref.url)) this.textures.set(ref.url, await Assets.load<Texture>(ref.url));
      tex.set(u.id, ref && ref.style !== "app6" ? (this.textures.get(ref.url) ?? null) : null);
      const mine = !u.fog_contact && u.side === this.state.active_side;
      const deployable = mine && this.canDeployRoller(u);
      const spent = !u.landing_ready && !deployable && !(u.can_move && u.ap_halves > 0) && (u.strikes_left === 0 || u.ap_halves === 0);
      tokens.push({
        key: u.id,
        side: u.side,
        col: u.col,
        row: u.row,
        label: u.hq_rating != null ? `★${u.hq_rating}` : String(u.strength ?? "?"),
        stars: expStars(u.exp ?? 0),
        // R-EVT-01: a nation's units in ceasefire stand dimmed.
        dim: (mine && spent) || this.frozen(u),
        ready: mine && !spent && !this.aiTurn() ? (u.landing_ready || deployable ? "fresh" : readiness(u)) : null,
        facing: faceEnemy(u, this.state.units, (this.replay?.cursor.state.frame.facing ?? this.facing).get(u.id) ?? this.ctx.sideFacing[u.side] ?? "left"),
        lowSupply: u.supply <= this.ctx.rules.supply.low_supply_max,
        encircled: u.hex_supply === 0,
        // No picture for the unit at all: the APP-6 symbol (R-UI-06).
        style: ref?.style ?? "app6",
        cls: u.naval === "transport" ? "transport" : u.class,
        stackedVessel: !!u.naval && !!this.unitAt(u.col, u.row),
        anchor: ref?.anchor ?? [0.5, 0.5],
        selected: this.selection?.unit.id === u.id,
        target: !!this.selection?.targets.some((t) => t.target === u.id),
      });
    }
    for (const contact of this.state.fog?.last_known ?? []) {
      if (this.mapUnits.some((u) => u.col === contact.hex[0] && u.row === contact.hex[1])) continue;
      tokens.push({
        key: contact.id, col: contact.hex[0], row: contact.hex[1], side: contact.side,
        label: "?", stars: 0, dim: true, facing: "left", style: "app6", cls: contact.class,
        anchor: [0.5, 0.5], selected: false, target: false,
      });
    }
    this.unitsLayer.removeChildren().forEach((c) => c.destroy({ children: true }));
    this.unitsLayer.addChild(drawUnits(tokens, tex, this.size, this.colors, this.ctx.flags));
    await this.drawAir();
  }

  private flag(side: number): string {
    return flagCss(this.ctx.flags[side] ?? null, css(this.colors[side] ?? 0xb08d57));
  }

  /** R-UI-04 top bar (component «Верхняя панель»). */
  private drawTop() {
    const s = this.state;
    const side = s.sides.find((x) => x.id === s.active_side);
    const income = JSON.parse(this.game.economy()) as EconomyView;
    const tip = (k: string, args: Record<string, string | number>) => fill(this.t(k), args);
    const top = document.getElementById("top")!;
    top.innerHTML = topBarHtml(
      {
        side: this.aiTurn() ? `${this.sideName(s.active_side)} · ${this.t("ui.ai_suffix")}` : this.sideName(s.active_side),
        flag: this.flag(s.active_side),
        mpp: s.fog && s.fog.viewer !== s.active_side ? null : side?.mpp ?? 0,
        mppTip: tip("ui.mpp_tip", { income: income.base_income }),
        nm: side?.national_morale_pct ?? 0,
        nmTip: tip("ui.nm_tip", { death: this.ctx.suddenDeathPct }),
        bars: s.sides.map((x) => ({ name: this.sideName(x.id), flag: this.flag(x.id), pct: x.national_morale_pct, color: light(this.colors[x.id] ?? 0xb08d57), active: x.id === s.active_side })),
        tab: this.warFrom ? "map" : this.tab === "map" ? null : this.tab,
        date: turnDate(this.ctx.startDate, s.time.day, this.ru),
        // R-TURN-02: turns shorter than half a day show the hour the turn begins.
        hour: s.turn_hours < 12 ? `${String(s.time.hour).padStart(2, "0")}:00` : null,
        night: s.night,
        turn: s.turn,
        lastTurn: s.last_turn,
        ceasefireTip: tip("ui.ceasefire_tip", { turn: s.last_turn ?? "—" }),
        over: !!s.outcome,
        replay: !s.outcome && !!this.availableReplay(),
        decisions: this.decisionsTab(),
      },
      this.ru,
    );
    for (const b of top.querySelectorAll<HTMLButtonElement>("[data-tab]")) {
      b.onclick = () => {
        const tab = b.dataset.tab as Tab;
        // R-UI-04: «Карта войны» opens the war map and closes it again (Esc too); the
        // other tabs open their panel and close it on a second click.
        if (tab === "map") {
          this.tab = "map";
          if (this.warFrom) this.closeWar();
          else this.openWar();
        } else this.tab = this.tab === tab ? "map" : tab;
        this.decisionConfirm = null;
        this.drawTop();
        this.drawPanel();
        // R-TUT-02: the open tab is a lesson fact (lesson 6: «Сводки»).
        this.tutorialSync();
      };
    }
    const on = (id: string, f: () => void) => {
      const b = document.getElementById(id);
      if (b) b.onclick = f;
    };
    on("open-replay", () => void this.openReplay());
    on("end-phase", () => this.endPhase());
    on("settings", () => this.settings());
    on("help", () => this.help());
    on("save-game", () => {
      this.save();
      this.toast(this.t("ui.saved"));
    });
    on("to-menu", () => this.menu());
  }

  /** R-UI-02: supply heat map and enemy ZOC of the active side, HQ links, AA umbrellas, objectives. */
  private drawLayers() {
    this.layerBox.removeChildren().forEach((c) => c.destroy({ children: true }));
    const side = this.viewer;
    if (this.layers.has("supply")) {
      this.layerBox.addChild(drawSupply(this.size, JSON.parse(this.game.supplyMap(side)) as [number, number, number][]));
    }
    if (this.layers.has("zoc")) this.layerBox.addChild(drawZoc(this.size, JSON.parse(this.game.zoc(side)) as [number, number][]));
    if (this.layers.has("hq")) this.layerBox.addChild(drawHqLinks(this.size, this.state.units, this.colors));
    if (this.layers.has("umbrella")) {
      this.layerBox.addChild(drawUmbrellas(this.size, this.state.units, this.colors));
      const remembered = (this.state.fog?.last_known ?? []).map(({ hex: [col, row], side, sam_radius_hexes }) =>
        ({ col, row, side, sam_radius_hexes }));
      const pale = drawUmbrellas(this.size, remembered, this.colors);
      pale.alpha = 0.4;
      this.layerBox.addChild(pale);
    }
    if (this.layers.has("objectives")) this.layerBox.addChild(drawObjectives(this.size, this.state.objectives, this.colors));
    // During the AI's phase its moves so far; otherwise the previous phase (the opponent's).
    if (this.replay || this.layers.has("trail")) this.layerBox.addChild(drawTrail(this.size, this.replay?.cursor.state.frame.trail ?? (this.aiTurn() ? this.trailNow : this.trailLast), this.colors));
    if (this.dev && this.layers.has("intent")) {
      const plan = JSON.parse(this.game.aiPlan()) as AiPlanView | null;
      if (plan) this.layerBox.addChild(drawIntent(this.size, plan, this.state.units));
    }
  }

  /** R-UI-02: developer mode (setting «Режим разработчика» or `?dev=1`): the «Намерения ИИ» layer. */
  private get dev(): boolean {
    return devMode(this.ctx.settings, location.search);
  }

  /** R-UI-02 layer on / off (buttons, keys S Z H A O T). */
  private toggleLayer(l: Layer) {
    if (DEV_LAYERS.includes(l) && !this.dev) return;
    if (this.layers.has(l)) this.layers.delete(l);
    else this.layers.add(l);
    this.drawActionBar();
    this.drawLayers();
    this.tutorialSync();
  }

  /** R-UI-04 panels under the tabs: purchases, reinforcements on the way, technologies, reports. */
  private drawPanel() {
    const el = document.getElementById("panel")!;
    if (this.tab === "map") {
      el.style.display = "none";
      return;
    }
    el.style.display = "block";
    const e = JSON.parse(this.game.economy()) as EconomyView;
    const button = (label: string, cmd: object, refused: string | null) =>
      `<button data-cmd="${attr(cmd)}"${refused ? ` disabled title="${attrText(refusalText(refused, this.ru))}"` : ""}>${label}</button>`;
    let html = "";
    if (this.tab === "purchases") {
      html = `<b>${this.t("ui.purchases")}</b> · ${this.sideName(e.side)}<br>
        <span class="muted">${this.t("ui.mpp")} ${e.mpp} · ${this.t("ui.income")} ${e.base_income}</span>`;
      // R-ECO-02 variant `arrival_choice`: where the purchase arrives.
      const choices = e.arrival_choices;
      const at = this.arrivalAt && choices.some((c) => c[0] === this.arrivalAt![0] && c[1] === this.arrivalAt![1]) ? this.arrivalAt : null;
      if (choices.length) {
        const opt = (value: string, label: string, on: boolean) => `<option value="${value}"${on ? " selected" : ""}>${label}</option>`;
        html += `<div class="arrival"><span title="${attrText(this.t("ui.arrival_at_tip"))}">${this.t("ui.arrival_at")}</span>
          <select id="arrival-at">${opt("", this.t("ui.arrival_auto"), !at)}${choices.map((c) => opt(`${c[0]},${c[1]}`, `[${c[0]}, ${c[1]}]`, !!at && at[0] === c[0] && at[1] === c[1])).join("")}</select></div>`;
      }
      const buy = (cls: string) => (at ? { type: "purchase", class: cls, at: hex(at) } : { type: "purchase", class: cls });
      html += e.purchasable.length
        ? `<table>${e.purchasable
            .map(
              (p) => `<tr><td>${this.t(`unit.${p.class}`, p.class)}</td><td>${p.cost} MPP</td>
                <td class="muted">${this.t("ui.left")} ${p.left}</td><td>${button(this.t("ui.buy"), buy(p.class), p.refused)}</td></tr>`,
            )
            .join("")}</table>`
        : `<p class="muted">${this.t("ui.nothing_to_buy")}</p>`;
    } else if (this.tab === "reinforcements") {
      html = `<b>${this.t("ui.reinforcements")}</b> · ${this.sideName(e.side)}`;
      html += e.arrivals.length
        ? `<ul>${e.arrivals.map(([c, turn, to]) => `<li>${this.t(`unit.${c}`, c)} — ${this.t("ui.arrives_turn")} ${turn}${to ? ` · [${to[0]}, ${to[1]}]` : ""}</li>`).join("")}</ul>`
        : `<p class="muted">${this.t("ui.no_arrivals")}</p>`;
    } else if (this.tab === "tech") {
      const levels = this.state.sides.find((x) => x.id === e.side)?.tech ?? {};
      html = `<b>${this.t("ui.tech")}</b> · ${this.sideName(e.side)} · ${this.t("ui.mpp")} ${e.mpp}<table>${["armor", "antitank", "air_defense", "aviation", "ew"]
        .map((b) => `<tr><td>${this.t(`tech.${b}`)}</td><td>${this.t("ui.level")} ${levels[b] ?? 1}</td></tr>`)
        .join("")}</table>`;
      if (e.boosts.length) {
        html += `<b>${this.t("ui.boosts")}</b><table>${e.boosts
          .map((b) => {
            const state = b.ready_turn !== null ? `${this.t("ui.ready_turn")} ${b.ready_turn}` : b.bought ? this.t("ui.bought") : "";
            return `<tr><td>${this.t(`boost.${b.id}`, b.id)}<br><span class="muted">${this.t(`tech.${b.branch}`)} · ${b.cost} MPP · ${b.turns} ${this.t("ui.turns")}</span></td>
              <td>${state || button(this.t("ui.buy"), { type: "buy_tech_boost", id: b.id }, b.refused)}</td></tr>`;
          })
          .join("")}</table>`;
      }
    } else if (this.tab === "decisions") {
      html = this.decisionsPanel();
    } else {
      html = `<b>${this.t("ui.reports")}</b>${
        this.log.length ? `<ul class="log">${[...this.log].reverse().map((l) => `<li>${l}</li>`).join("")}</ul>` : `<p class="muted">${this.t("ui.no_reports")}</p>`
      }`;
    }
    el.innerHTML = html;
    this.bindCommands(el);
    this.bindDecisions(el);
    const pick = el.querySelector<HTMLSelectElement>("#arrival-at");
    if (pick)
      pick.onchange = () => {
        const [c, r] = pick.value.split(",").map(Number);
        this.arrivalAt = pick.value ? [c!, r!] : null;
        this.drawPanel();
      };
  }

  /** R-EVT-02: the «Решения» tab — only in scenarios with decisions; the badge counts those available now. */
  private decisionsTab(): { available: number; tip: string } | null {
    const all = this.state.decisions ?? [];
    if (!all.length) return null;
    const side = this.viewer;
    const mpp = this.state.sides.find((x) => x.id === side)?.mpp ?? 0;
    const available = all.filter((d) => d.side === side && decisionState(d, this.state.turn, mpp, this.ru).state === "available").length;
    return { available, tip: fill(this.t("ui.dec.tab_tip"), { n: available }) };
  }

  /** R-EVT-02: the viewer's decisions (hotseat: the side to move; vs AI: the player's). */
  private decisionsPanel(): string {
    const side = this.viewer;
    const mine = this.ctx.aiSide === null || !this.aiTurn();
    const effects = this.ctx.decisionEffects;
    return decisionsHtml(
      {
        decisions: (this.state.decisions ?? []).map((d) => ({ ...d, blocked: mine || d.blocked ? d.blocked : "not_your_phase" })),
        side,
        sideName: this.sideName(side),
        turn: this.state.turn,
        mpp: this.state.sides.find((x) => x.id === side)?.mpp ?? 0,
        confirming: this.decisionConfirm,
        effect: (d) => {
          const e = effects?.get(d.id);
          return e?.length ? effectLine(e, this.ru, (id) => this.sideName(id), (u) => this.t(String(u.name ?? ""), this.t(`unit.${String(u.class ?? "")}`)), (h) => this.placeName(h)) : null;
        },
      },
      this.ru,
    );
  }

  /** R-EVT-02: «Принять» asks to confirm; «Принять» again sends `TakeDecision`. */
  private bindDecisions(el: HTMLElement) {
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-dec-take]")) {
      b.onclick = () => {
        this.decisionConfirm = b.dataset.decTake ?? null;
        this.drawPanel();
      };
    }
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-dec-no]")) {
      b.onclick = () => {
        this.decisionConfirm = null;
        this.drawPanel();
      };
    }
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-dec-yes]")) {
      b.onclick = () => {
        const id = b.dataset.decYes!;
        this.decisionConfirm = null;
        void this.run(() => this.game.apply(JSON.stringify({ type: "take_decision", id })));
      };
    }
  }

  /** Buttons carrying a command (`data-cmd`) run it through the core. */
  private bindCommands(el: HTMLElement) {
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-cmd]")) {
      b.onclick = () => {
        const cmd = decodeURIComponent(b.dataset.cmd!);
        void this.run(() => this.game.apply(cmd));
      };
    }
  }

  private unitAt(col: number, row: number): LiveUnit | undefined {
    return this.state.units.find((u) => u.col === col && u.row === row);
  }

  private navalAt(col: number, row: number): LiveUnit | undefined {
    return this.state.naval?.find((u) => u.col === col && u.row === row);
  }

  private pickUnit(col: number, row: number, x: number, y: number): LiveUnit | undefined {
    const ground = this.unitAt(col, row);
    const vessel = this.navalAt(col, row);
    if (!vessel || !ground) return vessel ?? ground;
    const c = hexCenter(offsetToAxial(vessel), this.size);
    const p = stackedVesselPoint(c, this.size);
    const w = this.camera.toWorld(x, y);
    return Math.hypot(w.x - p.x, w.y - p.y) <= this.size * 0.38 ? vessel : ground;
  }

  private amphibiousMode(u: LiveUnit | undefined): "embark" | "land" | null {
    if (u?.naval === "transport") return "land";
    return u && !u.naval && this.state.ports?.some(({ hex: [c, r] }) => c === u.col && r === u.row) ? "embark" : null;
  }

  private cellAt(x: number, y: number): Cell {
    return axialToOffset(pixelToAxial(this.camera.toWorld(x, y), this.size));
  }

  private tap(x: number, y: number) {
    if (this.replay) return;
    if (this.warFrom) {
      this.warClick(x, y);
      return;
    }
    if (this.state.outcome || this.aiTurn() || this.aiRunning) return;
    const { col, row } = this.cellAt(x, y);
    if (this.ctx.hexes.has(key(col, row))) {
      this.lineCell = { col, row };
      this.drawPointerLine();
    }
    // R-AIR-01: an aircraft token is picked before the hex under it.
    const w = this.camera.toWorld(x, y);
    const spot = this.airSpots.find((p) => Math.hypot(p.x - w.x, p.y - w.y) <= airTokenRadius(this.size));
    const plane = spot && this.state.air.find((a) => a.id === spot.id);
    if (plane && plane.side === this.state.active_side) {
      this.selectAir(plane);
      return;
    }
    if (this.airSel && this.airTap(col, row)) return;
    const there = this.pickUnit(col, row, x, y);
    const sel = this.selection;
    if (sel && this.navalAction) {
      const { mode, hexes } = this.navalAction;
      if (hexes.some(([c, r]) => c === col && r === row)) {
        const d = this.unitAt(col, row);
        const target = mode === "land" && d ? sel.targets.find((t) => t.target === d.id) : null;
        if (target) {
          if (sel.aimed?.target === target.target) {
            this.navalAction = null;
            this.strike(sel.unit, target);
          } else this.aim(target);
        } else {
          this.navalAction = null;
          const at = hex([col, row]);
          const cmd = mode === "embark" ? { type: "naval_embark", at } : { type: "naval_land", to: at };
          void this.run(() => this.game.apply(JSON.stringify({ ...cmd, unit: sel.unit.id })));
        }
        return;
      }
      this.navalAction = null;
      this.redrawOverlay();
      this.drawActionBar();
    }
    if (sel && this.transfer) {
      const ok = this.transfer.hexes.some(([c, r]) => c === col && r === row);
      this.transfer = null;
      if (ok) {
        void this.run(() => this.game.apply(JSON.stringify({ type: "transfer", unit: sel.unit.id, to: hex([col, row]) })));
        return;
      }
      this.redrawOverlay();
    }
    if (sel && this.heli) {
      const ok = this.heli.some((h) => h.hex[0] === col && h.hex[1] === row);
      this.heli = null;
      if (ok) {
        void this.run(() => this.game.apply(JSON.stringify({ type: "heli_transfer", unit: sel.unit.id, to: hex([col, row]) }))).then((events) => {
          // R-AIR-03: SAMs over the landing hex fired at the unit.
          const sam = (events as { type: string; losses?: number }[]).filter((e) => e.type === "sam_fire").reduce((s, e) => s + (e.losses ?? 0), 0);
          if (sam) this.toast(fill(this.t("ui.heli.result"), { sam }));
        });
        return;
      }
      this.redrawOverlay();
    }
    if (sel) {
      const target = there ? sel.targets.find((t) => t.target === there.id) : undefined;
      if (target) {
        if (sel.aimed?.target === target.target) this.strike(sel.unit, target);
        else this.aim(target);
        return;
      }
      if (sel.reach.some((h) => h.col === col && h.row === row)) {
        void this.run(() => this.game.moveTo(sel.unit.id, col, row)).then((events) => {
          // R-MODE-01: under fog the move stops where a hidden enemy is detected.
          if ((events as { type: string }[]).some((e) => e.type === "move_stopped")) this.toast(this.t("ui.move.stopped"));
        });
        return;
      }
      // R-MOVE-06, R-EVT-01: a tap into a closed border or a frozen nation says why, and keeps the unit selected.
      const k = key(col, row);
      const frozenBy = there ? undefined : ceasefireAt(this.ceasefires).get(k);
      const shut = there ? null : this.closedHere().has(k) ? this.t("refusal.move.ClosedBorder") : frozenBy ? fill(this.t("ui.ceasefire_of"), { nation: this.nationName(frozenBy) }) : null;
      if (shut) {
        this.toast(shut);
        return;
      }
    }
    this.picked = this.ctx.hexes.has(key(col, row)) ? { col, row } : null;
    if (there && there.side === this.state.active_side) this.select(there);
    else this.deselect();
  }

  private select(unit: LiveUnit) {
    this.airSel = null;
    const reach = JSON.parse(this.game.reachable(unit.id)) as Reach[];
    const targets = JSON.parse(this.game.targets(unit.id)) as Target[];
    const keepAim = this.selection?.unit.id === unit.id ? this.selection.aimed : null;
    const aimed = keepAim && targets.some((t) => t.target === keepAim.target) ? keepAim : null;
    if (this.selection?.unit.id !== unit.id) {
      this.transfer = null;
      this.heli = null;
      this.navalAction = null;
      this.info = "unit";
    }
    this.selection = { unit, reach, targets, aimed };
    this.picked = { col: unit.col, row: unit.row };
    this.hovered = null;
    this.redrawOverlay();
    this.drawActionBar();
    if (aimed) this.aim(aimed);
    else {
      this.showWindow();
      this.showAdvanceOrHide();
    }
    this.tutorialSync();
  }

  private deselect() {
    this.clearAim();
    this.airSel = null;
    this.selection = null;
    this.transfer = null;
    this.heli = null;
    this.navalAction = null;
    this.hovered = null;
    this.forecastTarget = null;
    this.redrawOverlay();
    this.drawActionBar();
    this.showWindow();
    this.showAdvanceOrHide();
    this.tutorialSync();
  }

  private redrawOverlay() {
    const sel = this.selection;
    const targetHexes = (sel?.targets ?? [])
      .map((t) => this.mapUnits.find((u) => u.id === t.target))
      .filter((u): u is LiveUnit => !!u);
    const transfer = [...(this.transfer?.hexes ?? []), ...(this.heli ?? []).map((h) => h.hex), ...(this.navalAction?.hexes ?? [])].map(([col, row]) => ({ col, row }));
    const picked = !sel ? this.picked : null;
    const air = this.airSel;
    if (air) {
      // R-AIR-01/02: the aircraft's base, its targets, and the radius ring.
      const hexes = air.targets.flatMap((t) => {
        if (t.kind === "unit") {
          const u = this.state.units.find((x) => x.id === t.target);
          return u ? [{ col: u.col, row: u.row }] : [];
        }
        if (t.kind !== "bridge") return [{ col: t.hex[0], row: t.hex[1] }];
        return [];
      });
      const base = air.a.base.kind === "hex" ? { col: air.a.base.hex[0], row: air.a.base.hex[1] } : null;
      drawOverlays(this.overlay, this.size, [], hexes, base, (this.rebase ?? []).flatMap((b) => (b.kind === "hex" ? [{ col: b.hex[0], row: b.hex[1] }] : [])));
      this.airRing.clear();
      if (base) {
        const c = hexCenter(offsetToAxial(base), this.size);
        this.airRing.circle(c.x, c.y, air.a.radius_hexes * Math.sqrt(3) * this.size).stroke({ width: 3, color: 0xffd76a, alpha: 0.6 });
      }
    } else {
      this.airRing.clear();
      drawOverlays(this.overlay, this.size, this.transfer || this.heli || this.navalAction ? [] : (sel?.reach ?? []), targetHexes, sel ? sel.unit : picked, transfer);
      this.drawMovePath();
    }
    setGridActive(this.world, !!sel);
    // R-UI-03: the tokens draw the selection and target halos.
    const k = `${sel?.unit.id ?? ""}|${(sel?.targets ?? []).map((t) => t.target).join(",")}|${this.airSel?.a.id ?? ""}`;
    if (k !== this.haloKey) {
      this.haloKey = k;
      void this.drawUnits();
    }
  }

  /** R-UI-04: the bottom window in its mode — the unit (attack) or hexes with the minimap. */
  private showWindow() {
    this.clearAim();
    if (this.state.outcome) {
      this.aw.hide();
      return;
    }
    if (this.airSel) {
      if (this.airSel.aimed) this.showAirForecast(this.airSel.aimed, true);
      else this.drawIdle(this.aw.airCardHtml(this.airCard(this.airSel.a)));
      return;
    }
    const sel = this.selection;
    if (sel && this.info === "unit") {
      if (this.showingResult) return;
      this.drawIdle(this.aw.unitCardHtml(this.card(sel.unit)));
      return;
    }
    this.drawIdle(null);
  }

  /** R-UI-04 idle state, as in SC: always three cells — the selected unit's card (`left`;
   * null: the selected hex, «режим гекса») | the minimap | the hex under the pointer. */
  private drawIdle(left: string | null) {
    const el = document.getElementById("attack")!;
    let box = el.querySelector<HTMLElement>(".aw.idle");
    if (!box) {
      el.innerHTML = `<div class="aw idle"><div id="hx-left"></div>
        <div class="aw-center hx-center" title="${attrText(`${this.t("ui.minimap")}\n${this.t("ui.minimap_hint")}`)}"><div id="hx-mm"></div></div>
        <div id="hx-right"></div></div>`;
      box = el.querySelector<HTMLElement>(".aw.idle")!;
      this.minimap.mount(el.querySelector<HTMLElement>("#hx-mm")!);
    }
    // `.hexmode`: the left cell is a hex, not a unit (e2e checks «i» by it).
    box.classList.toggle("hexmode", left === null);
    el.style.display = "block";
    if (left === null) this.drawHexCard("left");
    else {
      const cell = document.getElementById("hx-left");
      if (cell) cell.outerHTML = left.replace(/^\s*<div class="aw-card left/, '<div id="hx-left" class="aw-card left');
    }
    this.drawHexCard("right");
    this.drawMinimap();
  }

  private drawHexCard(side: "left" | "right") {
    const cell = document.getElementById(side === "left" ? "hx-left" : "hx-right");
    if (!cell) return;
    // No empty placeholders (as in SC): the selected hex, else the last touched one, else the
    // hex in the middle of the screen; on the right the hex under the pointer, else the same.
    const at = side === "left" ? (this.picked ?? this.lineCell ?? this.screenCell()) : (this.pointer ?? this.lineCell ?? this.picked ?? this.screenCell());
    const rules = { roadAp: this.ctx.roadAp, trackAp: this.ctx.trackAp, entrenchMinSupply: this.ctx.rules.supply.entrench_min_supply };
    const touch = window.matchMedia("(hover: none)").matches;
    cell.outerHTML = hexCardHtml(at ? this.hexFacts(at) : null, side === "left" ? "selected" : "cursor", side, this.ru, rules, touch).replace(
      `class="aw-card hx-card ${side}`,
      `id="hx-${side}" class="aw-card hx-card ${side}`,
    );
  }

  /** The map hex in the middle of the screen, if any. */
  private screenCell(): Cell | null {
    const c = this.cellAt(window.innerWidth / 2, window.innerHeight / 2);
    return this.ctx.hexes.has(key(c.col, c.row)) ? c : null;
  }

  private drawMinimap() {
    if (!this.state || !this.minimap.canvas.isConnected) return;
    const a = this.camera.toWorld(0, 0);
    const b = this.camera.toWorld(window.innerWidth, window.innerHeight);
    const owners = new Map(this.state.control.map(([[c, r], s]) => [key(c, r), s] as const));
    const hexes = [...this.ctx.hexes.values()].map((h) => {
      const p = hexCenter({ q: h.q, r: h.r }, this.size);
      const o = owners.get(key(h.col, h.row));
      return { x: p.x, y: p.y, color: o === undefined ? (h.terrain === "sea" ? "#36607f" : "#5a5650") : light(this.colors[o] ?? 0xb08d57, 0.2) };
    });
    const dots = this.mapUnits.map((u) => {
      const p = hexCenter(offsetToAxial({ col: u.col, row: u.row }), this.size);
      return { x: p.x, y: p.y, color: light(this.colors[u.side] ?? 0xb08d57, 0.1) };
    });
    // The frame is clipped to the map, so it stays visible when the whole map is on screen.
    const m = this.ctx.minimap.world;
    const x0 = Math.max(a.x, m.x);
    const y0 = Math.max(a.y, m.y);
    const x1 = Math.min(b.x, m.x + m.w);
    const y1 = Math.min(b.y, m.y + m.h);
    this.minimap.draw(hexes, dots, x1 > x0 && y1 > y0 ? { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } : null, this.size);
  }

  /** A side's supply by hex (cached per refresh). */
  private sideSupply(side: number): Map<string, number> {
    let m = this.supplyBySide.get(side);
    if (!m) {
      m = new Map((JSON.parse(this.game.supplyMap(side)) as [number, number, number][]).map(([x, y, v]) => [key(x, y), v]));
      this.supplyBySide.set(side, m);
    }
    return m;
  }

  /** What hex mode and the pointer line tell about a hex. */
  private hexFacts(c: Cell): HexFacts | null {
    const k = key(c.col, c.row);
    const h = this.ctx.hexes.get(k);
    if (!h) return null;
    const side = this.viewer;
    if (!this.supplyHere) this.supplyHere = new Map((JSON.parse(this.game.supplyMap(side)) as [number, number, number][]).map(([x, y, v]) => [key(x, y), v]));
    if (!this.zocHere) this.zocHere = new Set((JSON.parse(this.game.zoc(side)) as [number, number][]).map(([x, y]) => key(x, y)));
    const owner = this.state.control.find(([[x, y]]) => x === c.col && y === c.row)?.[1];
    const u = this.unitAt(c.col, c.row);
    const closed = this.state.neutral.some(([x, y]) => x === c.col && y === c.row);
    const cease = ceasefireAt(this.ceasefires).get(k) ?? null;
    const shut = this.closedHere().get(k) ?? null;
    const info = this.ctx.terrain.get(h.terrain) ?? null;
    if (!this.placeAt) this.placeAt = new Map(this.ctx.places.map((p) => [key(p.hex[0], p.hex[1]), p] as const));
    const place = this.placeAt.get(k);
    const fort = this.fortAt(c.col, c.row);
    const source = this.state.sources?.find(({ hex: [x, y] }) => x === c.col && y === c.row);
    // R-SUP-04: what supply would be here after entering — for hexes not own yet.
    let forecast: number | null = null;
    if (h.terrain !== "sea" && owner !== side && !closed && !cease && !shut && info && info.ap > 0 && !(u && u.side !== side)) {
      if (!this.forecastHere.has(k)) this.forecastHere.set(k, this.game.supplyIf(side, c.col, c.row));
      forecast = this.forecastHere.get(k)!;
    }
    return {
      col: c.col,
      row: c.row,
      terrain: h.terrain,
      terrainName: this.t(`terrain.${h.terrain}`, h.terrain),
      texture: this.ctx.terrainTexture(h.terrain),
      closed,
      ceasefire: cease ? this.nationName(cease) : null,
      borderClosed: shut ? this.nationName(shut) : null,
      info: info && fort ? { ...info, max_entrench: fort.max_entrench } : info,
      fort,
      control: owner === undefined ? this.t("ui.nobody", "—") : this.sideName(owner),
      supply: this.supplyHere.get(k) ?? null,
      picture: this.ctx.hexPicture?.(c.col, c.row) ?? null,
      place: place ? { name: place.name, city: place.city, source: source?.value ?? place.source, objective: place.objective } : null,
      holderSupply: place?.city !== null && place?.city !== undefined && owner !== undefined ? (this.sideSupply(owner).get(k) ?? 0) : null,
      forecast,
      road: this.ctx.roadHexes.has(k) ? "road" : this.ctx.trackHexes.has(k) ? "track" : null,
      enemyZoc: this.zocHere.has(k),
      canal: this.canalAt(c.col, c.row),
      port: this.state.ports?.find(({ hex: [x, y] }) => x === c.col && y === c.row),
      occupant: [u, this.navalAt(c.col, c.row)].filter((unit): unit is LiveUnit => !!unit).map((unit) => {
        const frozen = this.frozenNation(unit);
        return `${this.unitName(unit)}${unit.hq_rating != null ? ` ★${unit.hq_rating}` : ""} (${this.sideName(unit.side)})${frozen ? ` · ${fill(this.t("ui.ceasefire_of"), { nation: this.nationName(frozen) })}` : ""}`;
      }).join(" · ") || null,
    };
  }

  /** R-MOVE-02: the hex's canal sides and their bridges (null: no canal). */
  private canalAt(col: number, row: number): CanalSide[] | null {
    const at = (e: { a: [number, number]; b: [number, number] }) => (e.a[0] === col && e.a[1] === row) || (e.b[0] === col && e.b[1] === row);
    const same = (x: { a: [number, number]; b: [number, number] }, y: { a: [number, number]; b: [number, number] }) =>
      (x.a.join() === y.a.join() && x.b.join() === y.b.join()) || (x.a.join() === y.b.join() && x.b.join() === y.a.join());
    const sides = (this.ctx.canals ?? []).filter(at);
    if (!sides.length) return null;
    return sides.map((e): CanalSide => {
      if ((this.state.pending_bridges ?? []).some((p) => same(p, e))) return "building";
      const b = this.state.bridges.find((x) => same(x, e));
      return b ? b.state : "none";
    });
  }

  /** SC UI item 2: the selected unit's move to the hex under the pointer, if
   * reachable — its cost and the AP left after it. */
  private moveUnder(): { path: [number, number][]; left: number } | null {
    const sel = this.selection;
    const c = this.pointer;
    if (!sel || !c || this.transfer || this.heli || this.navalAction || sel.aimed) return null;
    const r = sel.reach.find((h) => h.col === c.col && h.row === c.row);
    if (!r) return null;
    const path = JSON.parse(this.game.pathTo(sel.unit.id, c.col, c.row)) as [number, number][];
    return { path, left: Math.max(0, sel.unit.ap_halves - r.cost_halves) / 2 };
  }

  private drawMovePath() {
    const m = this.moveUnder();
    drawPath(this.pathG, this.size, m ? this.selection!.unit : null, m?.path ?? []);
  }

  /** R-UI-04: the line about the hex under the pointer, bottom left. */
  private drawPointerLine() {
    const el = document.getElementById("hover-line");
    if (!el) return;
    const f = this.lineCell && this.hexFacts(this.lineCell);
    if (!f || this.state.outcome) {
      el.style.display = "none";
      return;
    }
    const target = this.selection?.targets.some((t) => {
      const u = this.mapUnits.find((x) => x.id === t.target);
      return u && u.col === f.col && u.row === f.row;
    });
    const supply =
      f.forecast !== null
        ? ` · ${fill(this.t("ui.supply_after_entry"), { n: f.forecast })}`
        : f.supply === null
          ? ""
          : ` · ${this.t("ui.supply_short")} ${f.supply}`;
    const when = this.t(this.state.night ? "ui.night" : "ui.day");
    const m = this.moveUnder();
    const after = m ? ` · ${fill(this.t("ui.ap_after_move"), { n: num(m.left, 1) })}` : "";
    // As in SC: the terrain in small capitals, the coordinates under it; then holder, day / night, supply.
    // Stage 4b: «Перемирие: Иордания» / «граница закрыта» where it applies.
    const note = f.ceasefire ? ` · ${fill(this.t("ui.ceasefire_of"), { nation: f.ceasefire })}` : f.borderClosed ? ` · ${this.t("ui.hex.border_closed")}` : "";
    el.innerHTML = `${target ? `${this.t("ui.target")}: ` : ""}${f.terrainName} (${f.col}, ${f.row})<div class="hl-sub">${f.control} · ${when}${note}${supply}${after}</div>`;
    el.style.display = "block";
  }

  private clearAim() {
    this.aimLayer.removeChildren().forEach((c) => c.destroy({ children: true }));
  }

  private drawAim(a: LiveUnit, d: LiveUnit, attackerLoss: number, defenderLoss: number) {
    this.clearAim();
    drawAim(this.aimLayer, this.size, a, d, attackerLoss, defenderLoss, this.colors, this.ctx.flags);
  }

  /** R-UI-04 card data of a unit for the attack window. */
  private card(u: LiveUnit): CardData {
    const tech = this.state.sides.find((x) => x.id === u.side)?.tech ?? {};
    const base = pickSprite(this.sprites, u.class, u.nation, tech, this.ctx.startDate ? Number(this.ctx.startDate.slice(0, 4)) : undefined, u.model);
    const ref = base ? styledSprite(base, "miniature", this.sprites, this.ctx.minis) : null;
    const nation = (u.nation ? this.t(`nation.${u.nation}`, "") : "") || this.sideName(u.side);
    // «Модель (или ПТУР ур. N у пехоты) · штаб»; the country goes in brackets after the name.
    const parts: string[] = [];
    const model = base ? this.ru[`model.${base.id}`] : undefined;
    if (model) parts.push(model);
    else if ((tech.antitank ?? 1) > 1 && u.class === "infantry") parts.push(fill(this.t("ui.atgm_level"), { n: tech.antitank ?? 1 }));
    const hq = this.state.units.find((h) => h.id === u.attached_hq);
    // R-EVT-01: a unit of a nation out of the war says so first.
    const out = this.frozenNation(u);
    if (out) parts.push(fill(this.t("ui.ceasefire_of"), { nation: this.nationName(out) }));
    if (u.hq_rating != null) parts.push(fill(this.t("ui.hq_rating"), { r: u.hq_rating }));
    else if (u.naval) parts.push(this.t(u.naval === "transport" ? "ui.naval.transport" : "ui.naval.sea_supply"));
    else if (!hq) parts.push(this.t("ui.not_attached"));
    // Mid-line the HQ's name starts lower-case where the language wants it (locale key `ui.inline_lowercase`: ru «1», en «0»).
    else parts.push(hq.name ? this.unitName(hq).replace(/^./, (c) => (this.t("ui.inline_lowercase") === "1" ? c.toLowerCase() : c)) : fill(this.t("ui.under_hq"), { r: hq.hq_rating ?? "" }));
    const facing = faceEnemy(u, this.state.units, this.facing.get(u.id) ?? this.ctx.sideFacing[u.side] ?? "left");
    const portrait = u.naval && (!base || u.naval === "transport")
      ? app6TokenHtml(u.naval === "transport" ? "transport" : u.class, 84,
        this.colors[u.side] ?? 0xb08d57, this.ctx.flags[u.side] ?? null, String(u.strength ?? "?"))
      : tokenHtml({
      w: 84,
      color: this.colors[u.side] ?? 0xb08d57,
      flag: this.ctx.flags[u.side] ?? null,
      label: u.hq_rating != null ? `★${u.hq_rating}` : String(u.strength ?? "?"),
      model: ref?.style === "miniature" ? ref.url : (base?.url ?? null),
      anchor: ref?.style === "miniature" ? ref.anchor : [0.5, 0.7],
      mirrored: facing === "right",
    });
    return {
      unit: u,
      title: this.unitName(u),
      nation,
      subtitle: parts.join(" · "),
      portrait,
      stars: expStars(u.exp ?? 0),
      apMax: this.ctx.classAp.get(u.class) ?? null,
      maxEntrench: this.fortAt(u.col, u.row)?.max_entrench ?? this.ctx.maxEntrench.get(u.terrain) ?? null,
      terrainName: this.t(`terrain.${u.terrain}`, u.terrain),
      fireName: this.t(`fire.${u.class}`, this.t(`unit.${u.class}`, u.class)),
    };
  }

  /** Forecast for a target: hover (preview) or aim (with the buttons). */
  private showForecast(target: Target, aimed: boolean) {
    const sel = this.selection;
    const defender = this.mapUnits.find((u) => u.id === target.target);
    if (!sel || !defender) return;
    const f = JSON.parse(this.game.forecast(sel.unit.id, target.target)) as Forecast;
    const ex = JSON.parse(this.game.explain(sel.unit.id, target.target)) as Explained;
    const actions = aimed
      ? `<button id="strike">${this.t(target.kind === "attack" ? (sel.unit.naval === "transport" ? "ui.act.land" : "ui.attack") : "ui.bombard")}</button> <button id="cancel">${this.t("ui.cancel")}</button>`
      : "";
    this.aw.showTarget(this.card(sel.unit), this.card(defender), f, ex, actions);
    // R-UI-04, as in SC: the odds over the target, a glowing ring and a line from the attacker.
    const loss = f.kind === "attack" ? f.forecast : { attacker_losses: { expected: 0 }, defender_losses: f.defender_losses };
    this.drawAim(sel.unit, defender, lossInt(loss.attacker_losses.expected), lossInt(loss.defender_losses.expected));
    // R-TUT-02 fact «прогноз показан» — of a ground attack (R-COMBAT-03), not of a
    // bombardment; the tracker keeps it for the step.
    if (this.ctx.tutorial && target.kind === "attack" && this.forecastTarget !== target.target) {
      this.forecastTarget = target.target;
      this.tutorialSync();
    }
    if (aimed) {
      document.getElementById("strike")!.onclick = () => this.selection && this.strike(this.selection.unit, target);
      document.getElementById("cancel")!.onclick = () => {
        if (!this.selection) return;
        this.selection.aimed = null;
        this.showWindow();
      };
    }
  }

  /** The pointer: the line about its hex, hex mode's right card, a target's forecast. */
  private hover(x: number, y: number) {
    if (this.replay) return;
    if (!this.state || this.state.outcome) return;
    const c = this.cellAt(x, y);
    const moved = !this.pointer || this.pointer.col !== c.col || this.pointer.row !== c.row;
    this.pointer = this.ctx.hexes.has(key(c.col, c.row)) ? c : null;
    if (this.pointer) this.lineCell = this.pointer;
    if (moved) {
      this.drawMovePath();
      this.drawPointerLine();
      // The idle panel's right cell follows the pointer (no-op while a forecast is shown).
      this.drawHexCard("right");
    }
    if (this.airSel && !this.airSel.aimed) {
      const t = this.airTargetAt(c.col, c.row);
      const id = t ? (t.kind === "unit" ? t.target : -1 - (t.kind !== "bridge" ? t.hex[0] * 1000 + t.hex[1] : 0)) : null;
      if (id === this.hovered) return;
      this.hovered = id;
      if (t) this.showAirForecast(t, false);
      else this.showWindow();
      return;
    }
    const sel = this.selection;
    if (!sel || sel.aimed || this.info !== "unit" || this.showingResult) return;
    const there = this.pickUnit(c.col, c.row, x, y);
    const target = there ? sel.targets.find((t) => t.target === there.id) : undefined;
    const id = target?.target ?? null;
    if (id === this.hovered) return;
    this.hovered = id;
    if (target) this.showForecast(target, false);
    else this.showWindow();
  }

  /** R-UI-04: the formation's name from the scenario, or the class when it has none. */
  private unitName(u: LiveUnit): string {
    const cls = this.t(`unit.${u.class}`, u.class);
    return u.name ? this.t(u.name, cls) : cls;
  }

  /** Unit name with its hex, for HQ and target lists. */
  private unitLabel(u: LiveUnit): string {
    return `${this.unitName(u)}${u.hq_rating != null ? ` ★${u.hq_rating}` : ""} [${u.col}, ${u.row}]`;
  }

  /** The core's refusal of a command, in Russian; null if it would be accepted. */
  private refusal(cmd: object): string | null {
    const r = this.game.check(JSON.stringify(cmd));
    return r ? refusalText(r, this.ru) : null;
  }

  /** R-UI-04 action bar: each action's availability and reason from the core. */
  private actionStates(): Record<ActionId, ActionState> {
    const u = this.selection?.unit;
    const out = {} as Record<ActionId, ActionState>;
    const none = { enabled: false, tip: this.t("ui.act.no_unit") };
    for (const a of ACTIONS) out[a] = none;
    // R-UI-05 «Отмена хода» off in the options: no undo at all.
    const undoOn = isOn(this.ctx.settings, "undo");
    const canUndo = undoOn && this.game.canUndo();
    out.undo = { enabled: canUndo, tip: this.t(!undoOn ? "ui.act.undo_disabled" : canUndo ? "ui.act.undo_tip" : "ui.act.undo_off") };
    if (this.airSel && !this.state.outcome) return this.airActionStates(out);
    if (!u || this.state.outcome) return out;
    if (u.fortify_class) {
      const refused = this.refusal({ type: "fortify", unit: u.id });
      out.fortify = { enabled: !refused, tip: refused ?? this.t("ui.act.fortify_tip") };
    }
    const mode = this.amphibiousMode(u);
    if (mode) {
      const available = mode === "land"
        ? !!u.landing_ready
        : (JSON.parse(this.game.navalEmbarkHexes(u.id)) as unknown[]).length > 0;
      const on = this.navalAction?.mode === mode;
      out[mode] = {
        enabled: available, on,
        tip: this.t(available ? `ui.act.${mode}_${on ? "on" : "tip"}` : `ui.act.${mode}_off`),
      };
    }
    if (u.naval) {
      const canBombard = this.selection?.targets.some((t) => t.kind === "bombard") ?? false;
      out.bombard = { enabled: canBombard, tip: this.t(canBombard ? "ui.act.bombard_tip" : "ui.act.no_targets") };
      return out;
    }
    const cost = (elite: boolean) => {
      try {
        return this.game.reinforceCost(u.id, 1, elite);
      } catch {
        return "—";
      }
    };
    for (const elite of [false, true]) {
      const refused = this.refusal({ type: "reinforce", unit: u.id, steps: 1, elite });
      out[elite ? "elite" : "reinforce"] = {
        enabled: !refused,
        tip: refused ?? fill(this.t(elite ? "ui.act.elite_tip" : "ui.act.reinforce_tip"), { cost: cost(elite) }),
      };
    }
    const tt = JSON.parse(this.game.transferTargets(u.id)) as TransferTargets;
    if (tt.cost !== null && tt.hexes.length) {
      out.transfer = { enabled: true, on: !!this.transfer, tip: this.transfer ? this.t("ui.act.transfer_on") : fill(this.t("ui.act.transfer_tip"), { cost: tt.cost }) };
    } else {
      const own = hex([u.col, u.row]);
      out.transfer = { enabled: false, tip: tt.cost === null ? (this.refusal({ type: "transfer", unit: u.id, to: own }) ?? this.t("ui.act.no_targets")) : this.t("refusal.transfer.NoRoute") };
    }
    // R-AIR-04: helicopter transfer — the core's dry run gives the landing hexes.
    const heli = JSON.parse(this.game.heliTargets(u.id)) as HeliTarget[];
    out.heli = heli.length
      ? { enabled: true, on: !!this.heli, tip: this.t(this.heli ? "ui.act.heli_on" : "ui.act.heli_tip") }
      : { enabled: false, tip: this.refusal({ type: "heli_transfer", unit: u.id, to: hex([u.col, u.row]) }) ?? this.t("ui.act.no_targets") };
    const pinRefused = this.refusal({ type: "pin_to_hq", unit: u.id, hq: null });
    const hq = this.state.units.find((h) => h.id === u.attached_hq);
    out.pin = { enabled: !pinRefused, tip: pinRefused ?? fill(this.t("ui.act.pin_tip"), { hq: hq ? this.unitLabel(hq) : this.t("ui.not_attached") }) };
    const bridges = JSON.parse(this.game.bridgeTargets(u.id)) as BridgeTarget[];
    const bombards = (this.selection?.targets ?? []).filter((t) => t.kind === "bombard");
    if (bombards.length || bridges.some((b) => b.kind === "bombard")) {
      out.bombard = { enabled: true, tip: this.t("ui.act.bombard_tip") };
    } else {
      const enemy = this.nearestEnemy(u);
      out.bombard = { enabled: false, tip: enemy ? (this.refusal({ type: "bombard", unit: u.id, target: enemy.id }) ?? this.t("ui.act.no_targets")) : this.t("ui.act.no_targets") };
    }
    if (bridges.some((b) => b.kind === "build")) {
      out.bridge = { enabled: true, tip: this.t(u.class === "roller_bridge" ? "ui.act.roller_bridge_tip" : "ui.act.bridge_tip") };
    } else if ((this.state.pending_bridges ?? []).some((p) => p.engineer === u.id)) {
      out.bridge = { enabled: false, tip: this.t("ui.act.bridge_pending") };
    } else {
      // The core's reason towards each neighbour; «no canal» only if every side says so.
      const a = offsetToAxial({ col: u.col, row: u.row });
      const reasons = HEX_DIRS.map(([dq, dr]) => this.refusal({ type: "build_bridge", unit: u.id, toward: { q: a.q + dq, r: a.r + dr } })).filter((r): r is string => !!r);
      const noCanal = this.t("refusal.bridge.NoCanal");
      out.bridge = { enabled: false, tip: reasons.find((r) => r !== noCanal) ?? reasons[0] ?? this.t("ui.act.no_targets") };
    }
    return out;
  }

  private nearestEnemy(u: LiveUnit): LiveUnit | undefined {
    const a = offsetToAxial({ col: u.col, row: u.row });
    const dist = (v: LiveUnit) => {
      const b = offsetToAxial({ col: v.col, row: v.row });
      return (Math.abs(a.q - b.q) + Math.abs(a.r - b.r) + Math.abs(a.q + a.r - b.q - b.r)) / 2;
    };
    return this.state.units.filter((v) => v.side !== u.side).sort((x, y) => dist(x) - dist(y))[0];
  }

  /** R-UI-04 action bar (component «Панель действий»). */
  private drawActionBar() {
    const el = document.getElementById("actionbar")!;
    if (this.state.outcome) {
      el.style.display = "none";
      return;
    }
    el.style.display = "flex";
    const states = this.actionStates();
    el.innerHTML = actionBarHtml(states, this.selection && this.info === "unit" ? "unit" : "hex", this.ru, this.layers, this.dev, this.amphibiousMode(this.selection?.unit), !!this.selection?.unit.fortify_class, !!this.airSel?.a.fighter);
    document.getElementById("prev-unit")!.onclick = () => this.nextUnit(-1);
    document.getElementById("next-unit")!.onclick = () => this.nextUnit(1);
    document.getElementById("info-mode")!.onclick = () => this.toggleInfo();
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-layer]")) {
      b.onclick = () => this.toggleLayer(b.dataset.layer as Layer);
    }
    for (const b of el.querySelectorAll<HTMLButtonElement>("[data-action]")) {
      const a = b.dataset.action as ActionId;
      b.onclick = () => {
        if (states[a].enabled && !this.aiTurn() && !this.aiRunning) this.act(a);
      };
    }
  }

  private act(a: ActionId) {
    if (this.airSel && a !== "undo") {
      this.airAct(a);
      return;
    }
    const u = this.selection?.unit;
    if (a === "undo") {
      void this.undo();
      return;
    }
    if (!u) return;
    this.navalAction = a === this.navalAction?.mode ? this.navalAction : null;
    if (a === "fortify") {
      void this.run(() => this.game.apply(JSON.stringify({ type: "fortify", unit: u.id })));
    } else if (a === "embark" || a === "land") {
      const options = a === "embark" ? this.game.navalEmbarkHexes(u.id) : this.game.navalLandingHexes(u.id);
      this.navalAction = this.navalAction ? null : { mode: a, hexes: JSON.parse(options) as [number, number][] };
      this.transfer = null;
      this.heli = null;
      this.redrawOverlay();
      this.drawActionBar();
    } else if (a === "reinforce" || a === "elite") {
      void this.run(() => this.game.apply(JSON.stringify({ type: "reinforce", unit: u.id, steps: 1, elite: a === "elite" })));
    } else if (a === "heli") {
      this.heli = this.heli ? null : (JSON.parse(this.game.heliTargets(u.id)) as HeliTarget[]);
      this.transfer = null;
      this.redrawOverlay();
      this.drawActionBar();
    } else if (a === "transfer") {
      this.transfer = this.transfer ? null : (JSON.parse(this.game.transferTargets(u.id)) as TransferTargets);
      this.heli = null;
      this.redrawOverlay();
      this.drawActionBar();
    } else if (a === "pin") {
      const hqs = this.state.units.filter((h) => h.side === u.side && h.hq_rating != null);
      const choice = (hq: number | null, label: string, on: boolean) =>
        `<button data-cmd="${attr({ type: "pin_to_hq", unit: u.id, hq })}" class="${on ? "on" : ""}">${label}</button>`;
      this.popover(this.t("ui.act.choose_hq"), [
        choice(null, this.t("ui.hq_auto"), u.pinned_hq === null),
        ...hqs.map((h) => choice(h.id, this.unitLabel(h), u.pinned_hq === h.id)),
      ]);
    } else if (a === "bombard") {
      const sel = this.selection!;
      const targets = sel.targets.filter((t) => t.kind === "bombard");
      const bridges = u.naval ? [] : (JSON.parse(this.game.bridgeTargets(u.id)) as BridgeTarget[]).filter((b) => b.kind === "bombard");
      if (targets.length === 1 && !bridges.length) {
        this.aim(targets[0]!);
        return;
      }
      const items = targets.map((t) => {
        const v = this.mapUnits.find((x) => x.id === t.target);
        return `<button data-aim="${t.target}">${v ? this.unitLabel(v) : t.target}</button>`;
      });
      for (const b of bridges) {
        items.push(`<button data-cmd="${attr({ type: "bombard_bridge", unit: u.id, a: hex(b.a), b: hex(b.b) })}">${this.t("ui.bombard_bridge")} [${b.a.join(", ")}]–[${b.b.join(", ")}]</button>`);
      }
      this.popover(this.t("ui.act.choose_target"), items);
    } else if (a === "bridge") {
      const builds = (JSON.parse(this.game.bridgeTargets(u.id)) as BridgeTarget[]).filter((b) => b.kind === "build");
      const cmd = (b: BridgeTarget) => ({ type: "build_bridge", unit: u.id, toward: hex(b.b) });
      if (builds.length === 1) {
        void this.run(() => this.game.apply(JSON.stringify(cmd(builds[0]!))));
        return;
      }
      this.popover(
        this.t("ui.act.choose_bridge"),
        builds.map((b) => `<button data-cmd="${attr(cmd(b))}">${this.t("ui.build_bridge")} [${b.a.join(", ")}]–[${b.b.join(", ")}]</button>`),
      );
    }
  }

  /** A short list of choices above the action bar (HQ, bombardment target, bridge). */
  private popover(title: string, items: string[]) {
    const box = document.getElementById("combat")!;
    box.innerHTML = `<div class="pop-title">${title}</div><div class="pop-list">${items.join("")}</div>
      <div class="actions"><button id="pop-close">${this.t("ui.cancel")}</button></div>`;
    box.style.display = "block";
    this.bindCommands(box);
    for (const b of box.querySelectorAll<HTMLButtonElement>("[data-aim]")) {
      b.onclick = () => {
        const t = this.selection?.targets.find((x) => x.target === Number(b.dataset.aim));
        this.showAdvanceOrHide();
        if (t) this.aim(t);
      };
    }
    document.getElementById("pop-close")!.onclick = () => this.showAdvanceOrHide();
  }

  /** R-UI-04 «i»: unit information (attack mode) or hexes. */
  private toggleInfo() {
    if (!this.selection) return;
    this.info = this.info === "unit" ? "hex" : "unit";
    this.hovered = null;
    this.drawActionBar();
    if (this.info === "unit" && this.selection.aimed) this.aim(this.selection.aimed);
    else this.showWindow();
  }

  private aim(target: Target) {
    if (!this.selection) return;
    this.selection.aimed = target;
    if (this.info !== "unit") {
      this.info = "unit";
      this.drawActionBar();
    }
    this.showForecast(target, true);
  }

  private strike(unit: LiveUnit, target: Target) {
    const before = this.card(unit);
    const defBefore = this.mapUnits.find((u) => u.id === target.target);
    const defCard = defBefore ? this.card(defBefore) : null;
    this.navalAction = null;
    this.clearAim();
    this.showingResult = true;
    void this.run(() => (target.kind === "attack" ? this.game.attack(unit.id, target.target) : this.game.bombard(unit.id, target.target))).then(
      (events) => {
        if (this.selection) this.selection.aimed = null;
        this.showResult(events, before, defCard);
      },
    );
  }

  /** R-UI-04: the actual losses in the window's centre for ~1 s, then the unit card again. */
  private showResult(events: unknown[], att: CardData, def: CardData | null) {
    const combat = events.find((e) => (e as { type: string }).type === "combat_resolved") as
      | { attacker_losses: number; defender_losses: number }
      | undefined;
    const bombard = events.find((e) => (e as { type: string }).type === "bombarded") as { losses: number } | undefined;
    if (!combat && !bombard) {
      this.showingResult = false;
      this.showWindow();
      return;
    }
    // Cards after the combat (a destroyed unit keeps its last card).
    const now = (c: CardData | null) => {
      const u = c && this.mapUnits.find((x) => x.id === c.unit.id);
      return u ? this.card(u) : c;
    };
    this.aw.showResult(now(att), now(def), combat?.attacker_losses ?? 0, combat?.defender_losses ?? bombard!.losses, RESULT_MS, () => {
      this.showingResult = false;
      this.showWindow();
    });
    this.showAdvanceOrHide();
  }

  private showAdvanceOrHide(keepResult = false) {
    const box = document.getElementById("combat")!;
    const p = this.state?.pending_advance;
    if (p) {
      if (!keepResult) box.innerHTML = `<div class="actions" id="after"></div>`;
      const after = document.getElementById("after") ?? box;
      after.innerHTML = `<button id="advance">${this.t("ui.advance")}</button>`;
      box.style.display = "block";
      document.getElementById("advance")!.onclick = () => void this.run(() => this.game.advance(p[0]));
    } else if (!keepResult) {
      box.style.display = "none";
    }
  }

  /** R-UI-05 keys: N next unit, Enter end of phase, Ctrl/Cmd+Z undo, U unit pictures (miniature → medallion → APP-6),
   * I unit / hex, L phase summary, layers S Z H A O T (without modifiers: Ctrl+Z stays undo), Esc deselect. */
  private key(e: KeyboardEvent) {
    if (document.getElementById("fog-handoff")) return;
    if (this.replay) {
      if (e.key === "Escape") void this.closeReplay();
      else if (e.target instanceof HTMLSelectElement || e.target instanceof HTMLInputElement) return;
      else if (e.key === "ArrowLeft") this.replayStep(-1);
      else if (e.key === "ArrowRight") this.replayStep(1);
      else return;
      e.preventDefault();
      return;
    }
    if (this.warFrom && document.getElementById("modal")!.style.display !== "flex" && !(e.target instanceof HTMLInputElement)) {
      const k = e.key.toLowerCase();
      if (e.key === "Escape") {
        this.closeWar();
        e.preventDefault();
        return;
      }
      if (k === "n" || k === "т") this.closeWar();
    }
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement || this.state?.outcome || this.aiTurn() || this.aiRunning) return;
    if (document.getElementById("modal")!.style.display === "flex") return;
    const k = e.key.toLowerCase();
    if (k === "n" || k === "т") this.nextUnit(e.shiftKey ? -1 : 1);
    else if (e.key === "Enter") this.endPhase();
    else if ((k === "z" || k === "я") && (e.ctrlKey || e.metaKey)) void this.undo();
    else if (e.ctrlKey || e.metaKey || e.altKey) return;
    else if (k === "u" || k === "г") this.setStyle(nextUnitStyle(this.ctx.style));
    else if (k === "i" || k === "ш") this.toggleInfo();
    else if (k === "l" || k === "д") this.showSummary();
    else if (layerForKey(k)) this.toggleLayer(layerForKey(k)!);
    else if (e.key === "Escape") {
      if (!this.selection) return;
      this.deselect();
    } else return;
    e.preventDefault();
  }

  /** R-UI-03: miniatures, medallions or APP-6; remembered in the settings. */
  private setStyle(style: UnitStyle) {
    this.ctx.style = style;
    storeSetting(this.ctx.settingsKey, { units: style });
    void this.drawUnits();
  }

  /** R-AIR-01: aircraft as small medallions at their bases; off-map ones are not drawn. */
  private async drawAir() {
    const tokens: AirToken[] = [];
    const tex = new Map<number, Texture | null>();
    const slots = new Map<string, number>();
    this.airSpots = [];
    for (const a of this.state.air ?? []) {
      if (a.base.kind !== "hex") continue;
      const [col, row] = a.base.hex;
      const slot = slots.get(`${col},${row}`) ?? 0;
      slots.set(`${col},${row}`, slot + 1);
      const tech = this.state.sides.find((s) => s.id === a.side)?.tech ?? {};
      const base = pickSprite(this.sprites, a.class, a.nation, tech, this.ctx.startDate ? Number(this.ctx.startDate.slice(0, 4)) : undefined, a.model);
      const app6 = this.ctx.style === "app6" || !base;
      if (base && !app6 && !this.textures.has(base.url)) this.textures.set(base.url, await Assets.load<Texture>(base.url));
      tex.set(a.id, base && !app6 ? (this.textures.get(base.url) ?? null) : null);
      const mine = !a.fog_contact && a.side === this.state.active_side;
      tokens.push({
        key: a.id,
        side: a.side,
        col,
        row,
        slot,
        label: String(a.strength ?? "?"),
        stars: expStars(a.exp ?? 0),
        dim: mine && (a.sorties > 0 || a.rebased || this.state.night),
        facing: this.ctx.sideFacing[a.side] ?? "left",
        style: app6 ? "app6" : "medallion",
        cls: a.class,
        anchor: [0.5, 0.5],
        selected: this.airSel?.a.id === a.id,
        target: false,
      });
      const p = airTokenCenter(col, row, slot, this.size);
      this.airSpots.push({ id: a.id, x: p.x, y: p.y });
    }
    this.airLayer.removeChildren().forEach((c) => c.destroy({ children: true }));
    this.airLayer.addChild(drawAirTokens(tokens, tex, this.size, this.colors, this.ctx.flags));
  }

  private baseLabel(b: BaseView): string {
    return b.kind === "hex" ? `[${b.hex[0]}, ${b.hex[1]}]` : `${this.t("ui.air.offmap")} (${this.t(`base.${b.id}`, b.id)})`;
  }

  private airName(a: AirUnitView): string {
    const cls = this.t(`unit.${a.class}`, a.class);
    return a.name ? this.t(a.name, cls) : cls;
  }

  private airCard(a: AirUnitView): AirCardData {
    const tech = this.state.sides.find((x) => x.id === a.side)?.tech ?? {};
    const base = pickSprite(this.sprites, a.class, a.nation, tech, this.ctx.startDate ? Number(this.ctx.startDate.slice(0, 4)) : undefined, a.model);
    const nation = (a.nation ? this.t(`nation.${a.nation}`, "") : "") || this.sideName(a.side);
    const model = base ? this.ru[`model.${base.id}`] : undefined;
    const portrait = tokenHtml({
      w: 84,
      color: this.colors[a.side] ?? 0xb08d57,
      flag: this.ctx.flags[a.side] ?? null,
      label: String(a.strength ?? "?"),
      model: base?.url ?? null,
      anchor: [0.5, 0.75],
      mirrored: (this.ctx.sideFacing[a.side] ?? "left") === "right",
    });
    return {
      title: this.airName(a),
      subtitle: [nation, model].filter(Boolean).join(" · "),
      portrait,
      stars: expStars(a.exp ?? 0),
      strength: a.strength,
      canSortie: a.sorties === 0 && !a.rebased && !this.state.night,
      readiness: a.readiness_pct,
      fatigue: a.fatigue_pct,
      radius: a.radius_hexes,
      base: this.baseLabel(a.base),
      cls: a.class,
    };
  }

  /** R-AIR-01: select an own aircraft — its card, targets and radius. */
  private selectAir(a: AirUnitView) {
    this.selection = null;
    this.transfer = null;
    this.heli = null;
    this.navalAction = null;
    this.rebase = null;
    this.hovered = null;
    const targets = JSON.parse(this.game.airTargets(a.id)) as AirTarget[];
    const prev = this.airSel?.a.id === a.id ? this.airSel.aimed : null;
    // Keep the aim only while that target can still be struck.
    const keep = prev && targets.some((t) => JSON.stringify(t) === JSON.stringify(prev)) ? prev : null;
    this.airSel = { a, targets, aimed: keep };
    this.redrawOverlay();
    this.drawActionBar();
    this.showWindow();
    this.showAdvanceOrHide();
    void this.drawAir();
  }

  private airTargetAt(col: number, row: number): AirTarget | undefined {
    const sel = this.airSel;
    if (!sel) return undefined;
    const u = this.unitAt(col, row);
    return sel.targets.find((t) => (t.kind === "unit" ? u?.id === t.target : t.kind !== "bridge" && t.hex[0] === col && t.hex[1] === row));
  }

  /** A tap while an aircraft is selected: rebase, aim, strike; false → normal handling. */
  private airTap(col: number, row: number): boolean {
    const sel = this.airSel!;
    if (this.rebase) {
      const to = this.rebase.find((b) => b.kind === "hex" && b.hex[0] === col && b.hex[1] === row);
      this.rebase = null;
      if (to) {
        void this.run(() => this.game.apply(JSON.stringify({ type: "rebase", unit: sel.a.id, base: this.baseCmd(to) })));
        return true;
      }
    }
    const t = this.airTargetAt(col, row);
    if (!t) {
      this.airSel = null;
      return false;
    }
    const same = sel.aimed && JSON.stringify(sel.aimed) === JSON.stringify(t);
    if (same) this.strikeAir(t);
    else {
      sel.aimed = t;
      this.showAirForecast(t, true);
    }
    return true;
  }

  private baseCmd(b: BaseView): object {
    return b.kind === "hex" ? { kind: "hex", hex: hex(b.hex) } : { kind: "off_map", id: b.id };
  }

  private airCmd(t: AirTarget): object {
    const unit = this.airSel!.a.id;
    if (t.kind === "unit") return { type: "air_strike", unit, target: t.target };
    if (t.kind === "airfield") return { type: "air_strike_airfield", unit, hex: hex(t.hex) };
    if (t.kind === "source") return { type: "air_strike_source", unit, hex: hex(t.hex) };
    return { type: "air_strike_bridge", unit, a: hex(t.a), b: hex(t.b) };
  }

  /** R-AIR-02: the forecast of a strike in the attack window (hover or aim). */
  private showAirForecast(t: AirTarget, aimed: boolean) {
    const sel = this.airSel;
    if (!sel || t.kind === "bridge") return;
    let f: AirForecast;
    try {
      f = JSON.parse(this.game.forecastAir(sel.a.id, JSON.stringify(t))) as AirForecast;
    } catch {
      sel.aimed = null;
      this.showWindow();
      return;
    }
    const at = t.kind === "unit" ? this.state.units.find((u) => u.id === t.target) : null;
    const where = at ? { col: at.col, row: at.row } : t.kind !== "unit" ? { col: t.hex[0], row: t.hex[1] } : null;
    const def =
      at !== null && at !== undefined
        ? this.card(at)
        : t.kind === "source"
          ? {
              title: `${this.t("ui.air.source")} [${t.hex.join(", ")}]`,
              subtitle: fill(this.t("ui.air.source_impact"), f.source_impact ?? {}),
            }
          : {
            title: `${this.t("ui.air.airfield")} [${where?.col}, ${where?.row}]`,
            subtitle: this.sideName(this.state.air.find((a) => a.base.kind === "hex" && t.kind === "airfield" && a.base.hex[0] === t.hex[0] && a.base.hex[1] === t.hex[1])?.side ?? null),
            parked: this.state.air.filter((a) => a.base.kind === "hex" && t.kind === "airfield" && a.base.hex[0] === t.hex[0] && a.base.hex[1] === t.hex[1]).length,
          };
    const actions = aimed ? `<button id="strike">${this.t("ui.air.strike_cmd")}</button> <button id="cancel">${this.t("ui.cancel")}</button>` : "";
    this.aw.showAirTarget(this.airCard(sel.a), def, f, actions);
    if (aimed) {
      document.getElementById("strike")!.onclick = () => this.strikeAir(t);
      document.getElementById("cancel")!.onclick = () => {
        if (!this.airSel) return;
        this.airSel.aimed = null;
        this.showWindow();
      };
    }
  }

  private strikeAir(t: AirTarget) {
    const cmd = JSON.stringify(this.airCmd(t));
    const id = this.airSel?.a.id;
    void this.run(() => this.game.apply(cmd)).then((events) => {
      const strike = (events as { type: string; losses?: number; return_losses?: number }[]).find((e) => e.type === "air_strike");
      const battles = (events as { type: string }[]).filter((e) => e.type === "air_battle").length;
      // R-AIR-03: the SAM umbrella's hits before the strike.
      const sam = (events as { type: string; losses?: number }[]).filter((e) => e.type === "sam_fire").reduce((s, e) => s + (e.losses ?? 0), 0);
      const samText = sam ? ` · ${fill(this.t("ui.air.result_sam"), { sam })}` : "";
      const source = (events as { type: string; impact?: { before: number; after: number } }[])
        .find((event) => event.type === "source_struck")?.impact;
      if (source) this.toast(fill(this.t("ui.air.source_result"), source) + samText);
      else if (strike) this.toast(fill(this.t("ui.air.result"), { hit: strike.losses ?? 0, lost: strike.return_losses ?? 0, battles }) + samText);
      else if (sam) this.toast(fill(this.t("ui.air.result_sam"), { sam }));
      const a = this.state.air.find((x) => x.id === id);
      if (a) this.selectAir({ ...a });
      else this.deselect();
      if (this.airSel) this.airSel.aimed = null;
      this.showWindow();
    });
  }

  private airActionStates(out: Record<ActionId, ActionState>): Record<ActionId, ActionState> {
    const sel = this.airSel!;
    const ground = { enabled: false, tip: this.t("ui.act.ground_only") };
    for (const a of ["reinforce", "elite", "pin", "bridge", "heli"] as ActionId[]) out[a] = ground;
    const bases = JSON.parse(this.game.rebaseTargets(sel.a.id)) as BaseView[];
    out.transfer = bases.length
      ? { enabled: true, on: !!this.rebase, tip: this.t("ui.act.rebase_tip") }
      : { enabled: false, tip: this.refusal({ type: "rebase", unit: sel.a.id, base: this.baseCmd(sel.a.base) }) ?? this.t("ui.act.no_targets") };
    out.bombard = sel.targets.length ? { enabled: true, tip: this.t("ui.act.air_targets") } : { enabled: false, tip: this.state.night ? this.t("refusal.air.Night") : this.t("ui.act.no_targets") };
    // R-AIR-01: a fighter «on the ground» neither intercepts nor escorts until lifted.
    if (sel.a.fighter) {
      const cmd = { type: "air_ground", unit: sel.a.id, on_ground: !sel.a.on_ground };
      const why = this.refusal(cmd);
      out.ground = why ? { enabled: false, tip: why, on: !!sel.a.on_ground } : { enabled: true, on: !!sel.a.on_ground, tip: this.t(sel.a.on_ground ? "ui.act.ground_off_tip" : "ui.act.ground_tip") };
    }
    return out;
  }

  private airAct(a: ActionId) {
    const sel = this.airSel!;
    if (a === "ground") {
      const id = sel.a.id;
      void this.run(() => this.game.apply(JSON.stringify({ type: "air_ground", unit: id, on_ground: !sel.a.on_ground }))).then(() => {
        const a = this.state.air.find((x) => x.id === id);
        if (a) this.selectAir({ ...a });
        this.drawActionBar();
      });
    } else if (a === "transfer") {
      const bases = JSON.parse(this.game.rebaseTargets(sel.a.id)) as BaseView[];
      this.rebase = this.rebase ? null : bases;
      this.redrawOverlay();
      this.drawActionBar();
      // Off-map bases cannot be tapped: they come in a list.
      if (this.rebase) {
        this.popover(
          this.t("ui.act.choose_base"),
          bases.map((b) => `<button data-cmd="${attr({ type: "rebase", unit: sel.a.id, base: this.baseCmd(b) })}">${this.baseLabel(b)}</button>`),
        );
      }
    } else if (a === "bombard") {
      const items = sel.targets.map((t) => {
        if (t.kind === "bridge") return `<button data-cmd="${attr(this.airCmd(t))}">${this.t("ui.air.strike")}: ${this.t("ui.bombard_bridge")} [${t.a.join(", ")}]–[${t.b.join(", ")}]</button>`;
        const label =
          t.kind === "unit"
            ? (() => {
                const u = this.state.units.find((x) => x.id === t.target);
                return u ? this.unitLabel(u) : String(t.target);
              })()
            : `${this.t(t.kind === "source" ? "ui.air.source" : "ui.air.airfield")} [${t.hex.join(", ")}]`;
        return `<button data-airaim="${attr(t)}">${label}</button>`;
      });
      this.popover(this.t("ui.act.choose_target"), items);
      for (const b of document.querySelectorAll<HTMLButtonElement>("#combat [data-airaim]")) {
        b.onclick = () => {
          const t = JSON.parse(decodeURIComponent(b.dataset.airaim!)) as AirTarget;
          this.showAdvanceOrHide();
          if (this.airSel) {
            this.airSel.aimed = t;
            this.showAirForecast(t, true);
          }
        };
      }
    }
  }

  private canDeployRoller(u: LiveUnit): boolean {
    return u.class === "roller_bridge"
      && (JSON.parse(this.game.bridgeTargets(u.id)) as BridgeTarget[]).some((b) => b.kind === "build");
  }

  /** Own units that can still act (the same test as the dimming). */
  private ready(): LiveUnit[] {
    return this.mapUnits.filter(
      (u) => u.side === this.state.active_side && (u.landing_ready || (u.can_move && u.ap_halves > 0) || (u.strikes_left > 0 && u.ap_halves > 0) || this.canDeployRoller(u)),
    );
  }

  /** R-UI-05: N — the next unit that has not acted (aircraft that can fly too), in id order, cycling. */
  private nextUnit(dir: 1 | -1 = 1) {
    const planes = this.state.night ? [] : this.state.air.filter((a) => a.side === this.state.active_side && a.sorties === 0 && !a.rebased);
    const ready: { id: number; air: AirUnitView | null; ground: LiveUnit | null }[] = [
      ...this.ready().map((u) => ({ id: u.id, air: null, ground: u })),
      ...planes.map((a) => ({ id: a.id, air: a, ground: null })),
    ].sort((x, y) => x.id - y.id);
    if (!ready.length) return;
    const cur = this.airSel?.a.id ?? this.selection?.unit.id ?? (dir > 0 ? -1 : Infinity);
    const next =
      dir > 0
        ? (ready.find((u) => u.id > cur) ?? ready[0]!)
        : ([...ready].reverse().find((u) => u.id < cur) ?? ready[ready.length - 1]!);
    let at: { col: number; row: number } | null = null;
    if (next.ground) {
      this.select(next.ground);
      at = next.ground;
    } else if (next.air) {
      this.selectAir(next.air);
      if (next.air.base.kind === "hex") at = { col: next.air.base.hex[0], row: next.air.base.hex[1] };
    }
    if (at) {
      const c = hexCenter(offsetToAxial(at), this.size);
      this.camera.centerOn(c.x, c.y);
    }
  }

  /** R-UI-05: warn before ending the phase with strikes left on units that have a target. */
  private endPhase() {
    if (this.state.outcome || this.aiTurn() || this.aiRunning) return;
    const unused = this.mapUnits.filter(
      (u) => u.side === this.state.active_side && u.strikes_left > 0 && (JSON.parse(this.game.targets(u.id)) as Target[]).length > 0,
    );
    if (!unused.length || !isOn(this.ctx.settings, "warnUnused") || this.ctx.tutorial) {
      void this.run(() => this.game.endPhase(), true);
      return;
    }
    const box = document.getElementById("combat")!;
    box.innerHTML = `<div>${fill(this.t("ui.unused_strikes"), { n: unused.length })}</div>
      <div class="detail">${unused.map((u) => this.unitLabel(u)).join(" · ")}</div>
      <div class="actions"><button id="end-anyway">${this.t("ui.end_phase")}</button><button id="end-back">${this.t("ui.back")}</button></div>`;
    box.style.display = "block";
    document.getElementById("end-anyway")!.onclick = () => void this.run(() => this.game.endPhase(), true);
    document.getElementById("end-back")!.onclick = () => this.showAdvanceOrHide();
  }

  private modal(html: string) {
    const modal = document.getElementById("modal")!;
    modal.querySelector(".panel")!.innerHTML = `${html}<div class="menu"><button id="m-close">${this.t("ui.close")}</button></div>`;
    modal.style.display = "flex";
    document.getElementById("m-close")!.onclick = () => (modal.style.display = "none");
  }

  /** Options screen (SC «Options»): switches, unit counters, AI speed; applied on «ОК». */
  private async settings() {
    const preview = (style: UnitStyle) => {
      const side = this.state.active_side;
      const nation = this.state.units.find((u) => u.side === side && u.nation)?.nation;
      const tech = this.state.sides.find((x) => x.id === side)?.tech ?? {};
      const year = this.ctx.startDate ? Number(this.ctx.startDate.slice(0, 4)) : undefined;
      if (style === "app6") return app6TokenHtml("tank", 84, this.colors[side] ?? 0xb08d57, this.ctx.flags[side] ?? null, "10");
      const base = pickSprite(this.sprites, "tank", nation, tech, year);
      const ref = base ? styledSprite(base, style, this.sprites, this.ctx.minis) : null;
      return ref ? `<img src="${ref.url}" alt="">` : "";
    };
    const o = await editOptions({ ...optionsFrom(this.ctx.settings, this.ctx.style, this.ctx.aiSpeed, this.ctx.lang), fogLocked: true }, this.ru, preview);
    if (!o) return;
    this.ctx.aiSpeed = o.aiSpeed;
    const { units: _units, ...rest } = settingsOf(o);
    this.ctx.settings = { ...this.ctx.settings, ...rest };
    storeSetting(this.ctx.settingsKey, rest);
    // R-UI-05: another language — the page again in it; a game resumes from its autosave (a lesson restarts).
    if (o.lang !== this.ctx.lang) {
      this.save();
      if (this.ctx.tutorial) location.reload();
      else location.assign(pageUrl({ scenario: this.ctx.saveKey.replace(/^cl\.save\./, ""), resume: "1" }));
      return;
    }
    // Developer mode off: the debug layers go away with their toggles.
    if (!this.dev) for (const l of DEV_LAYERS) this.layers.delete(l);
    if (this.ctx.history) this.ctx.history.windows = o.eventWindows;
    if (this.ctx.aiSide !== null) {
      if (o.switches.trail) this.layers.add("trail");
      else this.layers.delete("trail");
    }
    if (o.style !== this.ctx.style) this.setStyle(o.style);
    else await this.refresh();
  }

  private help() {
    const keys =
      ["n", "enter", "undo", "i", "l", "s"].map((k) => `<li>${this.t(`ui.help.${k}`)}</li>`).join("") +
      `<li>${fill(this.t("ui.help.layers"), { keys: layerKeysHelp(this.ru) })}</li>` +
      ["u", "esc"].map((k) => `<li>${this.t(`ui.help.${k}`)}</li>`).join("") +
      `<li>${this.t("ui.help.ready")}</li>`;
    this.modal(`<h2>${this.t("ui.help")}</h2><b>${this.t("ui.help.keys")}</b><ul class="help">${keys}</ul><p class="help">${this.t("ui.help.mouse")}</p>`);
  }

  /** «В меню»: the game is saved (it saves after every command anyway), then the menu. */
  private menu() {
    this.save();
    const modal = document.getElementById("modal")!;
    const box = modal.querySelector(".panel")!;
    box.innerHTML = `<h2>${this.t("ui.menu")}</h2><p class="muted">${this.t("ui.menu_saved")}</p>
      <div class="menu"><button id="m-continue">${this.t("ui.continue")}</button>
      ${this.ctx.history?.briefing ? `<button id="m-briefing">${this.t("ui.briefing")}</button>` : ""}
      ${this.ctx.warAims ? `<button id="m-aims">${this.t("ui.aims.menu")}</button>` : ""}
      <button id="m-new">${this.t("ui.mm.to_main")}</button>
      <button id="m-options">${this.t("ui.opt.title")}</button>
      <button id="m-editor">${this.t("ui.open_editor")}</button></div>`;
    modal.style.display = "flex";
    document.getElementById("m-continue")!.onclick = () => (modal.style.display = "none");
    const briefing = document.getElementById("m-briefing");
    if (briefing)
      briefing.onclick = () => {
        modal.style.display = "none";
        void this.ctx.history?.briefing?.();
      };
    const aims = document.getElementById("m-aims");
    if (aims)
      aims.onclick = () => {
        modal.style.display = "none";
        void this.ctx.warAims?.();
      };
    document.getElementById("m-new")!.onclick = () => {
      modal.style.display = "none";
      void this.ctx.newGame();
    };
    document.getElementById("m-options")!.onclick = () => {
      modal.style.display = "none";
      void this.settings();
    };
    document.getElementById("m-editor")!.onclick = () => {
      const p = new URLSearchParams(location.search);
      p.set("mode", "edit");
      location.search = p.toString();
    };
  }

  /** R-UI-05: take back the last movement (until anything else happens). */
  private async undo() {
    if (this.replay || !isOn(this.ctx.settings, "undo") || !this.game.undoLast()) return;
    this.facing = this.facingUndo.pop() ?? this.facing;
    this.opponentPhases.undo(this.liveGame.commandCount());
    this.log.push(this.t("ui.undone"));
    this.save();
    await this.refresh();
    if (!this.selection) this.showAdvanceOrHide();
  }

  /** Autosave: the command log replays the game (deterministic core). */
  private save() {
    // R-ACAD-05: an academy lesson is saved too (under its own key), to resume after the app was closed.
    try {
      if (this.state?.outcome) appStorage().removeItem(this.ctx.saveKey);
      else
        appStorage().setItem(
          this.ctx.saveKey,
          encodeSave(this.liveGame.commands(), this.facing, this.ctx.aiSide, this.ctx.aiSeed, this.ctx.difficulty, this.state ? { turn: this.state.turn, side: this.state.active_side } : null, this.ctx.oldAiBonus, this.opponentPhases.snapshot()),
        );
    } catch {
      // Storage may be unavailable (private mode); the game goes on without saves.
    }
  }

  /** Runs a core command; on success refreshes the view and returns its events. */
  private async run(command: () => string, endPhase = false): Promise<unknown[]> {
    if (this.replay) return [];
    this.liveRuns++;
    try {
      const index = this.liveGame.commandCount();
      const colBefore = new Map(this.mapUnits.map((u) => [u.id, u.col] as const));
      const posBefore = this.mapUnits.map((u) => ({ id: u.id, side: u.side, col: u.col, row: u.row }));
      const sides = new Map<number, number>([...this.mapUnits, ...(this.state.air ?? [])].map((u) => [u.id, u.side] as const));
      const sideOf = new Map(this.mapUnits.map((u) => [u.id, u.side] as const));
      const events = JSON.parse(command()) as GameEvent[];
      const next = events.find((e) => e.type === "phase_started")?.side;
      const handoff = this.state.fog && this.ctx.aiSide === null && typeof next === "number" && next !== this.state.active_side;
      if (handoff) this.openHandoff(next);
      const phaseSide = events.find((event) => event.type === "phase_started")?.side as number | undefined;
      const terminalOpponent = this.aiTurn() && events.some((event) => event.type === "game_over");
      const viewer = terminalOpponent ? this.state.sides.find((side) => side.id !== this.ctx.aiSide)?.id : phaseSide;
      this.opponentPhases.record(index, this.state.active_side, this.state.fog ? new Map() : this.facing, viewer);
      this.facingUndo.push(new Map(this.facing));
      if (this.facingUndo.length > FACING_UNDO_LIMIT) this.facingUndo.shift();
      applyFacing(
        this.facing,
        events as ({ type: string } & Record<string, unknown>)[],
        (id) => colBefore.get(id),
        (id) => this.ctx.sideFacing[sideOf.get(id) ?? 0] ?? "left",
      );
      this.record(events);
      this.trace(events as ({ type: string } & Record<string, unknown>)[], posBefore);
      this.phases.add(events as ({ type: string } & Record<string, unknown>)[], (id) => sides.get(id) ?? this.known.get(id)?.side);
      if (endPhase) {
        this.picked = null;
        this.deselect();
      }
      if (handoff) {
        this.facing.clear();
        this.facingUndo = [];
        this.log = [];
        this.known.clear();
        this.phases = new PhaseLog();
        this.trailNow = [];
        this.trailLast = [];
      }
      await this.refresh();
      if (handoff) {
        const ready = document.querySelector<HTMLButtonElement>("#fog-handoff button");
        if (ready) { ready.disabled = false; ready.focus(); }
      }
      this.save();
      if (!this.selection) this.showAdvanceOrHide();
      return events;
    } catch (e) {
      this.showingResult = false;
      if (this.ctx.tutorial) { this.tutorialSync(); this.save(); }
      const box = document.getElementById("combat")!;
      box.innerHTML = `<div class="bad">${refusalText(String(e).replace(/^Error: /, ""), this.ru)}</div>`;
      box.style.display = "block";
      return [];
    } finally {
      this.liveRuns--;
    }
  }

  /** R-UI-05 «следы хода»: a new phase keeps the finished one's marks. */
  private trace(events: ({ type: string } & Record<string, unknown>)[], before: { id: number; side: number; col: number; row: number }[]) {
    const marks = trailOf(events, before);
    if (events.some((e) => e.type === "phase_started")) {
      this.trailLast = [...this.trailNow, ...marks];
      this.trailNow = [];
    } else {
      this.trailNow.push(...marks);
    }
  }

  /** Adds events to the reports; scenario messages also pop up. */
  private record(events: unknown[]) {
    const ctx = {
      ru: this.ru,
      units: this.known,
      sideName: (id: number | null) => this.sideName(id),
      decisionTitle: (id: string) => (this.state?.decisions ?? []).find((d) => d.id === id)?.title,
    };
    const messages: string[] = [];
    // R-UI-07: an important event's own message goes into its window, not a notice.
    let inWindow = false;
    for (const e of events as ({ type: string } & Record<string, unknown>)[]) {
      if (e.type === "scenario_event_fired") {
        // R-UI-07: by default a window once per game per event id (the core's
        // `first`); later firings and «только уведомления» — a notice; all in «Отчёты».
        const w = this.ctx.history?.events.get(String(e.id));
        inWindow = eventShown(this.ctx.history?.windows ?? "notices", !!e.important, !!e.first, !!w) === "window";
        if (w) {
          const effect = effectLine(
            (e.effects as Effect[]) ?? [],
            this.ru,
            (id) => this.sideName(id),
            (u) => this.t(String(u.name ?? ""), this.t(`unit.${String(u.class ?? "")}`)),
            (h) => this.placeName(h),
          );
          const line = `<b>${this.t(w.title)}</b> — ${this.t("ui.game_effect")}: ${effect}`;
          this.log.push(line);
          if (inWindow) this.stories.push({ w, effect });
          else messages.push(line);
        }
        continue;
      }
      const line = formatEvent(e, ctx);
      if (!line) continue;
      this.log.push(line);
      if (e.type === "message" && !inWindow) messages.push(line);
    }
    if (this.log.length > LOG_LIMIT) this.log.splice(0, this.log.length - LOG_LIMIT);
    // R-UI-05 «Сообщения во время хода ИИ» off: the AI phase's messages stay in «Отчёты» only.
    const quiet = this.aiRunning && !isOn(this.ctx.settings, "aiMessages");
    if (messages.length && !quiet) this.toast(messages.join("<br>"), MESSAGE_MS);
    void this.showStories();
  }

  /** R-UI-07: important events waiting for their window, shown one by one. */
  private stories: { w: EventWindow; effect: string }[] = [];
  private storyOpen = false;

  private async showStories() {
    if (this.storyOpen) return;
    this.storyOpen = true;
    while (this.stories.length) {
      const { w, effect } = this.stories.shift()!;
      const date = turnDate(this.ctx.startDate, this.state.time.day, this.ru);
      await showStory({
        title: this.t(w.title),
        image: w.image ? `${ROOT}assets/events/${w.image}.webp` : undefined,
        strip: `${date ? `${date}: ` : ""}${this.t(w.title)}`,
        body: `${paragraphs(this.ru, w.text)}<p class="story-effect"><b>${this.t("ui.game_effect")}:</b> ${effect}</p>`,
        button: this.t("ui.ok"),
      });
    }
    this.storyOpen = false;
  }

  /** R-UI-07: the unit's reference note — the model's, else the class's. */
  private unitInfo(u: LiveUnit) {
    const h = this.ctx.history;
    const tech = this.state.sides.find((x) => x.id === u.side)?.tech ?? {};
    const base = pickSprite(this.sprites, u.class, u.nation, tech, this.ctx.startDate ? Number(this.ctx.startDate.slice(0, 4)) : undefined, u.model);
    const key = (base && h?.modelInfo[base.id]) || h?.classInfo.get(u.class);
    const text = key && this.ru[key] ? paragraphs(this.ru, key) : `<p class="muted">${this.t("ui.no_info")}</p>`;
    const c = this.card(u);
    void showStory({
      title: `${c.title}${base && this.ru[`model.${base.id}`] ? ` · ${this.ru[`model.${base.id}`]}` : ""}`,
      body: `<div class="story-unit"><div class="story-portrait">${c.portrait}</div><div>${text}</div></div>`,
      button: this.t("ui.ok"),
      compact: true,
    });
  }

  private toastSeq = 0;

  private toast(html: string, ms = NOTICE_MS) {
    let el = document.getElementById("toast");
    if (!el) {
      el = document.createElement("div");
      el.id = "toast";
      el.className = "panel";
      document.body.appendChild(el);
    }
    el.innerHTML = html;
    el.style.display = "block";
    // R-UI-05: a notice hides by itself; a newer one restarts the clock (the browser may
    // rewrite the markup, so the notice is told apart by its own number, not its text).
    const shown = el;
    const n = String(++this.toastSeq);
    shown.dataset.seq = n;
    window.setTimeout(() => {
      if (shown.dataset.seq === n) shown.style.display = "none";
    }, ms);
  }

  private showOutcome() {
    const o = this.state.outcome!;
    this.aw.hide();
    document.getElementById("actionbar")!.style.display = "none";
    document.getElementById("hover-line")!.style.display = "none";
    const modal = document.getElementById("modal")!;
    const winner = o.winner === null ? this.t("ui.outcome.draw") : `${this.t(`ui.outcome.${o.level}`)}: ${this.sideName(o.winner)}`;
    modal.querySelector(".panel")!.innerHTML = `<h2>${winner}</h2>
      <p>${this.t(`ui.reason.${o.reason}`)}</p>
      <p>${o.vp.map(([id, vp]) => `${this.sideName(id)}: ${vp}`).join(" · ")} ${this.t("ui.vp")}</p>
      ${this.availableReplay() ? `<button id="outcome-replay">${this.t("ui.replay.title")}</button>` : ""}
      <button id="again">${this.t("ui.new_game")}</button>`;
    modal.style.display = "flex";
    this.save();
    const replay = document.getElementById("outcome-replay");
    if (replay) replay.onclick = () => void this.openReplay();
    document.getElementById("again")!.onclick = () => void this.ctx.newGame();
  }
}
