// «Пользовательские» (designer 2026-12-07 and 2026-12-12, stage 6): the
// installed user scenarios on the scenario dialog's panel — the list (name,
// start date), the card (as in the scenario dialog, plus the package's
// revision and install date), «Против ИИ», «Хотсит», «Удалить»,
// «Установить пакет…» and «Назад». The line under the list shows the check
// of a package, its warnings and questions. Wired in start.ts.

import { fill, type Locale } from "../history";
import type { FlagBook } from "../render/flag";
import { mergeLocale, type Lang } from "../settings";
import { withScenarioTexts } from "../texts";
import { sortUser, userPicture, userRef, type UserMeta } from "../user-scenarios";
import { cardHtml, esc, formatDate, scenarioCard, type ScenarioCard } from "./scenario-screen";

/** A row: the card of the scenario and what the package says of itself. */
export interface UserRow {
  card: ScenarioCard;
  /** manifest `package_version`. */
  version: number;
  /** ISO time of the install. */
  installed: string;
}

/** The line under the list: a message, or a question with its buttons. */
export type UserNote =
  | { kind: "none" }
  | { kind: "info" | "ok" | "error"; text: string; detail?: string }
  /** A checked package waits: its warnings, and whether it replaces an installed one. */
  | { kind: "install"; name: string; warnings: string[]; replaces: boolean }
  | { kind: "delete"; name: string };

/** The note's markup. */
function noteHtml(note: UserNote, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  if (note.kind === "none") return "";
  if (note.kind === "install") {
    const lines = [
      ...(note.replaces ? [fill(t("ui.user.replaces"), { name: note.name })] : []),
      ...(note.warnings.length ? [t("ui.user.warnings")] : []),
    ];
    const list = note.warnings.length ? `<ul>${note.warnings.map((w) => `<li lang="en">${esc(w)}</li>`).join("")}</ul>` : "";
    return `<div class="us-confirm" role="alertdialog">${lines.map((l) => `<span>${esc(l)}</span>`).join("")}${list}
      <button type="button" id="us-install-yes">${esc(t("ui.user.install_yes"))}</button> <button type="button" id="us-install-no">${esc(t("ui.user.cancel"))}</button></div>`;
  }
  if (note.kind === "delete")
    return `<div class="us-confirm" role="alertdialog"><span>${esc(fill(t("ui.user.delete_ask"), { name: note.name }))}</span>
      <button type="button" id="us-delete-yes">${esc(t("ui.user.delete"))}</button> <button type="button" id="us-delete-no">${esc(t("ui.user.cancel"))}</button></div>`;
  const detail = note.detail ? `<div class="us-detail" lang="en">${esc(note.detail)}</div>` : "";
  return `<div class="us-msg ${note.kind}" role="${note.kind === "error" ? "alert" : "status"}">${esc(note.text)}${detail}</div>`;
}

/** The dialog. `selected` — a card id (`user:<id>`), a card's `image` its picture's URL ([`userRows`]); `busy` disables the buttons while a package is checked. */
export function userScreenHtml(rows: UserRow[], selected: string | null, note: UserNote, ru: Locale, busy = false): string {
  const t = (k: string) => ru[k] ?? k;
  const on = rows.find((r) => r.card.id === selected) ?? rows[0] ?? null;
  const list = rows
    .map((r) => {
      const sel = r.card.id === on?.card.id;
      return `<button type="button" class="ss-row${sel ? " on" : ""}" data-user="${esc(r.card.id)}" role="option" aria-selected="${sel}">
      <span class="ss-name">${esc(r.card.name)}</span><span class="ss-date">${esc(formatDate(r.card.startDate, ru))}</span></button>`;
    })
    .join("");
  const empty = rows.length ? "" : `<div class="ld-none">${esc(t("ui.user.none"))}</div>`;
  const filler = `<div class="ss-empty"></div>`.repeat(Math.max(0, 8 - rows.length - (rows.length ? 0 : 1)));
  const facts = on
    ? `<div class="us-facts"><div><b>${esc(t("ui.user.version"))}:</b> ${on.version}</div><div><b>${esc(t("ui.user.installed"))}:</b> ${esc(formatDate(on.installed, ru))}</div></div>`
    : "";
  const card = on ? cardHtml(on.card, ru, "about", (url) => url) + facts : `<div class="ss-text"><p>${esc(t("ui.user.hint"))}</p></div>`;
  const dis = (cond: boolean) => (cond ? " disabled" : "");
  const two = !!on && on.card.sideKeys.length === 2;
  return `<div class="ss-panel us-panel" role="dialog" aria-label="${esc(t("ui.user.title"))}">
    <h2 class="sd-head">${esc(t("ui.user.title"))}</h2>
    <div class="ss-list">
      <div class="ss-head"><span>${esc(t("ui.ss.col_name"))}</span><span>${esc(t("ui.ss.col_date"))}</span></div>
      <div class="ss-rows" role="listbox">${list}${empty}${filler}</div>
    </div>
    <div class="ss-card">${card}</div>
    <div class="ss-note us-note" id="us-note">${noteHtml(note, ru)}</div>
    <div class="ss-buttons us-buttons">
      <button type="button" id="us-vs-ai"${dis(busy || !two)}>${esc(t("ui.user.vs_ai"))}</button>
      <button type="button" id="us-hotseat"${dis(busy || !on)}>${esc(t("ui.user.hotseat"))}</button>
      <button type="button" id="us-delete"${dis(busy || !on)}>${esc(t("ui.user.delete"))}</button>
      <button type="button" id="us-install"${dis(busy)}>${esc(t("ui.user.install"))}</button>
      <button type="button" id="us-back" class="ss-cancel"${dis(busy)}>${esc(t("ui.user.back"))}</button>
    </div>
    <input type="file" id="us-file" accept=".zip,application/zip" hidden>
  </div>`;
}

/**
 * Stage 6: the rows of «Пользовательские» from the stored records (no
 * unpacking), newest install first; a card's id is the reference
 * `user:<id>`, its `image` the URL of its picture (`userPicture`;
 * `illustration` — the URL of a briefing illustration this build has, else
 * null). A record that no longer reads is left out.
 */
export function userRows(metas: UserMeta[], common: Locale, lang: Lang, suddenDeath: number, flagBook: FlagBook = {}, illustration: (id: string) => string | null = () => null): UserRow[] {
  const rows: UserRow[] = [];
  for (const m of sortUser(metas)) {
    try {
      const own = mergeLocale(m.texts.ru ?? {}, lang === "ru" ? null : (m.texts[lang] ?? null));
      let texts: Locale;
      try {
        texts = withScenarioTexts(common, own, m.id);
      } catch {
        // A key of a later build's common texts: the scenario's own text wins on its card.
        texts = { ...common, ...own };
      }
      const card = scenarioCard(m.id, m.scenario, m.briefing, texts, suddenDeath, flagBook);
      rows.push({ card: { ...card, id: userRef(m.id), image: userPicture(m, illustration) }, version: m.packageVersion, installed: m.installed });
    } catch (e) {
      console.warn(`[menu] user scenario ${m.id}: ${String(e)}`);
    }
  }
  return rows;
}
