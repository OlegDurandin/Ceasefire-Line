// The «Исторические бои» screen (T-MODE-02; designer's decision 2026-12-06,
// UI package P2, item 1): real episodes as cards — name, date, war, sides,
// length and the player's status from the local save. The tactical battles
// (data/tactical/battles.json) open their briefing here; the lessons of the
// «Академия командования» (data/academy.json) are real episodes too, but are
// played in the main game on a computer: their card opens a short briefing
// with the history and the sources, without a battle (interpretation
// 2026-12-06). Pure HTML builders over the locales; main.ts wires the page.

import { hostOf, type SourceLine } from "./sources";
import { t, type Locale } from "./text";
import type { Status } from "./results";

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);

/** A tactical battle's card. */
export interface TacticalEpisode {
  id: string;
  name: string;
  /** «9 июня 1967 · 12:00». */
  when: string;
  war: string;
  /** Attacker first. */
  sides: [string, string];
  turns: number;
  night: boolean;
  status: Status;
  /** An unfinished battle of this episode is saved (T-UI-03). */
  unfinished: boolean;
}

/** An academy lesson's card (played in the main game). */
export interface AcademyEpisode {
  id: string;
  number: number;
  name: string;
  period: string;
  conflict: string;
  region: string;
  /** The player's side first. */
  sides: string[];
  turns: number;
  minutes: number;
  state: "none" | "started" | "passed";
}

/** «9 июня 1967» from «1967-06-09» (`tac.ui.date`, months `tac.ui.month.N` in the genitive). */
export function formatDate(loc: Locale, iso: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso);
  if (!m) return iso;
  return t(loc, "tac.ui.date", { d: Number(m[3]), month: t(loc, `tac.ui.month.${Number(m[2])}`), y: m[1]! });
}

/** The card's data from a battle file, the results and the save. */
export function tacticalEpisode(
  loc: Locale,
  b: { id: string; date: string; start_hour: number; turns?: number | null; night?: boolean; sides: { role: string; name: string }[] },
  status: Status,
  unfinished: boolean,
): TacticalEpisode {
  const att = b.sides.find((s) => s.role === "attacker");
  const def = b.sides.find((s) => s.role === "defender");
  return {
    id: b.id,
    name: t(loc, `tac.${b.id}.name`),
    when: `${formatDate(loc, b.date)} · ${t(loc, "tac.ui.clock", { h: b.start_hour })}`,
    war: t(loc, `tac.${b.id}.war`),
    sides: [att ? t(loc, att.name) : "", def ? t(loc, def.name) : ""],
    turns: b.turns ?? 8,
    night: !!b.night,
    status,
    unfinished,
  };
}

function statusChip(loc: Locale, cls: string, key: string): string {
  return `<span class="st ${cls}">${esc(t(loc, key))}</span>`;
}

/** One tactical card: a button that opens the battle's briefing. */
export function tacticalCardHtml(loc: Locale, e: TacticalEpisode): string {
  const chip = e.unfinished ? statusChip(loc, "open", "tac.ui.list.status.unfinished") : statusChip(loc, e.status, `tac.ui.list.status.${e.status}`);
  const length = t(loc, "tac.ui.list.length", { n: e.turns, light: t(loc, e.night ? "tac.ui.list.night" : "tac.ui.list.day") });
  return (
    `<button class="ep tac" id="ep-${esc(e.id)}" data-battle="${esc(e.id)}">` +
    `<span class="eph"><span class="epn">${esc(e.name)}</span>${chip}</span>` +
    `<span class="epl">${esc(e.when)}</span>` +
    `<span class="epl">${esc(e.war)}</span>` +
    `<span class="epl muted">${esc(e.sides.join(" — "))} · ${esc(length)}</span>` +
    `<span class="epgo">${esc(t(loc, "tac.ui.list.open"))} ›</span>` +
    `</button>`
  );
}

/** One academy card: opens the lesson's short briefing. */
export function academyCardHtml(loc: Locale, e: AcademyEpisode): string {
  return (
    `<button class="ep acad" id="ep-${esc(e.id)}" data-lesson="${esc(e.id)}">` +
    `<span class="eph"><span class="epn">${esc(e.name)}</span>${statusChip(loc, e.state, `tac.ui.list.academy.${e.state}`)}</span>` +
    `<span class="epl">${esc(e.period)} · ${esc(e.conflict)}</span>` +
    `<span class="epl muted">${esc(e.sides.join(" — "))} · ${esc(t(loc, "tac.ui.list.academy.length", { n: e.turns, m: e.minutes }))}</span>` +
    `</button>`
  );
}

/** The whole list: the tactical battles to play here, then the academy's episodes (when the build has them). */
export function listHtml(loc: Locale, tac: TacticalEpisode[], academy: AcademyEpisode[] | null): string {
  const resume = tac.find((e) => e.unfinished);
  return (
    `<header class="lh"><h1 id="list-title">${esc(t(loc, "tac.ui.historical_battles"))}</h1><p class="muted">${esc(t(loc, "tac.ui.list.subtitle"))}</p></header>` +
    (resume ? `<button class="primary resume" id="list-resume" data-battle="${esc(resume.id)}">${esc(t(loc, "tac.ui.list.resume", { name: resume.name }))}</button>` : "") +
    `<h2 class="lsec">${esc(t(loc, "tac.ui.list.tactical"))}</h2>` +
    `<div class="eps" id="list-tactical">${tac.map((e) => tacticalCardHtml(loc, e)).join("")}</div>` +
    (academy && academy.length
      ? `<h2 class="lsec">${esc(t(loc, "tac.ui.list.academy"))}</h2><p class="muted lnote">${esc(t(loc, "tac.ui.list.academy_note"))}</p><div class="eps" id="list-academy">${academy.map((e) => academyCardHtml(loc, e)).join("")}</div>`
      : "")
  );
}

/** The sources as a list: the description, then the data's links by host. */
export function sourcesHtml(loc: Locale, lines: SourceLine[]): string {
  if (!lines.length) return `<p class="muted">${esc(t(loc, "tac.ui.sources.none"))}</p>`;
  return `<ol class="sources">${lines
    .map(
      (l) =>
        `<li>${esc(l.text)}${l.urls.map((u) => ` <a href="${esc(u)}" target="_blank" rel="noopener noreferrer">${esc(hostOf(u))}</a>`).join("")}</li>`,
    )
    .join("")}</ol>`;
}

/** An academy lesson's briefing in the list (no battle here): the episode, the goal, what happened, the sources. */
export function academyBriefHtml(loc: Locale, e: AcademyEpisode, texts: { context: string; goal: string; history: string }, sources: SourceLine[]): string {
  return (
    `<h2 id="ep-title">${esc(e.name)}</h2>` +
    `<p class="muted">${esc(e.period)} · ${esc(e.conflict)} · ${esc(e.region)}</p>` +
    `<p><b>${esc(t(loc, "tac.ui.list.academy.sides", { you: e.sides[0] ?? "", them: e.sides.slice(1).join(", ") }))}</b></p>` +
    `<p>${esc(texts.context)}</p>` +
    `<p><b>${esc(t(loc, "tac.ui.list.academy.goal"))}</b> ${esc(texts.goal)}</p>` +
    `<div class="subtitle">${esc(t(loc, "tac.ui.debrief.history_title"))}</div><p>${esc(texts.history)}</p>` +
    `<div class="subtitle">${esc(t(loc, "tac.ui.sources.title"))}</div>${sourcesHtml(loc, sources)}` +
    `<p class="note">${esc(t(loc, "tac.ui.list.academy.where"))}</p>`
  );
}
