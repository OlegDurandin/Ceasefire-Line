// Stage 2: the client plays (hotseat) or edits (?mode=edit) a scenario on the rules core (WASM).

import { appStorage, desktopAssetRoot, installDesktopStorage, isDesktop } from "./storage";
import { loadScenarioTexts, withScenarioTexts } from "./texts";
import { mergeLocale, parseSettings, pickLang, type Lang, type Settings } from "./settings";
import { Application, Assets, Container, Graphics, Sprite, type Texture } from "pixi.js";

import { Editor } from "./editor/editor";
import type { MapDoc, ScenarioDoc } from "./editor/model";
import { phasesBefore, playtestDocs, playtestSaveKey, playtestTarget } from "./editor/session";

import { Camera } from "./camera";
import { hexCenter, hexCorners, offsetToAxial } from "./hex";
import { hillshadePlacement, type HillshadeMeta } from "./hillshade";
import { setDecimalMark, turnDate, type Rules } from "./explain";
import type { Facing } from "./facing";
import { decodeSave, difficultyOptions, NO_DIFFICULTY, savedOptions, type SaveDifficulty } from "./save";
import { parseFlag, type FlagBook } from "./render/flag";
import { Play } from "./play";
import { installTooltips } from "./ui/tooltip";
import { hexPictureCss } from "./ui/hex-picture";
import { drawControl } from "./render/control";
import type { MapLabel } from "./render/labels";
import type { MapPlace } from "./render/layers";
import { drawMap, setGridActive } from "./render/map";
import { BakedMap, textureAsset, worldPerBakePx, type TilesMeta } from "./render/tiles";
import { drawUnits, expStars, parseColor, sideColors, type Token } from "./render/units";
import { biomeOf } from "./render/warmap";
import { miniIndex, parseUnitStyle, pickSprite, styledSprite, terrainTextureUrl, type MiniIndex, type SpritesFile, type UnitStyle } from "./sprites";
import type { ScenarioView } from "./view";
import { briefingWindow, showStory, type BriefingFile, type Effect, type EventWindow, type ScenarioFacts } from "./history";
import { loadAcademy, loadCards, pageUrl, runMainMenu } from "./start";
import { ACADEMY_SAVE_PREFIX, finishLesson, lessonMode, loadProgress, startLesson, stepReached } from "./ui/academy";
import { saveAcademy } from "./ui/academy-cloud";
import { FIRST_SCENARIO, type LessonMeta } from "./ui/tutorial";
import { aiParamsFor, difficultyForSide, difficultyLevel, flagBadge, levelForOldBonus, type DifficultyOverrides, type DifficultyRules } from "./ui/side-screen";
import { app6TokenHtml } from "./ui/token-svg";
import { nationExits, nationExitsHtml, showWarAims, warAimsHtml, type EventsFile } from "./ui/war-aims";
import { optionsFrom, settingsOf } from "./ui/options-screen";
import { storeSetting } from "./settings";
import init, { Core, Game, PackageFiles, checkCard, forbiddenNames } from "./wasm/ceasefire_wasm.js";
import type { NameHit, NamesCheck, OwnTexts } from "./editor/briefing";
import type { TurnTime } from "./game-view";
import { ROOT } from "./paths";
import { download, fetchIO, openScenario, type PackageCore } from "./editor/package";
import { devBackend, tauriBackend, type EditorBackend, type HintTables, type Invoke } from "./editor/backend";
import { editorHome } from "./editor/home";
import { CARD_FILE, memoryFolder, urlFolder, USER_PREFIX, userIdOf, userStore, type ScenarioFolder } from "./user-scenarios";
import { fill } from "./history";

/** Hex corner radius in world pixels. */
const HEX_SIZE = 48;
/** How strongly the relief shading darkens the terrain textures. */
const HILLSHADE_ALPHA = 0.7;
const PARAMS = new URLSearchParams(location.search);
const SCENARIO = PARAMS.get("scenario") ?? "golan67";
/** Stage 6: a user scenario is `user:<id>` (its own namespace); null for a built-in one. */
const USER_ID = userIdOf(SCENARIO);
/** The id the scenario's texts are keyed by (`scenario.<id>.*`, `place.<id>.*`): the package id of a user scenario. */
const TEXT_ID = USER_ID ?? SCENARIO;
/** R-AI-01: the computer opponent is AI v2 (the balance reference, designer 2026-12-01); `?ai=v1` — AI v1 for comparisons. Academy lessons always play v1. */
const AI_PLAYER: "v1" | "v2" = PARAMS.get("ai") === "v1" ? "v1" : "v2";
const EDIT = PARAMS.get("mode") === "edit";
/** The main menu: `?menu=1`, or no scenario, side or editor in the URL. */
const MENU = PARAMS.get("menu") === "1" || (!PARAMS.has("scenario") && !PARAMS.has("vs") && !EDIT);
/** `?baked=0` draws the live map even when baked tiles exist (comparisons). */
const BAKED = PARAMS.get("baked") !== "0";
/** R-UI-01: `?playtest=1` — a game of the editor's (unsaved) documents. */
const PLAYTEST = !EDIT && PARAMS.get("playtest") === "1";
/** sessionStorage, which may throw when touched. */
const sessionStore = () => sessionStorage;

const text = (url: string) =>
  fetch(url).then((r) => {
    if (!r.ok) throw new Error(`${url}: ${r.status}`);
    return r.text();
  });
const optionalText = (url: string) => fetch(url).then((r) => (r.ok ? r.text() : undefined));

/** Loading messages, before the locale is loaded (R-UI-05). */
const LOADING: Record<Lang, Record<"data" | "core" | "textures" | "map" | "turn", string>> = {
  ru: { data: "Загрузка данных…", core: "Загрузка ядра…", textures: "Загрузка текстур…", map: "Загрузка карты…", turn: "Ход…" },
  en: { data: "Loading data…", core: "Loading the core…", textures: "Loading textures…", map: "Loading the map…", turn: "Turn…" },
};

async function main() {
  installTooltips();
  const panel = document.getElementById("panel")!;
  const stage = (msg: string) => {
    console.info(`[client] ${msg}`);
    panel.textContent = msg;
    panel.style.display = "block";
  };
  // The desktop app keeps settings and saves in files (storage.ts); the browser keeps localStorage.
  try {
    await installDesktopStorage();
  } catch (e) {
    console.warn(`[client] desktop storage unavailable: ${String(e)}`);
  }
  // The desktop page is tauri://localhost/: Pixi would resolve "/assets/…" to tauri://assets/… (storage.ts).
  if (isDesktop()) Assets.resolver.rootPath = desktopAssetRoot(location.href);
  // R-UI-05: the language — `?lang=` (kept in the settings), else the stored one, else Russian.
  const settingsKey = "cl.settings";
  let stored: Settings = {};
  try {
    stored = parseSettings(appStorage().getItem(settingsKey));
  } catch {
    stored = {};
  }
  const lang = pickLang(stored, location.search);
  if (PARAMS.has("lang") && stored.lang !== lang) {
    storeSetting(settingsKey, { lang });
    stored = { ...stored, lang };
  }
  document.documentElement.lang = lang;
  const loading = LOADING[lang];
  stage(loading.data);
  const [rules, terrain, units, tech, spritesText, ruText, aiText, flagsText, langText] = await Promise.all([
    text(`${ROOT}data/rules.json`),
    text(`${ROOT}data/terrain.json`),
    text(`${ROOT}data/units.json`),
    text(`${ROOT}data/tech.json`),
    text(`${ROOT}data/sprites.json`),
    text(`${ROOT}data/locale/ru.json`),
    text(`${ROOT}data/ai.json`),
    text(`${ROOT}data/flags.json`),
    lang === "ru" ? Promise.resolve(undefined) : optionalText(`${ROOT}data/locale/${lang}.json`),
  ]);
  const sprites = JSON.parse(spritesText) as SpritesFile;
  // R-UI-03: named flags, referenced by id from scenario.json.
  const flagBook = JSON.parse(flagsText) as FlagBook;
  // R-UI-03: miniatures by default (sprites.json), medallions with ?units=medallion or the U key.
  // The settings (gear button) remember the choice per browser.
  const storedStyle = stored.units;
  const unitParam = PARAMS.get("units") ?? storedStyle;
  const unitStyle: UnitStyle = parseUnitStyle(unitParam) ?? sprites.default_style ?? "medallion";
  const miniManifest = sprites.styles?.miniature?.manifest;
  const minis: MiniIndex = miniManifest
    ? miniIndex(JSON.parse((await optionalText(`${ROOT}assets/${miniManifest}`)) ?? "[]") as { id: string; side: string; anchor: [number, number] }[])
    : new Map();
  // R-UI-05: the interface strings — the chosen language over Russian (a missing key falls back to `ru`).
  let locale = mergeLocale(JSON.parse(ruText) as Record<string, string>, langText ? (JSON.parse(langText) as Record<string, string>) : null);
  // GDD section 16: the difficulty levels (rules.json `difficulty`).
  setDecimalMark(locale["ui.decimal"]);
  const difficultyRules = (JSON.parse(rules) as { difficulty: DifficultyRules }).difficulty;
  // The rules core (WASM), made once: the menu needs it only to check a package.
  let coreMade: Core | null = null;
  const wasmCore = async () => {
    if (!coreMade) {
      await init();
      coreMade = new Core(rules, terrain, units, tech);
    }
    return coreMade;
  };
  // The main menu (no scenario in the URL, or `?menu=1`): the title screens, no game.
  if (MENU) {
    panel.style.display = "none";
    const suddenDeath = (JSON.parse(rules) as { national_morale: { sudden_death_pct: number } }).national_morale.sudden_death_pct;
    const [cards, academy] = await Promise.all([loadCards(FIRST_SCENARIO, locale, suddenDeath, flagBook, lang), loadAcademy()]);
    const preview = (style: UnitStyle) => {
      // A tank of the first nation in sprites.json, as in the first scenario's year.
      const first = cards[0];
      if (style === "app6") return app6TokenHtml("tank", 84, parseColor(first?.sideColors?.[0]) ?? 0x9fb3bf, first?.sideFlags?.[0] ?? null, "10");
      const nation = Object.values(sprites.sprite_sides)[0]?.nations[0];
      const base = pickSprite(sprites, "tank", nation, {}, first?.startDate ? Number(first.startDate.slice(0, 4)) : undefined);
      const ref = base ? styledSprite(base, style, sprites, minis) : null;
      return ref ? `<img src="${ref.url}" alt="">` : "";
    };
    await runMainMenu({
      locale,
      cards,
      difficulty: difficultyRules,
      options: optionsFrom(stored, unitStyle, stored.aiSpeed ?? "x1", lang),
      saveOptions: (o) => storeSetting(settingsKey, settingsOf(o)),
      stylePreview: preview,
      start: PARAMS.get("tab") === "academy" ? "academy" : "menu",
      academy,
      // Stage 6: «Пользовательские» — packages checked by the same code as `sim package verify`.
      user: {
        store: userStore,
        open: async (archive) => openScenario(fetchIO, packageCore(await wasmCore()), ROOT, archive),
        suddenDeath,
        flagBook,
      },
    });
  }
  // Stage 6: where the editor's files live — the dev server, the desktop app's working scenarios, or none (the web build).
  const backend = EDIT || PLAYTEST ? await editorBackend({ rules, terrain, units, tech, ai: aiText }) : null;
  const folder = import.meta.env.DEV && ["naval", "fortify", "terrain", "fog", "fog_air"].includes(SCENARIO) ? "fixtures" : "scenarios";
  const base = `${ROOT}data/${folder}/${SCENARIO}`;
  // Stage 6: a user scenario's files come from its stored package (checked again: this build's tables may differ).
  let files: ScenarioFolder;
  /** Designer 2026-12-13: the package's own picture (`card.webp`) — its card in the menu and its briefing window. */
  let packageCard: string | null = null;
  if (SCENARIO.startsWith(USER_PREFIX)) {
    const archive = USER_ID ? await (await userStore()).archive(USER_ID).catch(() => null) : null;
    if (!archive) return scenarioMissing(locale, USER_ID ?? SCENARIO);
    const opened = await openScenario(fetchIO, packageCore(await wasmCore()), ROOT, archive);
    if (!opened.ok) return scenarioMissing(locale, USER_ID ?? SCENARIO, opened.error);
    files = memoryFolder(opened.files);
    if (opened.files.has(CARD_FILE)) packageCard = files.url(CARD_FILE);
  } else if (backend?.kind === "desktop") {
    // Desktop: the editor and its play test work on the author's working scenarios only (built-in ones — as copies).
    const ids = await backend.list().catch(() => [] as string[]);
    if (!PARAMS.has("scenario") || !ids.includes(SCENARIO)) {
      if (PLAYTEST) return scenarioMissing(locale, SCENARIO);
      return editorHome({
        backend,
        locale,
        missing: PARAMS.has("scenario") ? SCENARIO : null,
        open: (id) => location.assign(pageUrl({ mode: "edit", scenario: id })),
        importPackage: async (file) => {
          const r = await openScenario(fetchIO, packageCore(await wasmCore()), ROOT, new Uint8Array(await file.arrayBuffer()));
          if (!r.ok) return { error: (locale["editor.package.refused"] ?? "{error}").replace("{error}", r.error) };
          if ((await backend.install(r.id, r.files, false)) === "exists") {
            if (!confirm((locale["editor.package.replace"] ?? "{id}").replace("{id}", r.id))) return { error: locale["editor.package.cancelled"] ?? "" };
            await backend.install(r.id, r.files, true);
          }
          return { id: r.id };
        },
        toMenu: () => location.assign(pageUrl({ menu: "1" })),
      });
    }
    files = await backend.folder(SCENARIO);
  } else files = urlFolder(base, optionalText);
  // R-ACAD-01: a lesson is a playable academy lesson (data/academy.json) — its steps go to the core's tracker.
  const academyCatalog = await loadAcademy();
  // A play test is a plain game, never a lesson.
  const academyCard = PLAYTEST ? null : (academyCatalog?.lessons.find((c) => c.id === SCENARIO && c.status === "available") ?? null);
  const isLesson = !!academyCard;
  const [scenarioRead, mapRead, eventsFile, lessonText] = await Promise.all([
    files.text("scenario.json").catch(() => undefined),
    files.text("map.json").catch(() => undefined),
    files.text("events.json"),
    isLesson ? files.text("tutorial.json") : Promise.resolve(undefined),
  ]);
  // A save or link of a scenario this build does not have: say so instead of a bare 404.
  if (!scenarioRead || !mapRead) return scenarioMissing(locale, SCENARIO);
  const scenarioFile = scenarioRead;
  const mapFile = mapRead;
  // R-UI-01: a play test runs on the editor's unsaved documents (sessionStorage), else on the files.
  const tested = PLAYTEST ? playtestDocs(sessionStore, SCENARIO, { scenario: scenarioFile, map: mapFile }) : null;
  // Stage 6 step 6: the editor changes the scenario's own texts as they are on disk, over the common ones.
  const commonLocale = locale;
  const ownTexts = EDIT ? await editorTexts(files) : undefined;
  // Designer 2026-12-07: the scenario's own texts (its locale/) over the common ones; a key in both is an error.
  // A play test reads the editor's unsaved texts.
  const ownFetch = (url: string) => {
    const l = /locale\/(ru|en)\.json$/.exec(url)?.[1] as "ru" | "en" | undefined;
    return tested?.texts && l ? Promise.resolve(JSON.stringify(tested.texts[l])) : files.text(url.replace(/^\//, ""));
  };
  locale = withScenarioTexts(locale, await loadScenarioTexts("", lang, ownFetch), SCENARIO);
  const scenario = tested?.scenario ?? scenarioFile;
  const map = tested?.map ?? mapFile;
  // Stage 6 step 3: the editor's unsaved events and briefing too.
  const events = tested?.events ?? eventsFile;
  const lessonMeta = lessonText ? (JSON.parse(lessonText) as LessonMeta) : null;
  // A lesson has a briefing only when it shows its windows.
  const briefingFile = !lessonMeta || lessonMeta.windows ? await files.text("briefing.json") : undefined;
  const briefingText = tested?.briefing ?? briefingFile;
  // R-UI-07: briefing, event windows and reference keys (texts are locale keys).
  const briefing = briefingText ? (JSON.parse(briefingText) as BriefingFile) : null;
  const eventWindows = new Map<string, EventWindow>(
    events
      ? (JSON.parse(events) as { events: { id: string; important?: boolean; window?: EventWindow }[] }).events
          .filter((e) => e.important && e.window)
          .map((e) => [e.id, e.window!] as const)
      : [],
  );
  const scenarioSides = (JSON.parse(scenario) as { sides: { id: number; key: string; color?: string }[] }).sides;
  const sideKeys = scenarioSides.reduce<string[]>((acc, s) => {
    acc[s.id] = s.key;
    return acc;
  }, []);
  const colors = sideColors(scenarioSides);
  // R-UI-03: default facing of each side's models, towards the enemy.
  const sideFacing = scenarioSides.reduce<Facing[]>((acc, s) => {
    acc[s.id] = (s as { facing?: string }).facing === "right" ? "right" : "left";
    return acc;
  }, []);
  const scenarioMeta = JSON.parse(scenario) as { start_date?: string; difficulty_overrides?: DifficultyOverrides };

  stage(loading.core);
  const core = await wasmCore();
  const terrainData = JSON.parse(terrain) as {
    road_ap: number;
    track_ap: number;
    terrain: { id: string; ap: number; defense_mult: number; max_entrench: number }[];
  };
  const view = JSON.parse(core.scenarioView(scenario, map, events, !EDIT)) as ScenarioView;

  const app = new Application();
  // Transparent: the page's dark cloth with a vignette shows around the map (index.html).
  await app.init({ resizeTo: window, backgroundAlpha: 0, antialias: true });
  document.getElementById("app")!.appendChild(app.canvas);

  stage(loading.textures);
  // Decode on the main thread: worker decoding stalls in some WebViews (and headless Chrome).
  Assets.setPreferences({ preferWorkers: false });
  const load = (url: string) =>
    Assets.load<Texture>(textureAsset(url)).catch((e: unknown) => {
      console.error(`[client] texture ${url}:`, e);
      return null;
    });
  const terrainTex = new Map<string, Texture>();
  await Promise.all(
    Object.keys(sprites.terrain).map(async (t) => {
      const url = terrainTextureUrl(sprites, t);
      const tex = url ? await load(url) : null;
      if (tex) terrainTex.set(t, tex);
    }),
  );
  const object = async (role: string) => {
    const id = sprites.map_objects[role];
    return id ? ((await load(`${ROOT}assets/objects/${id}.png`)) ?? undefined) : undefined;
  };

  // R-UI-02: map object pictures (scenario.json `map_objects`), by asset id.
  const objectTextures = new Map<string, Texture>();
  for (const id of new Set((view.map_objects ?? []).map((o) => o.sprite))) {
    const t = await load(`${ROOT}assets/objects/${id}.png`);
    if (t) objectTextures.set(id, t);
  }
  const bridge = await object("bridge");
  const bridgeDestroyed = await object("bridge_destroyed");
  // Relief shading only for generated maps (map.json geo.hillshade).
  const geo = (JSON.parse(map) as { geo?: { hillshade?: string; biome?: string } }).geo;
  const hasShade = !!geo?.hillshade;
  const shadeMeta = hasShade ? await files.text("hillshade.json") : undefined;
  const meta = shadeMeta ? (JSON.parse(shadeMeta) as HillshadeMeta) : null;
  const shadeTex = meta ? await load(files.url(meta.png)) : null;

  // Painted map from mapgen bake (play only: the editor shows edits live).
  // An edited map in a play test is drawn live: the baked picture shows the files.
  const tilesText = !EDIT && BAKED && !tested?.edited ? await files.text("tiles.json") : undefined;
  const tilesMeta = tilesText ? (JSON.parse(tilesText) as TilesMeta) : null;
  const tileUrl = (path: string) => files.url(path);
  const baked = tilesMeta ? new BakedMap(tilesMeta, tileUrl, HEX_SIZE) : null;

  /** Map layer from a core view; relief shading over the textures, under the grid. */
  const buildMap = (v: ScenarioView) => {
    // In play, bridges are a live layer of Play (their state changes).
    const layer = drawMap(v, { terrain: terrainTex, bridge, bridgeDestroyed }, HEX_SIZE, app.renderer, !!baked, EDIT);
    if (baked) {
      // Clipped to the hexes: the map is where the rules are.
      const clip = new Graphics();
      for (const h of v.hexes) clip.poly(hexCorners(hexCenter(h, HEX_SIZE), HEX_SIZE).flatMap((p) => [p.x, p.y])).fill(0xffffff);
      layer.addChildAt(baked.container, 0);
      layer.addChild(clip);
      baked.container.mask = clip;
    } else if (meta && shadeTex) {
      const shade = new Sprite(shadeTex);
      const p = hillshadePlacement(meta, HEX_SIZE);
      shade.position.set(p.x, p.y);
      shade.scale.set(p.scale);
      shade.blendMode = "multiply";
      shade.alpha = HILLSHADE_ALPHA;
      layer.addChildAt(shade, 1);
    }
    return layer;
  };

  const world = new Container();
  world.addChild(buildMap(view));
  app.stage.addChild(world);

  const xs = view.hexes.map((h) => hexCenter(h, HEX_SIZE));
  const cx = (Math.min(...xs.map((p) => p.x)) + Math.max(...xs.map((p) => p.x))) / 2;
  const cy = (Math.min(...xs.map((p) => p.y)) + Math.max(...xs.map((p) => p.y))) / 2;
  const scale = 0.6;
  const camera = new Camera(world, app.canvas, { scale, x: window.innerWidth / 2 - cx * scale, y: window.innerHeight / 2 - cy * scale });
  if (baked && tilesMeta) {
    stage(loading.map);
    // R-UI-02: the one-tile overview first; the visible tiles of the view's level follow
    // the camera (the game's start view below — setBounds + start — is the first request).
    await baked.ready();
    camera.onChange = (v) => baked.view(v);
  }
  // R-UI-04 minimap: the map's hexes, and the coarsest baked level (one tile) as its picture.
  const minX = Math.min(...xs.map((p) => p.x)) - HEX_SIZE;
  const minY = Math.min(...xs.map((p) => p.y)) - HEX_SIZE;
  const mapRect = { x: minX, y: minY, w: Math.max(...xs.map((p) => p.x)) + HEX_SIZE - minX, h: Math.max(...xs.map((p) => p.y)) + HEX_SIZE - minY };
  const top = tilesMeta?.levels[tilesMeta.levels.length - 1];
  const overview =
    tilesMeta && top && top.cols === 1 && top.rows === 1
      ? {
          url: files.url(`tiles/${top.z}/0_0.${tilesMeta.format}`),
          rect: {
            x: (tilesMeta.top_left_from_hex00_km[0] * HEX_SIZE) / tilesMeta.hex_radius_km,
            y: (tilesMeta.top_left_from_hex00_km[1] * HEX_SIZE) / tilesMeta.hex_radius_km,
            w: tilesMeta.width_px * worldPerBakePx(tilesMeta, HEX_SIZE),
            h: tilesMeta.height_px * worldPerBakePx(tilesMeta, HEX_SIZE),
          },
        }
      : null;

  let devGame: Game | null = null;
  let devPlay: Play | null = null;
  if (EDIT) {
    // Units drawn from the scenario document, sprites by tier as in play.
    const unitTextures = new Map<string, Texture | null>();
    const render = async (v: ScenarioView) => {
      world.removeChildren().forEach((c) => c.destroy({ children: true }));
      world.addChild(buildMap(v));
      // The editor works hex by hex: grid always shown.
      setGridActive(world, true);
      const owners = new Map<string, number>();
      for (const h of v.hexes) if (h.owner !== null) owners.set(`${h.col},${h.row}`, h.owner);
      const control = new Graphics();
      drawControl(control, HEX_SIZE, owners, colors, v.neutral);
      world.addChild(control);
      const tex = new Map<number, Texture | null>();
      const tokens: Token[] = [];
      for (const u of v.units) {
        const base = pickSprite(sprites, u.class, u.nation, v.sides.find((x) => x.id === u.side)?.tech ?? {}, scenarioMeta.start_date ? Number(scenarioMeta.start_date.slice(0, 4)) : undefined, u.model);
        const ref = base ? styledSprite(base, unitStyle, sprites, minis) : null;
        if (ref && ref.style !== "app6" && !unitTextures.has(ref.url)) unitTextures.set(ref.url, await load(ref.url));
        tex.set(u.index, ref && ref.style !== "app6" ? (unitTextures.get(ref.url) ?? null) : null);
        tokens.push({ key: u.index, side: u.side, col: u.col, row: u.row, label: u.hq_rating !== null ? `★${u.hq_rating}` : String(u.strength), stars: expStars(u.exp), dim: false, style: ref?.style ?? "app6", cls: u.class, anchor: ref?.anchor ?? [0.5, 0.5], facing: sideFacing[u.side] ?? "left" });
      }
      world.addChild(
        drawUnits(
          tokens,
          tex,
          HEX_SIZE,
          colors,
          scenarioSides.reduce<ReturnType<typeof parseFlag>[]>((acc, x) => {
            acc[x.id] = parseFlag((x as { flag?: unknown }).flag, flagBook);
            return acc;
          }, []),
        ),
      );
    };
    const unitClasses = (JSON.parse(units) as { units: { id: string; target_class: string }[] }).units;
    const editor = new Editor(
      {
        render,
        world,
        camera,
        hexSize: HEX_SIZE,
        view: (scn, m, ev) => JSON.parse(core.scenarioView(scn, m, ev)) as ScenarioView,
        // Scenario package (designer 2026-12-05): export / import need the backend's files (dev server or desktop app).
        packages: backend ? packageCore(core) : undefined,
        ...(backend ? { backend } : {}),
        // Desktop: «Установить в «Пользовательские»» (the desktop «Внести в меню»).
        ...(backend?.kind === "desktop" ? { userStore } : {}),
      },
      {
        map: JSON.parse(map) as MapDoc,
        scn: JSON.parse(scenario) as ScenarioDoc,
        ...(events !== undefined ? { events: JSON.parse(events) as unknown } : {}),
        ...(briefingText !== undefined ? { briefing: JSON.parse(briefingText) as Record<string, unknown> } : {}),
        ...(ownTexts ? { texts: ownTexts } : {}),
      },
      SCENARIO,
      commonLocale,
      {
        terrains: terrainData.terrain,
        placeClasses: unitClasses.filter((u) => u.target_class === "soft" || u.target_class === "hard").map((u) => u.id),
        allClasses: unitClasses.map((u) => u.id),
        session: sessionStore,
        flagBook,
        suddenDeathPct: (JSON.parse(rules) as { national_morale?: { sudden_death_pct?: number } }).national_morale?.sudden_death_pct,
        lang: lang === "en" ? "en" : "ru",
        ...(await editorChecks()),
      },
    );
    await editor.refresh();
  } else {
    // Scenario validation stays visible only when something is wrong.
    if (view.issues.length) {
      panel.innerHTML = `<p class="bad">${locale["ui.validation.problems"] ?? "Problems"}: ${view.issues.length}</p><ul>${view.issues.map((i) => `<li>${JSON.stringify(i)}</li>`).join("")}</ul>`;
    } else {
      panel.style.display = "none";
    }
    stage(loading.turn);
    // R-UI-05 / stage 3: a saved command log is replayed (deterministic core).
    // R-ACAD-05: an academy lesson keeps its game apart from the campaign saves.
    // R-UI-01: a play test keeps its own autosave, apart from the campaign's; a new one starts afresh.
    const saveKey = PLAYTEST ? playtestSaveKey(SCENARIO) : academyCard ? `${ACADEMY_SAVE_PREFIX}${SCENARIO}` : `cl.save.${SCENARIO}`;
    let saved: string | null = null;
    try {
      if (PLAYTEST && PARAMS.has("vs")) appStorage().removeItem(saveKey);
      // A lesson starts afresh unless it resumes on «Продолжить» (`resume=1`, R-ACAD-05).
      saved = lessonMeta && PARAMS.get("resume") !== "1" ? null : appStorage().getItem(saveKey);
    } catch {
      saved = null;
    }
    let game: Game | null = null;
    let savedFacing = new Map<number, Facing>();
    let resumedSave: typeof save = null;
    let aiSide: number | null | undefined;
    let aiSeed: number | null = null;
    /** GDD section 16: the difficulty (level and the core's new-game options). */
    let difficulty: SaveDifficulty = NO_DIFFICULTY;
    /** R-ECO-01: a resumed save from before the levels keeps its income bonus. */
    let oldAiBonus = 0;
    const save = saved ? decodeSave(saved) : null;
    // «Загрузить игру» (`resume=1`) continues without asking.
    const resume = PARAMS.get("resume") === "1";
    if (save && save.commands.length) {
      try {
        const resumed = Game.replay(core, scenario, map, events, JSON.stringify(save.commands), savedOptions(save));
        if (save.ai !== null) resumed.setObserver(scenarioSides.find((side) => side.id !== save.ai)?.id);
        const st = JSON.parse(resumed.state()) as { turn: number; active_side: number; outcome: unknown };
        const side = locale[`side.${sideKeys[st.active_side] ?? ""}`] ?? String(st.active_side);
        if (!st.outcome && (resume || (await askContinue(locale, st.turn, side)))) {
          game = resumed;
          resumedSave = save;
          savedFacing = save.facing;
          aiSide = save.ai;
          aiSeed = save.aiSeed;
          difficulty = save.difficulty;
          oldAiBonus = save.aiBonus;
        }
      } catch (e) {
        console.warn("[client] save does not replay:", e);
        panel.style.display = "block";
        panel.textContent = locale["ui.saved_broken"] ?? "save ignored";
      }
    }
    const newGame = game === null;
    const suddenDeathPct = (JSON.parse(rules) as { national_morale: { sudden_death_pct: number } }).national_morale.sudden_death_pct;
    /** The main menu (a lesson's «Выйти» opens the academy). */
    const toMainMenu = (tab?: "academy") => {
      location.assign(pageUrl(tab ? { menu: "1", tab } : { menu: "1" }));
      return new Promise<void>(() => undefined);
    };
    /** Another scenario or lesson by URL (a lesson needs no mode; a scenario asks it in the menu). */
    const goTo = (id: string) => location.assign(pageUrl({ scenario: id }));
    // R-ACAD-02: in a lesson the computer plays the other side (passive or scripted, by the core).
    if (lessonMeta) aiSide = sideKeys.length === 2 ? 1 - lessonMeta.player : null;
    if (aiSide === undefined) {
      // A new game: `?vs=hotseat|<side key>` (the menu's choice, or tests), else the main menu.
      const vs = PARAMS.get("vs");
      if (vs === "hotseat" || (!vs && folder === "fixtures")) aiSide = null;
      else if (vs && sideKeys.includes(vs) && sideKeys.length === 2) {
        aiSide = 1 - sideKeys.indexOf(vs);
        // GDD section 16: `&difficulty=<level>`; an old link's `&bonus=N` → the level with the nearest MPP bonus.
        const level = difficultyLevel(difficultyRules, PARAMS.get("difficulty") ?? levelForOldBonus(difficultyRules, PARAMS.get("bonus")));
        const effective = difficultyForSide(level, scenarioMeta.difficulty_overrides, aiSide);
        difficulty = { level: level.id, options: difficultyOptions(aiSide, effective) ?? null };
      } else await toMainMenu();
    }
    // The choice is consumed: a reload resumes the autosave.
    if (PARAMS.has("vs") || PARAMS.has("bonus") || PARAMS.has("difficulty") || resume) history.replaceState(null, "", pageUrl({ scenario: SCENARIO, ...(PLAYTEST ? { playtest: "1" } : {}), ...(AI_PLAYER === "v1" ? { ai: "v1" } : {}) }));
    aiSide ??= null;
    if (newGame && !lessonMeta && stored.fog === true) {
      difficulty = { ...difficulty, options: JSON.stringify({ ...JSON.parse(difficulty.options ?? "{}"), fog: true }) };
    }
    game ??= new Game(core, scenario, map, events, difficulty.options ?? undefined);
    // Stage 6 step 5 (dev): «Проверить в игре» from an event — phases are ended up to the one
    // before the event's turn and phase, so the next «Конец фазы» fires it.
    const target = PLAYTEST && import.meta.env.DEV && newGame ? playtestTarget(PARAMS) : null;
    if (target) {
      const order = scenarioSides.map((s) => s.id);
      const now = () => JSON.parse(game!.state()) as { turn: number; active_side: number; outcome: unknown };
      for (let n = phasesBefore(now(), order, target); n > 0 && !now().outcome; n--) game.endPhase();
    }
    if (aiSide !== null) game.setObserver(scenarioSides.find((side) => side.id !== aiSide)?.id);
    // A new game draws the AI's seed; a resumed one keeps it (R-AI-01).
    // R-TUT-04: a lesson plays on its fixed seed — the AI too (the seed of scenario.json).
    if (aiSeed === null) aiSeed = lessonMeta ? ((JSON.parse(scenario) as { seed: number }).seed >>> 0) : crypto.getRandomValues(new Uint32Array(1))[0]!;
    // R-MODE-02 (GDD rev 264): the level's decisiveness (`ai_nm_weight`) for the AI's side.
    game.setAi(aiParamsFor(aiText, aiSide !== null && difficulty.level ? difficultyLevel(difficultyRules, difficulty.level) : null), scenario, aiSeed, lessonMeta ? "v1" : AI_PLAYER);
    if (lessonText) game.setTutorial(lessonText);
    // R-ACAD-02, R-ACAD-05: an academy lesson — the player's hint mode; a resumed game goes on from its step.
    let academyProgress = academyCard ? loadProgress(appStorage) : null;
    if (academyCard && academyProgress) {
      game.tutorialMode(lessonMode(academyCard, academyProgress));
      const at = academyProgress.lessons[SCENARIO];
      if (!newGame && at?.open) game.tutorialResume(at.step);
      else {
        academyProgress = startLesson(academyProgress, SCENARIO);
        saveAcademy(appStorage, academyProgress);
      }
    }
    devGame = game;
    const facts = JSON.parse(scenario) as ScenarioFacts;
    const sideLabel = (id: number) => locale[`side.${sideKeys[id] ?? ""}`] ?? String(id);
    const objectiveName = (hex: [number, number]) => locale[`place.${TEXT_ID}.${hex[0]}_${hex[1]}`] ?? `[${hex[0]}, ${hex[1]}]`;
    const suddenDeath = suddenDeathPct;
    const showBriefing = briefing
      ? () =>
          showStory({
            ...briefingWindow(briefing, facts, locale, {
              sideName: sideLabel,
              objectiveName,
              suddenDeath,
              role: aiSide === null || aiSide === undefined ? undefined : sideKeys[1 - aiSide],
            }),
            ...(packageCard ? { image: packageCard } : {}),
          })
      : undefined;
    // A lesson shows the briefing and event windows only when it asks for them.
    const stories = PARAMS.get("story") !== "0" && (!lessonMeta || !!lessonMeta.windows);
    // Stage 4b: nations (scenario.json `nations`, map `nations`), the decisions' effects and
    // the nations' exits from the war (events.json) for the «Отчёт о целях войны».
    const nationList = (JSON.parse(scenario) as { nations?: { id: string; side: number }[] }).nations ?? [];
    const eventsFile = events ? (JSON.parse(events) as EventsFile & { decisions?: { id: string; effects?: Effect[] }[] }) : null;
    const exitNames = { nation: (id: string) => locale[`nation.${id}`] ?? id, side: sideLabel, place: objectiveName };
    const exitsHtml = nationExitsHtml(nationExits(eventsFile, nationList, locale, exitNames), locale, exitNames, (t) =>
      turnDate(scenarioMeta.start_date, (JSON.parse(game!.turnTime(t)) as TurnTime).day, locale),
    );
    // A new game opens with the «Отчёт о целях войны» of the player's side (hotseat: the side
    // moving first); the full briefing (R-UI-07) is in the menu. Lessons show neither.
    const aimsSide = aiSide === null ? 0 : 1 - aiSide;
    const roleKey = briefing?.roles[sideKeys[aimsSide] ?? ""];
    const showAims =
      !lessonMeta && (roleKey || exitsHtml)
        ? () => {
            const flag = parseFlag((scenarioSides.find((x) => x.id === aimsSide) as { flag?: unknown } | undefined)?.flag, flagBook);
            return showWarAims(warAimsHtml(sideLabel(aimsSide), flagBadge(flag, scenarioSides.find((x) => x.id === aimsSide)?.color, 56), roleKey ?? "", locale, exitsHtml));
          }
        : undefined;
    const play = new Play(game, world, camera, sprites, locale, sideKeys, colors, HEX_SIZE, { terrain: terrainTex, bridge, bridgeDestroyed }, {
      rules: JSON.parse(rules) as Rules,
      maxEntrench: new Map(
        (JSON.parse(terrain) as { terrain: { id: string; max_entrench: number }[] }).terrain.map((t) => [t.id, t.max_entrench] as const),
      ),
      startDate: scenarioMeta.start_date,
      suddenDeathPct,
      style: unitStyle,
      minis,
      saveKey,
      settingsKey,
      settings: stored,
      lang,
      newGame: () => toMainMenu(),
      difficulty,
      oldAiBonus,
      aiSpeed: stored.aiSpeed ?? "x1",
      sideFacing,
      savedFacing,
      savedReplay: resumedSave?.replay ?? null,
      legacyReplayMidPhase: !!resumedSave && !resumedSave.replay &&
        (resumedSave.commands.at(-1) as { type?: string } | undefined)?.type !== "end_phase",
      replayStart: (commands) => Game.replay(core, scenario, map, events, commands, resumedSave ? savedOptions(resumedSave) : difficulty.options ?? undefined),
      aiSide,
      aiSeed,
      hexes: new Map(view.hexes.map((h) => [`${h.col},${h.row}`, h] as const)),
      roadHexes: new Set(view.roads.flatMap((e) => [e.a.join(","), e.b.join(",")])),
      trackHexes: new Set(view.tracks.flatMap((e) => [e.a.join(","), e.b.join(",")])),
      canals: view.canals,
      rivers: view.rivers,
      rails: view.rails,
      terrain: new Map(terrainData.terrain.map((t) => [t.id, t] as const)),
      roadAp: terrainData.road_ap,
      trackAp: terrainData.track_ap,
      terrainTexture: (t: string) => terrainTextureUrl(sprites, t),
      minimap: { world: mapRect, image: overview },
      biome: biomeOf(geo),
      places: scenarioPlaces(scenario, locale, TEXT_ID),
      mapObjects: view.map_objects ?? [],
      objectTextures,
      hexPicture: tilesMeta ? (col: number, row: number) => hexPictureCss(tilesMeta, tileUrl, HEX_SIZE, hexCenter(offsetToAxial({ col, row }), HEX_SIZE)) : undefined,
      labels: (JSON.parse(map) as { labels?: MapLabel[] }).labels ?? [],
      tutorial:
        lessonMeta && academyCard && academyCatalog
          ? {
              id: SCENARIO,
              meta: lessonMeta,
              open: goTo,
              academy: {
                card: academyCard,
                catalog: academyCatalog,
                objectives: ((JSON.parse(lessonText ?? "{}") as { objectives?: { id: string; text: string }[] }).objectives ?? []).map((o) => ({ id: o.id, text: o.text })),
                step: (index) => saveAcademy(appStorage, stepReached(loadProgress(appStorage), SCENARIO, index)),
                finish: (result) => saveAcademy(appStorage, finishLesson(loadProgress(appStorage), SCENARIO, result, academyCard.mechanics)),
                restart: () => {
                  try {
                    appStorage().removeItem(saveKey);
                  } catch {
                    // no storage: nothing to forget
                  }
                  location.assign(pageUrl({ scenario: SCENARIO }));
                },
                toCatalog: () => void toMainMenu("academy"),
              },
            }
          : undefined,
      flags: scenarioSides.reduce<ReturnType<typeof parseFlag>[]>((acc, s) => {
        acc[s.id] = parseFlag((s as { flag?: unknown }).flag, flagBook);
        return acc;
      }, []),
      classAp: new Map((JSON.parse(units) as { units: { id: string; ap?: number }[] }).units.filter((u) => u.ap !== undefined).map((u) => [u.id, u.ap!] as const)),
      history: {
        briefing: showBriefing,
        events: eventWindows,
        classInfo: new Map(
          (JSON.parse(units) as { units: { id: string; info?: string }[] }).units.filter((u) => u.info).map((u) => [u.id, u.info!] as const),
        ),
        modelInfo: (sprites as { model_info?: Record<string, string> }).model_info ?? {},
        windows: stories ? (stored.eventWindows ?? "once") : "notices",
      },
      nations: nationList.length
        ? {
            hexes: new Map((view.nation_hexes ?? []).map(([[c, r], n]) => [`${c},${r}`, n] as const)),
            sides: new Map(nationList.map((n) => [n.id, n.side] as const)),
          }
        : undefined,
      decisionEffects: new Map((eventsFile?.decisions ?? []).map((d) => [d.id, d.effects ?? []] as const)),
      warAims: showAims,
    });
    devPlay = play;
    if (PLAYTEST) playtestBar(locale);
    const onCamera = camera.onChange;
    camera.onChange = (v) => {
      onCamera?.(v);
      play.onCamera();
    };
    await play.refresh();
    // Pan limits: the area the HUD leaves free — the map lies under the panels, and a hex at its edge can still be brought out from under them.
    const insets = () => {
      const r = (sel: string) => document.querySelector(sel)?.getBoundingClientRect();
      const tabs = r(".tb-tabs");
      const tools = r(".tb-tools");
      const row = r("#hud-row");
      return {
        top: Math.ceil(Math.max(tabs?.bottom ?? 0, r(".tb-left")?.bottom ?? 0)) + 4,
        right: tools ? Math.ceil(window.innerWidth - tools.left) + 4 : 0,
        bottom: row ? Math.ceil(window.innerHeight - row.top) + 4 : 0,
        // The NM column at the left edge (as in SC) keeps its strip free too.
        left: Math.ceil(r(".tb-nmcol")?.right ?? 0),
      };
    };
    camera.setBounds(mapRect, insets());
    // R-UI-02 (designer, 2026-11-29): the map fills the window under the panels; the
    // game opens on the whole map in the free area, tokens at most nominal size.
    camera.start();
    window.addEventListener("resize", () => camera.setBounds(mapRect, insets()));
    if (!view.issues.length) panel.style.display = "none";
    if (newGame && stories && showAims) void showAims();
  }

  // Dev-only hook for end-to-end checks: hex → screen coordinates.
  if (import.meta.env.DEV) {
    (window as unknown as { __cl: unknown }).__cl = {
      game: devGame,
      replayState: () => devPlay?.replayState() ?? null,
      /** R-UI-02: the war map is open; the camera's view; the free area. */
      warMap: () => devPlay?.warOpen ?? false,
      view: () => camera.current,
      area: () => camera.area(),
      /** Brings a hex into the free area (the map starts zoomed in, so a hex may be off screen). */
      show: (col: number, row: number) => {
        const p = hexCenter(offsetToAxial({ col, row }), HEX_SIZE);
        camera.ensureVisible(p.x, p.y, 0.2);
      },
      screenOf: (col: number, row: number) => {
        const p = hexCenter(offsetToAxial({ col, row }), HEX_SIZE);
        const v = camera.current;
        return { x: v.x + p.x * v.scale, y: v.y + p.y * v.scale };
      },
    };
  }
}

/** R-UI-02: the scenario's named places for the map labels — cities, supply sources and
 * objectives; names from the locale (`place.<scenario>.<col>_<row>`). */
function scenarioPlaces(scenarioText: string, locale: Record<string, string>, id: string): MapPlace[] {
  type At = { hex: [number, number]; value?: number };
  const s = JSON.parse(scenarioText) as { cities?: At[]; sources?: At[]; objectives?: (At & { nm_value?: number; vp?: number })[] };
  const out = new Map<string, MapPlace>();
  const at = (h: [number, number]) => {
    const k = `${h[0]},${h[1]}`;
    let p = out.get(k);
    if (!p) {
      p = { hex: h, name: locale[`place.${id}.${h[0]}_${h[1]}`] ?? null, city: null, source: null, objective: null };
      out.set(k, p);
    }
    return p;
  };
  for (const c of s.cities ?? []) at(c.hex).city = c.value ?? null;
  for (const c of s.sources ?? []) at(c.hex).source = c.value ?? null;
  for (const o of s.objectives ?? []) at(o.hex).objective = { nm: o.nm_value ?? 0, vp: o.vp ?? 0 };
  return [...out.values()];
}

/** Stage 6 step 6: the scenario's own texts as on disk (both languages, or none when the folder has no locale/). */
async function editorTexts(files: ScenarioFolder): Promise<OwnTexts | undefined> {
  const [ru, en] = await Promise.all([files.text("locale/ru.json"), files.text("locale/en.json")]);
  return ru && en ? { ru: JSON.parse(ru) as Record<string, string>, en: JSON.parse(en) as Record<string, string> } : undefined;
}

/**
 * Stage 6 step 6: the editor's checks in WASM (crate ceasefire-package) —
 * real names by data/names_check.json and the card picture by
 * data/package.json, the same code as `sim check-data` and the package.
 */
async function editorChecks(): Promise<{ namesCheck?: NamesCheck; checkCard?: (bytes: Uint8Array) => void }> {
  const get = async (path: string) => {
    const r = await fetch(`${ROOT}data/${path}`).catch(() => null);
    return r?.ok ? r.text() : null;
  };
  const [names, pkg] = await Promise.all([get("names_check.json"), get("package.json")]);
  return {
    ...(names ? { namesCheck: (l: string, texts: string) => JSON.parse(forbiddenNames(names, l, texts)) as NameHit[] } : {}),
    ...(pkg ? { checkCard: (bytes: Uint8Array) => checkCard(bytes, pkg) } : {}),
  };
}

/**
 * Stage 6: the editor's backend of this build (editor/backend.ts) — the dev
 * server's endpoints, the desktop app's commands (working scenarios in its
 * data folder, the native threshold hint), or none in the web build.
 */
async function editorBackend(tables: HintTables): Promise<EditorBackend | null> {
  if (isDesktop()) {
    const { invoke } = await import("@tauri-apps/api/core");
    const bundle = (path: string) => fetch(`${ROOT}${path}`).catch(() => null);
    return tauriBackend({
      invoke: invoke as Invoke,
      bundleText: async (path) => {
        const r = await bundle(path);
        return r?.ok ? r.text() : undefined;
      },
      bundleBytes: async (path) => {
        const r = await bundle(path);
        return r?.ok ? new Uint8Array(await r.arrayBuffer()) : undefined;
      },
      tables: () => Promise.resolve(tables),
      installed: async (id) => (await (await userStore()).list()).some((m) => m.id === id),
    });
  }
  return import.meta.env.DEV ? devBackend((url, init) => fetch(url, init as RequestInit), ROOT, download) : null;
}

/** The package side of the WASM core (crates/package): export, open and check. */
function packageCore(core: Core): PackageCore {
  return {
    newFiles: () => new PackageFiles(),
    exportPackage: (id, revision, config, files, tables, loc) => core.exportPackage(id, revision, config, files as PackageFiles, tables as PackageFiles, loc),
    openPackage: (archive, config, tables, loc) => core.openPackage(archive, config, tables as PackageFiles, loc),
    reviewScenario: (id, files, loc, names, profiles, config) => core.reviewScenario(id, files as PackageFiles, loc, names, profiles, config),
  };
}

/**
 * Stage 6: the scenario of the URL (or of a save) is not here — a user
 * scenario deleted or installed in another browser, or one this build does
 * not have; `reason` — why an installed package no longer opens. A clear
 * message and the way back to the main menu instead of a bare error.
 */
function scenarioMissing(locale: Record<string, string>, id: string, reason?: string): void {
  const panel = document.getElementById("panel")!;
  const t = (k: string) => locale[k] ?? k;
  const user = id.startsWith(USER_PREFIX) ? id.slice(USER_PREFIX.length) : id;
  const line = reason ? fill(t("ui.user.broken"), { id: user }) : fill(t(userIdOf(SCENARIO) !== null ? "ui.user.missing" : "ui.scenario_missing"), { id: user });
  panel.innerHTML = `<p class="bad" id="scenario-missing"></p>${reason ? `<p class="us-detail" lang="en"></p>` : ""}<button type="button" id="user-missing">${t("ui.user.to_menu")}</button>`;
  panel.querySelector("#scenario-missing")!.textContent = line;
  if (reason) panel.querySelector(".us-detail")!.textContent = reason;
  panel.style.display = "block";
  document.getElementById("user-missing")!.onclick = () => location.assign(pageUrl({ menu: "1" }));
  console.warn(`[client] scenario ${SCENARIO} is not available${reason ? `: ${reason}` : ""}`);
}

/** R-UI-01: the play test's marker and the way back to the editor (its unsaved edits are kept). */
function playtestBar(locale: Record<string, string>) {
  const bar = document.createElement("div");
  bar.id = "playtest-bar";
  bar.className = "panel";
  bar.innerHTML = `<span>${locale["editor.playtest.marker"] ?? ""}</span> <button id="playtest-back">${locale["editor.playtest.back"] ?? ""}</button>`;
  document.body.appendChild(bar);
  document.getElementById("playtest-back")!.onclick = () => location.assign(pageUrl({ mode: "edit", scenario: SCENARIO }));
}

/** «Continue the saved game?» in the modal; resolves with the choice. */
function askContinue(locale: Record<string, string>, turn: number, side: string): Promise<boolean> {
  const modal = document.getElementById("modal")!;
  const box = modal.querySelector(".panel")!;
  box.innerHTML = `<p>${(locale["ui.saved_game"] ?? "").replace("{turn}", String(turn)).replace("{side}", side)}</p>
    <button id="resume">${locale["ui.continue"] ?? "Continue"}</button> <button id="fresh">${locale["ui.new_game"] ?? "New game"}</button>`;
  modal.style.display = "flex";
  return new Promise((resolve) => {
    const done = (v: boolean) => {
      modal.style.display = "none";
      resolve(v);
    };
    document.getElementById("resume")!.onclick = () => done(true);
    document.getElementById("fresh")!.onclick = () => done(false);
  });
}

main().catch((e: unknown) => {
  const panel = document.getElementById("panel")!;
  panel.style.display = "block";
  panel.textContent = String(e);
  console.error(e);
});
