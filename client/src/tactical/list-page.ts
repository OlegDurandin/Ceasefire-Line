// The «Исторические бои» page (T-MODE-02; designer's decision 2026-12-06,
// UI package P2): tactical.html without `?battle=` opens the list. The
// tactical battles' cards open their briefing (a new page with `?battle=`);
// the academy's episodes open a short briefing here, with the history and the
// sources. Runs in and out of Telegram: inside it, MainButton continues an
// unfinished battle, BackButton closes the episode window.

import { ROOT } from "../paths";
import { appStorage } from "../storage";
import { ACADEMY_KEY, cardState, parseProgress, type AcademyCatalog } from "../ui/academy";
import { academyBriefHtml, listHtml, tacticalEpisode, type AcademyEpisode, type TacticalEpisode } from "./battles";
import { readResults, statusOf } from "./results";
import { readSave } from "./save";
import { sourceLines } from "./sources";
import { createShell, localKeyValue, type KeyValue } from "./telegram";
import { t, type Locale } from "./text";
import type { BattleFile } from "./types";

const text = (url: string) =>
  fetch(url).then((r) => {
    if (!r.ok) throw new Error(`${url}: ${r.status}`);
    return r.text();
  });
const data = (p: string) => text(`${ROOT}data/${p}`);
const $ = (id: string) => document.getElementById(id)!;

/** The page's URL for a battle (its briefing) or for the list (no battle); the language, theme and test flags stay. */
export function pageUrl(href: string, battle: string | null): string {
  const url = new URL(href);
  if (battle) url.searchParams.set("battle", battle);
  else url.searchParams.delete("battle");
  url.searchParams.delete("seed");
  return url.toString();
}

/** The academy's playable lessons as cards; null if this build has no academy (the Telegram build may not). */
async function academyEpisodes(lang: string): Promise<{ eps: AcademyEpisode[]; cat: AcademyCatalog; loc: Locale } | null> {
  const [catText, ruText, langText] = await Promise.all([data("academy.json"), data("locale/ru.json"), lang === "ru" ? Promise.resolve(null) : data(`locale/${lang}.json`).catch(() => null)]);
  const cat = JSON.parse(catText) as AcademyCatalog;
  const loc: Locale = { ...(JSON.parse(ruText) as Locale), ...(langText ? (JSON.parse(langText) as Locale) : {}) };
  const lessons = cat.lessons.filter((l) => l.status === "available").sort((a, b) => a.number - b.number);
  const scenarios = await Promise.all(
    lessons.map((l) =>
      data(`scenarios/${l.id}/scenario.json`)
        .then((s) => JSON.parse(s) as { sides?: { key: string }[] })
        .catch(() => null),
    ),
  );
  let raw: string | null = null;
  try {
    raw = appStorage().getItem(ACADEMY_KEY);
  } catch {
    raw = null;
  }
  const progress = parseProgress(raw);
  const eps = lessons.map((l, i): AcademyEpisode => {
    const others = (scenarios[i]?.sides ?? []).map((s) => s.key).filter((k) => k !== l.side);
    const state = cardState(l, progress);
    return {
      id: l.id,
      number: l.number,
      name: t(loc, `academy.${l.id}.name`),
      period: t(loc, `academy.${l.id}.period`),
      conflict: t(loc, `academy.${l.id}.conflict`),
      region: t(loc, `academy.${l.id}.region`),
      sides: [l.side, ...others].map((k) => t(loc, `side.${k}`)),
      turns: l.turns,
      minutes: l.minutes,
      state: state === "passed" ? "passed" : state === "in_progress" ? "started" : "none",
    };
  });
  return { eps, cat, loc };
}

export async function bootList(lang: string): Promise<void> {
  const catalog = JSON.parse(await data("tactical/battles.json")) as { id: string; title: string }[];
  const [ruText, langText] = await Promise.all([data("tactical/locale/ru.json"), lang === "ru" ? Promise.resolve(null) : data(`tactical/locale/${lang}.json`).catch(() => null)]);
  const loc: Locale = { ...(JSON.parse(ruText) as Locale), ...(langText ? (JSON.parse(langText) as Locale) : {}) };
  document.documentElement.lang = lang;
  document.title = t(loc, "tac.ui.historical_battles");
  $("app").hidden = true;
  const page = $("list");
  page.hidden = false;
  const shell = createShell(window, location.search);
  const applyTheme = () => {
    document.documentElement.dataset.theme = shell.theme();
    const css = getComputedStyle(document.documentElement);
    shell.colors(css.getPropertyValue("--panel").trim(), { color: css.getPropertyValue("--bronze").trim(), text: css.getPropertyValue("--primary-text").trim() });
  };
  applyTheme();
  shell.onTheme(applyTheme);
  const stores: KeyValue[] = [localKeyValue(), ...(shell.cloud ? [shell.cloud] : [])];
  const [battles, results, save] = await Promise.all([
    Promise.all(catalog.map(async (e) => JSON.parse(await data(`tactical/${e.id}/battle.json`)) as BattleFile & { night?: boolean })),
    readResults(stores),
    readSave(stores).catch(() => null),
  ]);
  const tac: TacticalEpisode[] = battles.map((b) => tacticalEpisode(loc, b, statusOf(results, b.id), !!save && save.battle === b.id && save.cmds.length > 0));
  let academy: Awaited<ReturnType<typeof academyEpisodes>> = null;
  const open = (battle: string) => location.assign(pageUrl(location.href, battle));
  const episodeOpen = () => $("episode").style.display === "flex";
  const sync = () => {
    const resume = tac.find((e) => e.unfinished);
    if (episodeOpen()) {
      shell.main(null, null);
      shell.back(() => closeEpisode());
    } else {
      shell.main(resume ? t(loc, "tac.ui.list.resume", { name: resume.name }) : null, resume ? () => open(resume.id) : null);
      shell.back(null);
    }
  };
  const closeEpisode = () => {
    $("episode").style.display = "none";
    sync();
  };
  function render() {
    $("list-body").innerHTML = listHtml(loc, tac, academy?.eps ?? null);
    // Inside Telegram «Продолжить бой» is MainButton.
    const resume = document.getElementById("list-resume");
    if (resume && shell.telegram) resume.hidden = true;
    for (const el of page.querySelectorAll<HTMLElement>("[data-battle]")) el.addEventListener("click", () => open(el.dataset.battle!));
    for (const el of page.querySelectorAll<HTMLElement>("[data-lesson]")) el.addEventListener("click", () => openLesson(el.dataset.lesson!));
    sync();
  }
  function openLesson(id: string) {
    if (!academy) return;
    const e = academy.eps.find((x) => x.id === id);
    const card = academy.cat.lessons.find((x) => x.id === id);
    if (!e || !card) return;
    const texts = { context: t(academy.loc, `academy.${id}.context`), goal: t(academy.loc, `academy.${id}.goal`), history: t(academy.loc, `academy.${id}.history`) };
    $("ep-body").innerHTML = academyBriefHtml(loc, e, texts, sourceLines(academy.loc, `academy.${id}`, card.sources ?? []));
    $("episode").style.display = "flex";
    $("ep-box").scrollTop = 0;
    sync();
  }
  $("ep-close").textContent = t(loc, "tac.ui.close");
  $("ep-close").addEventListener("click", closeEpisode);
  // A tap on the shade around the window closes it too.
  $("episode").addEventListener("click", (ev) => {
    if (ev.target === $("episode")) closeEpisode();
  });
  window.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape" && episodeOpen()) closeEpisode();
  });
  render();
  // The academy's episodes come after the battles (a second, larger download; absent in a build without them).
  academy = await academyEpisodes(lang).catch(() => null);
  if (academy) render();
  (window as unknown as { __list: unknown }).__list = {
    ready: true,
    academy: academy?.eps.length ?? 0,
    statuses: () => Object.fromEntries(tac.map((e) => [e.id, e.unfinished ? "unfinished" : e.status])),
  };
}
