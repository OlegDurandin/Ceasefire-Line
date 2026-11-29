// Main menu on the title backdrop, as in Strategic Command («SINGLE PLAYER /
// HOTSEAT / LOAD GAME / SETTINGS»): big serif items under the logo, ↑ ↓ and
// Enter. What each item opens is wired in start.ts.

import type { Locale } from "../history";
import { esc } from "./scenario-screen";

export const MENU_ITEMS = ["single", "hotseat", "tutorial", "load", "options", "credits", "editor"] as const;
export type MenuItem = (typeof MENU_ITEMS)[number];

/** The items shown: the map editor saves through the dev server only, so a published build has none. */
export function menuItems(dev: boolean): MenuItem[] {
  return MENU_ITEMS.filter((i) => dev || i !== "editor");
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
