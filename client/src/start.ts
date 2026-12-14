// Title backdrop and the SC-style start screens over it: main menu →
// scenario dialog → «Выбор стороны» (single player), the «Академия
// командования» and its briefing, «Загрузить игру» and the options. The
// markup comes from ui/main-menu, ui/scenario-screen, ui/side-screen,
// ui/load-screen, ui/academy and ui/options-screen; this file loads the
// data, wires the buttons and keys and starts the game by URL (main.ts
// reads it).

import { appStorage, isDesktop } from "./storage";
import { fill, type Locale } from "./history";
import type { FlagBook } from "./render/flag";
import { creditsHtml, logoHtml, mainMenuHtml, menuCornerHtml, menuItems, stepMenu, versionLine, type MenuItem } from "./ui/main-menu";
import { BUILD_COMMIT, BUILD_VERSION } from "./build-info";
import { groupCards, scenarioCard, scenarioScreenHtml, type ScenarioCard, type ScenarioGroupSpec } from "./ui/scenario-screen";
import { sideScreenHtml, stepDifficulty, type DifficultyRules } from "./ui/side-screen";
import { listSaves, loadScreenHtml, SAVE_PREFIX } from "./ui/load-screen";
import { advancedHtml, optionsHtml, stepSpeed, stepStyle, toggle, type Options, type ResetState } from "./ui/options-screen";
import {
  ACADEMY_SAVE_PREFIX,
  academyScreenHtml,
  briefingHtml,
  continueTarget,
  lessonMode,
  loadProgress,
  setHints,
  type AcademyCard,
  type AcademyCatalog,
  type HintSetting,
} from "./ui/academy";
import { pullAcademy, resetAcademyEverywhere, saveAcademy } from "./ui/academy-cloud";
import { LANGS, type Lang } from "./settings";
import { installUser, metaFromPackage, removeUserSaves, userIdOf, userRef, userTitle, type UserMeta, type UserStore } from "./user-scenarios";
import { userRows, userScreenHtml, type UserNote, type UserRow } from "./ui/user-screen";
import type { OpenResult } from "./editor/package";
import { loadScenarioTexts, withScenarioTexts } from "./texts";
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

/** Cards of the scenarios in data/scenarios/index.json (a missing file → just `current`), grouped by its `groups`. */
export async function loadCards(current: string, common: Locale, suddenDeath: number, flagBook: FlagBook = {}, lang: Lang = "ru"): Promise<ScenarioCard[]> {
  const index = await optionalText(`${ROOT}data/scenarios/index.json`);
  type Index = { scenarios?: string[]; groups?: ScenarioGroupSpec[] };
  const list: Index = index ? (JSON.parse(index) as Index) : {};
  const ids = list.scenarios ? [...list.scenarios] : [current];
  if (!ids.includes(current)) ids.unshift(current);
  const cards = await Promise.all(
    ids.map(async (id): Promise<ScenarioCard | null> => {
      const [sc, br, own] = await Promise.all([
        optionalText(`${ROOT}data/scenarios/${id}/scenario.json`),
        optionalText(`${ROOT}data/scenarios/${id}/briefing.json`),
        loadScenarioTexts(`${ROOT}data/scenarios/${id}`, lang, optionalText),
      ]);
      if (!sc) return null;
      // Designer 2026-12-07: the card speaks with the scenario's own texts over the common ones.
      return scenarioCard(id, sc, br, withScenarioTexts(common, own, id), suddenDeath, flagBook);
    }),
  );
  return groupCards(
    cards.filter((c): c is ScenarioCard => c !== null),
    list.groups ?? [],
    common,
  );
}

/** R-ACAD-01: data/academy.json (none: no academy in this build). */
export async function loadAcademy(): Promise<AcademyCatalog | null> {
  const text = await optionalText(`${ROOT}data/academy.json`);
  try {
    return text ? (JSON.parse(text) as AcademyCatalog) : null;
  } catch {
    return null;
  }
}

/** R-ACAD-01: a card's picture — its illustration (assets/manifest.json id), else the lesson map's preview, else none. */
export function academyPicture(c: AcademyCard, manifest: { id: string; file: string }[]): string | null {
  const art = c.image ? manifest.find((a) => a.id === c.image) : undefined;
  if (art) return `${ROOT}assets/${art.file}`;
  return c.status === "available" && c.preview ? `${ROOT}data/scenarios/${c.id}/${c.preview}` : null;
}

/** R-ACAD-04: the objective keys of a lesson (its tutorial.json), for the briefing. */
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

/** R-ACAD-05: an academy lesson has a game to resume. */
function hasAcademySave(id: string): boolean {
  try {
    return appStorage().getItem(`${ACADEMY_SAVE_PREFIX}${id}`) !== null;
  } catch {
    return false;
  }
}

/** Forget a scenario's autosave (a new game of it starts afresh). */
function clearSave(id: string) {
  try {
    appStorage().removeItem(`${SAVE_PREFIX}${id}`);
  } catch {
    // no storage: nothing to clear
  }
}

export interface MenuContext {
  /** The interface strings: the chosen language over Russian (R-UI-05). */
  locale: Locale;
  cards: ScenarioCard[];
  /** GDD section 16: the difficulty levels (rules.json `difficulty`). */
  difficulty: DifficultyRules;
  /** Options shown on «Опции»; `saveOptions` keeps them. */
  options: Options;
  saveOptions: (o: Options) => void;
  stylePreview: (s: UnitStyle) => string;
  /** Open right on the academy (a lesson's «Выйти»). */
  start: "menu" | "academy";
  /** R-ACAD-01: the academy catalog (null: none in this build). */
  academy: AcademyCatalog | null;
  /** Stage 6: user scenarios (none: no «Пользовательские» in this menu). */
  user?: UserContext;
}

/** What «Пользовательские» needs: the store and the package check (WASM, crates/package). */
export interface UserContext {
  store: () => Promise<UserStore>;
  /** Opens and checks a package (nothing is stored). */
  open: (archive: Uint8Array) => Promise<OpenResult>;
  suddenDeath: number;
  flagBook: FlagBook;
}

type Screen = "menu" | "scenarios" | "side" | "load" | "credits" | "academy" | "briefing" | "user";

/** Main menu items of this build: the map editor on the dev server and in the desktop app (stage 6), not in the web build. */
const ITEMS_ALL = menuItems(import.meta.env.DEV || isDesktop());

/**
 * The main menu and its dialogs on the title backdrop. Never resolves: every
 * way out loads another page (a game by URL, or the editor).
 */
export async function runMainMenu(ctx: MenuContext): Promise<never> {
  const { cards } = ctx;
  const ru = ctx.locale;
  /** The language the menu is shown in. */
  const lang = ctx.options.lang;
  const ITEMS = ctx.user ? ITEMS_ALL : ITEMS_ALL.filter((i) => i !== "user");
  // Stage 6: «Пользовательские» — the installed packages (records only, no unpacking).
  const userCtx = ctx.user;
  let users: UserRow[] = [];
  let userSelected: string | null = null;
  let userNote: UserNote = { kind: "none" };
  let userBusy = false;
  /** A checked package waiting for «Установить» (warnings or a replacement to confirm). */
  let pending: { meta: UserMeta; archive: Uint8Array } | null = null;
  const manifest = await optionalText(`${ROOT}assets/manifest.json`);
  const manifestList = manifest ? (JSON.parse(manifest) as { id: string; file: string }[]) : [];
  /** A briefing illustration of this build by its id (assets/manifest.json), else null. */
  const illustration = (id: string) => {
    const art = manifestList.find((a) => a.id === id);
    return art ? `${ROOT}assets/${art.file}` : null;
  };
  const loadUsers = async () => {
    if (!userCtx) return;
    try {
      const store = await userCtx.store();
      users = userRows(await store.list(), ru, lang, userCtx.suddenDeath, userCtx.flagBook, illustration);
    } catch (e) {
      users = [];
      userNote = { kind: "error", text: fill(ru["ui.user.store_error"] ?? "{reason}", { reason: String(e) }) };
    }
    if (!users.some((r) => r.card.id === userSelected)) userSelected = users[0]?.card.id ?? null;
  };
  await loadUsers();
  /** Built-in and user cards: the side screen and the saves list look up both. */
  const allCards = () => [...cards, ...users.map((r) => r.card)];
  /** Where «Отмена» of the side screen goes back to. */
  let sideBack: Screen = "scenarios";
  const menuArt = manifestList.find((a) => a.id === MENU_BACKGROUND);
  // data/credits.json: the mandatory data notices, shown verbatim on «Титры».
  const creditsText = await optionalText(`${ROOT}data/credits.json`);
  const notices = creditsText ? ((JSON.parse(creditsText) as { data?: string[] }).data ?? []) : [];
  const title = layer("title-screen");
  if (menuArt) title.style.setProperty("--ss-bg", `url('${ROOT}assets/${menuArt.file}')`);
  // R-ACAD-01: the academy — its catalog, the player's progress, the briefing's lesson.
  const academy = ctx.academy;
  const store = appStorage;
  let progress = loadProgress(store);
  let briefing: { card: AcademyCard; objectives: string[]; texts: Locale } | null = null;
  let academyReset: "idle" | "confirm" | "done" = "idle";
  let screen: Screen = ctx.start === "academy" && academy ? "academy" : "menu";
  let item: MenuItem = ctx.start === "academy" ? "academy" : "single";
  let mode: "single" | "hotseat" = "single";
  let selected = cards[0]?.id ?? "";
  let view: "about" | "victory" = "about";
  let side = cards[0]?.sideKeys[0] ?? "";
  let level = ctx.difficulty.default;
  let saves = listSaves(appStorage, allCards(), ru, ctx.difficulty);
  let save = saves[0]?.id ?? null;
  let busy = false;
  const card = () => allCards().find((c) => c.id === selected) ?? cards[0]!;

  const render = () => {
    title.dataset.screen = screen;
    const body =
      screen === "menu"
        ? mainMenuHtml(item, ru, ITEMS)
        : screen === "credits"
          ? creditsHtml(ru, notices)
        : screen === "scenarios"
          ? scenarioScreenHtml(cards, cards.some((c) => c.id === selected) ? selected : (cards[0]?.id ?? ""), view, ru, imageUrl)
        : screen === "user"
          ? userScreenHtml(users, userSelected, userNote, ru, userBusy)
          : screen === "side"
            ? sideScreenHtml(card(), side, level, ctx.difficulty, ru)
            : screen === "academy" && academy
              ? academyScreenHtml(academy, progress, ru, (c) => academyPicture(c, manifestList), academyReset)
              : screen === "briefing" && briefing
                ? briefingHtml(
                    briefing.card,
                    briefing.texts,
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
      if (!cards.some((c) => c.id === selected)) selected = cards[0]?.id ?? "";
      sideBack = "scenarios";
      screen = "scenarios";
    } else if (what === "user") {
      if (!userCtx) return;
      userNote = { kind: "none" };
      pending = null;
      screen = "user";
    } else if (what === "academy") {
      if (!academy) return;
      progress = loadProgress(store);
      academyReset = "idle";
      screen = "academy";
      // R-ACAD-05: inside Telegram the cloud's copy is merged in when it arrives.
      void pullAcademy(store).then((merged) => {
        if (!merged) return;
        progress = merged;
        if (screen === "academy") render();
      });
    } else if (what === "credits") screen = "credits";
    else if (what === "load") {
      saves = listSaves(appStorage, allCards(), ru, ctx.difficulty);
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
  /** Stage 6: a user scenario against the AI (the side screen, as for built-ins) or in hotseat. */
  const playUser = (how: "vs_ai" | "hotseat") => {
    const row = users.find((r) => r.card.id === userSelected);
    if (!row) return;
    selected = row.card.id;
    if (how === "hotseat" || row.card.sideKeys.length !== 2) return void beforeGame({ scenario: row.card.id, vs: "hotseat" }, "user");
    mode = "single";
    sideBack = "user";
    if (!row.card.sideKeys.includes(side)) side = row.card.sideKeys[0]!;
    screen = "side";
    render();
  };
  const userName = (id: string) => users.find((r) => r.card.id === id)?.card.name ?? id;
  /** Stores the checked package and selects it. */
  const storeUser = async (meta: UserMeta, archive: Uint8Array) => {
    if (!userCtx) return;
    userBusy = true;
    render();
    try {
      await installUser(await userCtx.store(), meta, archive, true);
      await loadUsers();
      userSelected = userRef(meta.id);
      userNote = { kind: "ok", text: fill(ru["ui.user.installed_ok"] ?? "{name}", { name: userName(userRef(meta.id)) }) };
    } catch (e) {
      userNote = { kind: "error", text: fill(ru["ui.user.store_error"] ?? "{reason}", { reason: String(e) }) };
    }
    userBusy = false;
    pending = null;
    render();
  };
  /** «Установить пакет…»: the picked file is checked in WASM (as `sim package verify`), then stored or asked about. */
  const installFile = async (file: File) => {
    if (!userCtx) return;
    userBusy = true;
    pending = null;
    userNote = { kind: "info", text: fill(ru["ui.user.checking"] ?? "{file}", { file: file.name }) };
    render();
    let archive: Uint8Array;
    let result: OpenResult;
    try {
      archive = new Uint8Array(await file.arrayBuffer());
      result = await userCtx.open(archive);
    } catch (e) {
      result = { ok: false, error: e instanceof Error ? e.message : String(e) };
      archive = new Uint8Array();
    }
    userBusy = false;
    if (!result.ok) {
      userNote = { kind: "error", text: fill(ru["ui.user.rejected"] ?? "{file}", { file: file.name }), detail: result.error };
      return render();
    }
    let meta: UserMeta;
    try {
      meta = metaFromPackage(result.id, result.manifest, result.files, result.warnings);
    } catch (e) {
      userNote = { kind: "error", text: fill(ru["ui.user.rejected"] ?? "{file}", { file: file.name }), detail: String(e) };
      return render();
    }
    const replaces = users.some((r) => r.card.id === userRef(meta.id));
    if (replaces || meta.warnings.length) {
      pending = { meta, archive };
      userNote = { kind: "install", name: userTitle(meta, lang, ru), warnings: meta.warnings, replaces };
      return render();
    }
    await storeUser(meta, archive);
  };
  const deleteUser = async () => {
    if (!userCtx || !userSelected) return;
    const ref = userSelected;
    const id = userIdOf(ref);
    const name = userName(ref);
    if (!id) return;
    userBusy = true;
    render();
    try {
      await (await userCtx.store()).remove(id);
      // Designer 2026-12-13: its autosave (every key of `user:<id>`) goes with it.
      try {
        removeUserSaves(appStorage(), id);
      } catch {
        // no storage: nothing kept
      }
      await loadUsers();
      userNote = { kind: "ok", text: fill(ru["ui.user.deleted"] ?? "{name}", { name }) };
    } catch (e) {
      userNote = { kind: "error", text: fill(ru["ui.user.store_error"] ?? "{reason}", { reason: String(e) }) };
    }
    userBusy = false;
    render();
  };
  /** R-ACAD-04: the briefing of a playable academy lesson. */
  const openBriefing = async (id: string) => {
    const c = academy?.lessons.find((x) => x.id === id);
    if (!c || c.status !== "available") return;
    // Designer 2026-12-07: the lesson's objectives are its own texts (its locale/).
    const [objectives, own] = await Promise.all([lessonObjectives(c.id), loadScenarioTexts(`${ROOT}data/scenarios/${c.id}`, lang, optionalText)]);
    briefing = { card: c, objectives, texts: withScenarioTexts(ru, own, c.id) };
    screen = "briefing";
    render();
  };
  /** R-ACAD-05: a lesson afresh (its old game forgotten) or resumed from its save. */
  const startLesson = (id: string, resume: boolean) => {
    if (!resume) {
      try {
        appStorage().removeItem(`${ACADEMY_SAVE_PREFIX}${id}`);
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
      else if (e.key === "Escape") screen = sideBack;
      else return;
    } else if (screen === "user") {
      if (userBusy) return;
      if (dir && userSelected)
        userSelected = move(
          users.map((r) => r.card.id),
          userSelected,
          dir,
        );
      else if (e.key === "Enter" && userSelected) return playUser("vs_ai");
      else if (e.key === "Escape") screen = "menu";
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
  // «Установить пакет…»: the hidden file input of the user screen.
  title.addEventListener("change", (ev) => {
    const input = ev.target as HTMLInputElement;
    if (input.id !== "us-file") return;
    const file = input.files?.[0];
    input.value = "";
    if (file) void installFile(file);
  });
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
    // R-ACAD-04: the academy screen and the briefing.
    if (screen === "academy" && academy) {
      if (el.dataset.acad) return void openBriefing(el.dataset.acad);
      if (el.dataset.hints) {
        progress = setHints(progress, el.dataset.hints as HintSetting);
        saveAcademy(store, progress);
      } else if (el.id === "ac-continue") {
        const next = continueTarget(academy, progress);
        if (next) return void openBriefing(next.id);
      } else if (el.id === "ac-back") screen = "menu";
      else if (el.id === "ac-reset") academyReset = "confirm";
      else if (el.id === "ac-reset-no") academyReset = "idle";
      else if (el.id === "ac-reset-yes") {
        resetAcademyEverywhere(store);
        progress = loadProgress(store);
        academyReset = "done";
      } else return;
      return render();
    }
    if (screen === "user") {
      if (userBusy) return;
      if (el.dataset.user) {
        userSelected = el.dataset.user;
        if (userNote.kind === "delete") userNote = { kind: "none" };
      } else if (el.id === "us-vs-ai") return playUser("vs_ai");
      else if (el.id === "us-hotseat") return playUser("hotseat");
      else if (el.id === "us-install") return void document.getElementById("us-file")?.click();
      else if (el.id === "us-install-yes" && pending) return void storeUser(pending.meta, pending.archive);
      else if (el.id === "us-install-no") {
        pending = null;
        userNote = { kind: "none" };
      } else if (el.id === "us-delete" && userSelected) userNote = { kind: "delete", name: userName(userSelected) };
      else if (el.id === "us-delete-yes") return void deleteUser();
      else if (el.id === "us-delete-no") userNote = { kind: "none" };
      else if (el.id === "us-back") screen = "menu";
      else return;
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
    } else if (el.dataset.load) return go({ scenario: el.dataset.load, resume: "1" });
    else if (el.dataset.side) side = el.dataset.side;
    else if (el.dataset.diff) level = stepDifficulty(ctx.difficulty, level, Number(el.dataset.diff) as -1 | 1);
    else if (el.id === "ss-victory") view = view === "victory" ? "about" : "victory";
    else if (el.id === "ss-play") return play();
    else if (el.id === "sd-ok") return startSingle();
    else if (el.id === "sd-cancel") screen = sideBack;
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
 * the second panel and back; «Сбросить прогресс академии» acts at once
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
        resetAcademyEverywhere(appStorage);
        reset = "done";
      }
      render();
    });
  });
}
