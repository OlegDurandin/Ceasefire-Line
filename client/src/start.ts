// Title backdrop and the SC-style start screens over it: main menu →
// scenario dialog → «Выбор стороны» (single player), the lesson list
// («Обучение»), «Загрузить игру» and the options. The markup comes from
// ui/main-menu, ui/scenario-screen, ui/side-screen, ui/load-screen,
// ui/tutorial and ui/options-screen; this file loads the data, wires the
// buttons and keys and starts the game by URL (main.ts reads it).

import { victoryLines, type BriefingFile, type Locale, type ScenarioFacts } from "./history";
import { parseFlag, type FlagBook } from "./render/flag";
import { creditsHtml, logoHtml, mainMenuHtml, menuCornerHtml, menuItems, stepMenu, versionLine, type MenuItem } from "./ui/main-menu";
import { BUILD_COMMIT, BUILD_VERSION } from "./build-info";
import { scenarioScreenHtml, type ScenarioCard } from "./ui/scenario-screen";
import { sideScreenHtml, stepDifficulty, type DifficultyRules } from "./ui/side-screen";
import { listSaves, loadScreenHtml, SAVE_PREFIX } from "./ui/load-screen";
import { advancedHtml, optionsHtml, stepSpeed, stepStyle, toggle, type Options, type ResetState } from "./ui/options-screen";
import { passedLessons, resetLessons, tutorialScreenHtml, type LessonCard, type LessonMeta } from "./ui/tutorial";
import {
  ACADEMY_SAVE_PREFIX,
  academyScreenHtml,
  briefingHtml,
  continueTarget,
  lessonMode,
  loadProgress,
  resetAcademy,
  saveProgress,
  setHints,
  type AcademyCard,
  type AcademyCatalog,
  type HintSetting,
} from "./ui/academy";
import { LANGS, type Lang } from "./settings";
import type { UnitStyle } from "./sprites";
import { ROOT } from "./paths";

async function optionalText(url: string): Promise<string | null> {
  try {
    const r = await fetch(url);
    return r.ok ? await r.text() : null;
  } catch {
    return null;
  }
}

/** Cards of the scenarios in data/scenarios/index.json (a missing file → just `current`). */
export async function loadCards(current: string, ru: Locale, suddenDeath: number, flagBook: FlagBook = {}): Promise<ScenarioCard[]> {
  const index = await optionalText(`${ROOT}data/scenarios/index.json`);
  const ids = index ? ((JSON.parse(index) as { scenarios?: string[] }).scenarios ?? [current]) : [current];
  if (!ids.includes(current)) ids.unshift(current);
  const cards = await Promise.all(
    ids.map(async (id): Promise<ScenarioCard | null> => {
      const [sc, br, map] = await Promise.all([
        optionalText(`${ROOT}data/scenarios/${id}/scenario.json`),
        optionalText(`${ROOT}data/scenarios/${id}/briefing.json`),
        optionalText(`${ROOT}data/scenarios/${id}/map.json`),
      ]);
      if (!sc) return null;
      const s = JSON.parse(sc) as ScenarioFacts & { start_date?: string; hex_km?: number; sides: { id: number; key: string; flag?: unknown; color?: string }[] };
      const b = br ? (JSON.parse(br) as BriefingFile) : null;
      const sides = [...s.sides].sort((a, c) => a.id - c.id);
      const keys = sides.map((x) => x.key);
      const side = (n: number) => ru[`side.${keys[n] ?? ""}`] ?? String(n);
      const place = (h: [number, number]) => ru[`place.${id}.${h[0]}_${h[1]}`] ?? `[${h[0]}, ${h[1]}]`;
      // «Срединные земли»: maps made by `mapgen procgen` (R-UI-01).
      const fictional = map ? !!(JSON.parse(map) as { geo?: { procedural?: boolean } }).geo?.procedural : false;
      return {
        id,
        name: ru[`scenario.${id}.name`] ?? id,
        startDate: s.start_date ?? null,
        turns: s.last_turn ?? null,
        hexKm: s.hex_km ?? null,
        sideKeys: keys,
        image: b?.image ?? null,
        dates: b ? (ru[b.dates] ?? null) : null,
        question: b ? (ru[b.question] ?? null) : null,
        victory: victoryLines(s, ru, side, place, suddenDeath),
        fictional,
        sideFlags: sides.map((x) => parseFlag(x.flag, flagBook)),
        sideColors: sides.map((x) => x.color ?? "#8a8478"),
      };
    }),
  );
  return cards.filter((c): c is ScenarioCard => c !== null);
}

/** R-TUT-01: the lessons in data/scenarios/index.json → `tutorials` (none without the list). */
export async function loadLessons(ru: Locale): Promise<LessonCard[]> {
  const index = await optionalText(`${ROOT}data/scenarios/index.json`);
  const ids = index ? ((JSON.parse(index) as { tutorials?: string[] }).tutorials ?? []) : [];
  const lessons = await Promise.all(
    ids.map(async (id): Promise<LessonCard | null> => {
      const text = await optionalText(`${ROOT}data/scenarios/${id}/tutorial.json`);
      if (!text) return null;
      const l = JSON.parse(text) as LessonMeta;
      return { id, order: l.order, block: l.block, name: ru[l.name] ?? l.name, about: ru[l.about] ?? l.about };
    }),
  );
  return lessons.filter((l): l is LessonCard => l !== null).sort((a, b) => a.order - b.order);
}

/** R-TUT-06: data/academy.json (none: no academy in this build). */
export async function loadAcademy(): Promise<AcademyCatalog | null> {
  const text = await optionalText(`${ROOT}data/academy.json`);
  try {
    return text ? (JSON.parse(text) as AcademyCatalog) : null;
  } catch {
    return null;
  }
}

/** R-TUT-06: a card's picture — its illustration (assets/manifest.json id), else the lesson map's preview, else none. */
export function academyPicture(c: AcademyCard, manifest: { id: string; file: string }[]): string | null {
  const art = c.image ? manifest.find((a) => a.id === c.image) : undefined;
  if (art) return `${ROOT}assets/${art.file}`;
  return c.status === "available" && c.preview ? `${ROOT}data/scenarios/${c.id}/${c.preview}` : null;
}

/** R-TUT-07: the objective keys of a lesson (its tutorial.json), for the briefing. */
async function lessonObjectives(id: string): Promise<string[]> {
  const text = await optionalText(`${ROOT}data/scenarios/${id}/tutorial.json`);
  if (!text) return [];
  return ((JSON.parse(text) as { objectives?: { text: string }[] }).objectives ?? []).map((o) => o.text);
}

const imageUrl = (id: string) => `${ROOT}assets/briefing/${id}.webp`;
/** assets/manifest.json id of the title picture. */
const MENU_BACKGROUND = "menu_background";

/** A full-screen layer over the game (or over nothing, at the start). */
function layer(className: string): HTMLElement {
  const el = document.createElement("div");
  el.className = className;
  document.body.appendChild(el);
  return el;
}

/** URL of a page of the client with these parameters only (others dropped). */
export function pageUrl(params: Record<string, string>): string {
  const url = new URL(location.href);
  url.search = new URLSearchParams(params).toString();
  return url.toString();
}

/** R-TUT-10: an academy lesson has a game to resume. */
function hasAcademySave(id: string): boolean {
  try {
    return localStorage.getItem(`${ACADEMY_SAVE_PREFIX}${id}`) !== null;
  } catch {
    return false;
  }
}

/** Forget a scenario's autosave (a new game of it starts afresh). */
function clearSave(id: string) {
  try {
    localStorage.removeItem(`${SAVE_PREFIX}${id}`);
  } catch {
    // no storage: nothing to clear
  }
}

export interface MenuContext {
  /** The interface strings: the chosen language over Russian (R-UI-05). */
  locale: Locale;
  cards: ScenarioCard[];
  lessons: LessonCard[];
  /** GDD section 16: the difficulty levels (rules.json `difficulty`). */
  difficulty: DifficultyRules;
  /** Options shown on «Опции»; `saveOptions` keeps them. */
  options: Options;
  saveOptions: (o: Options) => void;
  stylePreview: (s: UnitStyle) => string;
  /** Open right on the lesson list (a lesson's «В меню») or the academy. */
  start: "menu" | "tutorial" | "academy";
  /** R-TUT-06: the academy catalog (null: none in this build). */
  academy: AcademyCatalog | null;
}

type Screen = "menu" | "scenarios" | "side" | "tutorial" | "load" | "credits" | "academy" | "briefing";

/** Main menu items of this build (no map editor outside the dev server). */
const ITEMS = menuItems(import.meta.env.DEV);

/**
 * The main menu and its dialogs on the title backdrop. Never resolves: every
 * way out loads another page (a game by URL, or the editor).
 */
export async function runMainMenu(ctx: MenuContext): Promise<never> {
  const { cards, lessons } = ctx;
  const ru = ctx.locale;
  /** The language the menu is shown in. */
  const lang = ctx.options.lang;
  const manifest = await optionalText(`${ROOT}assets/manifest.json`);
  const menuArt = manifest ? (JSON.parse(manifest) as { id: string; file: string }[]).find((a) => a.id === MENU_BACKGROUND) : undefined;
  // data/credits.json: the mandatory data notices, shown verbatim on «Титры».
  const creditsText = await optionalText(`${ROOT}data/credits.json`);
  const notices = creditsText ? ((JSON.parse(creditsText) as { data?: string[] }).data ?? []) : [];
  const title = layer("title-screen");
  if (menuArt) title.style.setProperty("--ss-bg", `url('${ROOT}assets/${menuArt.file}')`);
  const manifestList = manifest ? (JSON.parse(manifest) as { id: string; file: string }[]) : [];
  // R-TUT-06: the academy — its catalog, the player's progress, the briefing's lesson.
  const academy = ctx.academy;
  const store = () => localStorage;
  let progress = loadProgress(store);
  let briefing: { card: AcademyCard; objectives: string[] } | null = null;
  let academyReset: "idle" | "confirm" | "done" = "idle";
  let screen: Screen = ctx.start === "tutorial" && lessons.length ? "tutorial" : ctx.start === "academy" && academy ? "academy" : "menu";
  let item: MenuItem = ctx.start === "tutorial" ? "tutorial" : ctx.start === "academy" ? "academy" : "single";
  let mode: "single" | "hotseat" = "single";
  let selected = cards[0]?.id ?? "";
  let view: "about" | "victory" = "about";
  let side = cards[0]?.sideKeys[0] ?? "";
  let level = ctx.difficulty.default;
  let lesson = lessons[0]?.id ?? "";
  let saves = listSaves(() => localStorage, cards, ru, ctx.difficulty);
  let save = saves[0]?.id ?? null;
  let busy = false;
  const card = () => cards.find((c) => c.id === selected) ?? cards[0]!;

  const render = () => {
    title.dataset.screen = screen;
    const body =
      screen === "menu"
        ? mainMenuHtml(item, ru, ITEMS)
        : screen === "credits"
          ? creditsHtml(ru, notices)
        : screen === "scenarios"
          ? scenarioScreenHtml(cards, card().id, view, ru, imageUrl)
          : screen === "side"
            ? sideScreenHtml(card(), side, level, ctx.difficulty, ru)
            : screen === "tutorial"
              ? tutorialScreenHtml(lessons, lesson, passedLessons(() => localStorage), ru, true)
              : screen === "academy" && academy
                ? academyScreenHtml(academy, progress, ru, (c) => academyPicture(c, manifestList), academyReset)
                : screen === "briefing" && briefing
                  ? briefingHtml(
                      briefing.card,
                      ru,
                      lessonMode(briefing.card, progress),
                      briefing.objectives,
                      academyPicture(briefing.card, manifestList),
                      !!progress.lessons[briefing.card.id]?.open && hasAcademySave(briefing.card.id),
                    )
                  : loadScreenHtml(saves, save, ru);
    title.innerHTML = logoHtml(ru) + body + (screen === "menu" ? menuCornerHtml(ru, LANGS, lang, versionLine(BUILD_VERSION, BUILD_COMMIT)) : "");
  };
  const go = (params: Record<string, string>) => {
    window.removeEventListener("keydown", onKey);
    location.assign(pageUrl(params));
  };
  const open = async (what: MenuItem) => {
    item = what;
    if (what === "single" || what === "hotseat") {
      mode = what;
      view = "about";
      screen = "scenarios";
    } else if (what === "tutorial") screen = "tutorial";
    else if (what === "academy") {
      if (!academy) return;
      progress = loadProgress(store);
      academyReset = "idle";
      screen = "academy";
    } else if (what === "credits") screen = "credits";
    else if (what === "load") {
      saves = listSaves(() => localStorage, cards, ru, ctx.difficulty);
      save = saves[0]?.id ?? null;
      screen = "load";
    } else if (what === "editor") return go({ mode: "edit" });
    else if (what === "options") {
      const o = await options();
      // Another language: the menu again, in it.
      if (o && o.lang !== lang) return go({ menu: "1" });
    }
    render();
  };
  /** The options screen over the logo; «ОК» keeps the options. */
  const options = async (): Promise<Options | null> => {
    busy = true;
    title.innerHTML = logoHtml(ru);
    const o = await editOptions(ctx.options, ru, ctx.stylePreview);
    busy = false;
    if (o) {
      ctx.options = o;
      ctx.saveOptions(o);
    }
    return o;
  };
  /**
   * R-UI-04 (designer, 2026-11-29): the options open before every new game —
   * after «Выбор стороны», in hotseat right after the scenario dialog; «ОК»
   * starts the game, «Отмена» goes back to `back`.
   */
  const beforeGame = async (params: Record<string, string>, back: Screen) => {
    const o = await options();
    if (!o) {
      screen = back;
      return render();
    }
    clearSave(params.scenario!);
    go(params);
  };
  /** «Играть» on the scenario dialog: hotseat starts, single player picks a side. */
  const play = () => {
    const c = card();
    if (mode === "hotseat" || c.sideKeys.length !== 2) return void beforeGame({ scenario: c.id, vs: "hotseat" }, "scenarios");
    if (!c.sideKeys.includes(side)) side = c.sideKeys[0]!;
    screen = "side";
    render();
  };
  const startSingle = () => void beforeGame({ scenario: card().id, vs: side, difficulty: level }, "side");
  /** R-TUT-06: the briefing of a playable academy lesson. */
  const openBriefing = async (id: string) => {
    const c = academy?.lessons.find((x) => x.id === id);
    if (!c || c.status !== "available") return;
    briefing = { card: c, objectives: await lessonObjectives(c.id) };
    screen = "briefing";
    render();
  };
  /** R-TUT-10: a lesson afresh (its old game forgotten) or resumed from its save. */
  const startLesson = (id: string, resume: boolean) => {
    if (!resume) {
      try {
        localStorage.removeItem(`${ACADEMY_SAVE_PREFIX}${id}`);
      } catch {
        // no storage: nothing to forget
      }
    }
    go(resume ? { scenario: id, resume: "1" } : { scenario: id });
  };
  const move = <T>(list: T[], now: T, dir: -1 | 1): T => list[Math.min(list.length - 1, Math.max(0, list.indexOf(now) + dir))] ?? now;
  const onKey = (e: KeyboardEvent) => {
    if (busy) return;
    const dir = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (dir) e.preventDefault();
    if (screen === "menu") {
      if (dir) item = stepMenu(item, dir, ITEMS);
      else if (e.key === "Enter") return void open(item);
      else return;
    } else if (screen === "scenarios") {
      if (dir) {
        selected = move(
          cards.map((c) => c.id),
          card().id,
          dir,
        );
        view = "about";
      } else if (e.key === "Enter") return play();
      else if (e.key === "Escape") screen = "menu";
      else return;
    } else if (screen === "side") {
      if (dir) side = move(card().sideKeys, side, dir);
      else if (e.key === "Enter") return startSingle();
      else if (e.key === "Escape") screen = "scenarios";
      else return;
    } else if (screen === "credits") {
      if (e.key === "Escape" || e.key === "Enter") screen = "menu";
      else return;
    } else if (screen === "academy") {
      if (e.key === "Escape") screen = "menu";
      else return;
    } else if (screen === "briefing") {
      if (e.key === "Escape") screen = "academy";
      else if (e.key === "Enter" && briefing) return startLesson(briefing.card.id, false);
      else return;
    } else if (screen === "tutorial") {
      if (dir)
        lesson = move(
          lessons.map((l) => l.id),
          lesson,
          dir,
        );
      else if (e.key === "Enter" && lesson) return go({ scenario: lesson });
      else if (e.key === "Escape") screen = "menu";
      else return;
    } else {
      if (dir && save)
        save = move(
          saves.map((g) => g.id),
          save,
          dir,
        );
      else if (e.key === "Enter" && save) return go({ scenario: save, resume: "1" });
      else if (e.key === "Escape") screen = "menu";
      else return;
    }
    render();
  };
  window.addEventListener("keydown", onKey);
  title.addEventListener("click", (ev) => {
    if (busy) return;
    const el = (ev.target as HTMLElement).closest<HTMLElement>("button");
    if (!el || el.hasAttribute("disabled")) return;
    // R-UI-05: a language flag switches the language at once (the menu reloads in it).
    if (el.dataset.lang) {
      if (el.dataset.lang === lang) return;
      ctx.saveOptions({ ...ctx.options, lang: el.dataset.lang as Lang });
      return go({ menu: "1" });
    }
    if (el.dataset.item) return void open(el.dataset.item as MenuItem);
    // R-TUT-06: the academy screen and the briefing.
    if (screen === "academy" && academy) {
      if (el.dataset.acad) return void openBriefing(el.dataset.acad);
      if (el.dataset.hints) {
        progress = setHints(progress, el.dataset.hints as HintSetting);
        saveProgress(store, progress);
      } else if (el.id === "ac-continue") {
        const next = continueTarget(academy, progress);
        if (next) return void openBriefing(next.id);
      } else if (el.id === "ac-back") screen = "menu";
      else if (el.id === "ac-reset") academyReset = "confirm";
      else if (el.id === "ac-reset-no") academyReset = "idle";
      else if (el.id === "ac-reset-yes") {
        resetAcademy(store);
        progress = loadProgress(store);
        academyReset = "done";
      } else return;
      return render();
    }
    if (screen === "briefing" && briefing) {
      if (el.id === "ab-start") return startLesson(briefing.card.id, false);
      if (el.id === "ab-resume") return startLesson(briefing.card.id, true);
      if (el.id === "ab-back") {
        screen = "academy";
        return render();
      }
      return;
    }
    if (el.dataset.scenario) {
      selected = el.dataset.scenario;
      view = "about";
    } else if (el.dataset.lesson) lesson = el.dataset.lesson;
    else if (el.dataset.load) return go({ scenario: el.dataset.load, resume: "1" });
    else if (el.dataset.side) side = el.dataset.side;
    else if (el.dataset.diff) level = stepDifficulty(ctx.difficulty, level, Number(el.dataset.diff) as -1 | 1);
    else if (el.id === "ss-victory") view = view === "victory" ? "about" : "victory";
    else if (el.id === "ss-play") {
      if (screen === "tutorial") return go({ scenario: lesson });
      return play();
    } else if (el.id === "sd-ok") return startSingle();
    else if (el.id === "sd-cancel") screen = "scenarios";
    else if (el.id === "ss-cancel" || el.id === "ld-cancel" || el.id === "cr-back") screen = "menu";
    else return;
    render();
  });
  render();
  return await new Promise<never>(() => undefined);
}

/**
 * The options screen over the game or the menu (R-UI-04/05); resolves with
 * the new options on «ОК», or null on «Отмена». «Дополнительно» switches to
 * the second panel and back; «Сбросить прогресс обучения» acts at once
 * (after its confirmation) and is not undone by «Отмена».
 */
export function editOptions(start: Options, ru: Locale, stylePreview: (s: UnitStyle) => string): Promise<Options | null> {
  const dim = layer("screen-dim");
  let o = start;
  let panel: "main" | "advanced" = "main";
  let reset: ResetState = "idle";
  const render = () => (dim.innerHTML = panel === "main" ? optionsHtml(o, ru, stylePreview) : advancedHtml(o, ru, reset));
  render();
  return new Promise((resolve) => {
    const done = (v: Options | null) => {
      window.removeEventListener("keydown", onKey, true);
      dim.remove();
      resolve(v);
    };
    const back = () => {
      panel = "main";
      reset = "idle";
      render();
    };
    // Captured so the game's keys (Enter = end of phase) do not fire under the screen.
    const onKey = (e: KeyboardEvent) => {
      e.stopPropagation();
      if (panel === "advanced") {
        if (e.key === "Escape" || e.key === "Enter") back();
      } else if (e.key === "Escape") done(null);
      else if (e.key === "Enter") done(o);
    };
    window.addEventListener("keydown", onKey, true);
    dim.addEventListener("click", (ev) => {
      const el = (ev.target as HTMLElement).closest<HTMLElement>("button");
      if (!el || el.hasAttribute("disabled")) return;
      if (el.dataset.switch) o = toggle(o, el.dataset.switch);
      else if (el.dataset.lang) o = { ...o, lang: el.dataset.lang as Lang };
      else if (el.dataset.step) {
        const [what, dir] = el.dataset.step.split(":") as [string, string];
        o = what === "style" ? stepStyle(o, Number(dir) as -1 | 1) : stepSpeed(o, Number(dir) as -1 | 1);
      } else if (el.id === "op-ok") return done(o);
      else if (el.id === "op-cancel") return done(null);
      else if (el.id === "op-advanced") panel = "advanced";
      else if (el.id === "op-back") return back();
      else if (el.id === "op-reset") reset = "confirm";
      else if (el.id === "op-reset-no") reset = "idle";
      else if (el.id === "op-reset-yes") {
        resetLessons(() => localStorage);
        reset = "done";
      }
      render();
    });
  });
}
