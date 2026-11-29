// Main menu on the title backdrop, as in Strategic Command («SINGLE PLAYER /
// HOTSEAT / LOAD GAME / SETTINGS»): big serif items under the logo, ↑ ↓ and
// Enter. In the bottom right corner, as in SC: the language flags (a click
// switches the language), the version with the build's commit and the link
// «Титры» (designer, 2026-11-29). What each item opens is wired in start.ts.

import type { Locale } from "../history";
import { esc } from "./scenario-screen";

export const MENU_ITEMS = ["single", "hotseat", "academy", "tutorial", "load", "options", "editor"] as const;
/** The list's items and «Титры» (the link in the corner). */
export type MenuItem = (typeof MENU_ITEMS)[number] | "credits";

/** The items shown: the map editor saves through the dev server only, so a published build has none. */
export function menuItems(dev: boolean): MenuItem[] {
  return MENU_ITEMS.filter((i) => dev || i !== "editor");
}

/** Russian tricolour, 3:2. */
const FLAG_RU = `<svg viewBox="0 0 9 6" width="27" height="18" aria-hidden="true"><rect width="9" height="2" fill="#fff"/><rect y="2" width="9" height="2" fill="#0039a6"/><rect y="4" width="9" height="2" fill="#d52b1e"/></svg>`;
/** The Union Flag (2:1, drawn into the same box as the other flags). */
const FLAG_EN = `<svg viewBox="0 0 60 30" width="27" height="18" preserveAspectRatio="none" aria-hidden="true"><clipPath id="mm-uk-c"><path d="M30,15h30v15zv15h-30zh-30v-15zv-15h30z"/></clipPath><rect width="60" height="30" fill="#012169"/><path d="M0,0 60,30M60,0 0,30" stroke="#fff" stroke-width="6"/><path d="M0,0 60,30M60,0 0,30" clip-path="url(#mm-uk-c)" stroke="#c8102e" stroke-width="4"/><path d="M30,0v30M0,15h60" stroke="#fff" stroke-width="10"/><path d="M30,0v30M0,15h60" stroke="#c8102e" stroke-width="6"/></svg>`;
const FLAGS: Record<string, string> = { ru: FLAG_RU, en: FLAG_EN };

/** «v0.4.0 · 1a2b3c4» — the package version and the build's commit. */
export function versionLine(version: string, commit: string): string {
  return `v${version} · ${commit}`;
}

/** The bottom right corner: language flags (the current one marked), the version, «Титры». */
export function menuCornerHtml(ru: Locale, langs: readonly string[], current: string, version: string): string {
  const flags = langs
    .map((l) => {
      const name = ru[`ui.lang.${l}`] ?? l;
      return `<button type="button" class="mm-flag${l === current ? " on" : ""}" data-lang="${esc(l)}" title="${esc(name)}" aria-label="${esc(name)}" aria-pressed="${l === current}">${FLAGS[l] ?? esc(l)}</button>`;
    })
    .join("");
  return `<div class="mm-corner"><div class="mm-flags">${flags}</div><div class="mm-version">${esc(version)}</div><button type="button" class="mm-credits" id="mm-credits" data-item="credits">${esc(ru["ui.mm.credits"] ?? "credits")}</button></div>`;
}

/** ↑ / ↓: the previous / next item, wrapping around. */
export function stepMenu(now: MenuItem, dir: -1 | 1, items: readonly MenuItem[] = MENU_ITEMS): MenuItem {
  const i = Math.max(0, items.indexOf(now));
  return items[(i + dir + items.length) % items.length]!;
}

/** The logo «CEASEFIRE LINE» with its subtitle. */
export function logoHtml(ru: Locale): string {
  return `<div class="title-logo"><div class="title-name">${esc(ru["ui.title"] ?? "Ceasefire Line")}</div><div class="title-sub">${esc(ru["ui.title_sub"] ?? "")}</div></div>`;
}

/** The menu: one button per item, the keyboard's item marked. */
export function mainMenuHtml(selected: MenuItem, ru: Locale, shown: readonly MenuItem[] = MENU_ITEMS): string {
  const items = shown.map(
    (id) => `<button type="button" class="mm-item${id === selected ? " on" : ""}" id="mm-${id}" data-item="${id}">${esc(ru[`ui.mm.${id}`] ?? id)}</button>`,
  ).join("");
  return `<nav class="main-menu" aria-label="${esc(ru["ui.mm.label"] ?? "")}">${items}</nav>`;
}

/**
 * «Титры и источники данных»: what the map data licences require (GDD
 * R-UI-01). The mandatory notices come verbatim from data/credits.json
 * (Copernicus WorldDEM-30 notice and disclaimer, OpenStreetMap ODbL); the
 * explanations around them are locale keys `ui.credits.*`.
 */
export function creditsHtml(ru: Locale, notices: readonly string[]): string {
  const t = (k: string) => ru[k] ?? k;
  const para = (k: string) => `<p>${esc(t(k))}</p>`;
  return `<div class="cr-panel" role="dialog" aria-label="${esc(t("ui.credits.title"))}">
    <h2>${esc(t("ui.credits.title"))}</h2>
    ${para("ui.credits.game")}
    <h3>${esc(t("ui.credits.maps"))}</h3>
    ${para("ui.credits.osm")}
    ${para("ui.credits.dem")}
    ${para("ui.credits.dem_no_endorsement")}
    ${para("ui.credits.fictional")}
    <h3>${esc(t("ui.credits.notices"))}</h3>
    ${notices.map((n) => `<blockquote lang="en">${esc(n)}</blockquote>`).join("")}
    <div class="ss-buttons"><button type="button" id="cr-back" class="ss-cancel">${esc(t("ui.credits.back"))}</button></div>
  </div>`;
}
