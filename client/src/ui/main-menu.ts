// Main menu on the title backdrop, as in Strategic Command («SINGLE PLAYER /
// HOTSEAT / LOAD GAME / SETTINGS»): big serif items under the logo, ↑ ↓ and
// Enter. What each item opens is wired in start.ts.

import type { Locale } from "../history";
import { esc } from "./scenario-screen";

export const MENU_ITEMS = ["single", "hotseat", "tutorial", "load", "options", "editor"] as const;
export type MenuItem = (typeof MENU_ITEMS)[number];

/** ↑ / ↓: the previous / next item, wrapping around. */
export function stepMenu(now: MenuItem, dir: -1 | 1): MenuItem {
  const i = MENU_ITEMS.indexOf(now);
  return MENU_ITEMS[(i + dir + MENU_ITEMS.length) % MENU_ITEMS.length]!;
}

/** The logo «CEASEFIRE LINE» with its subtitle. */
export function logoHtml(ru: Locale): string {
  return `<div class="title-logo"><div class="title-name">${esc(ru["ui.title"] ?? "Ceasefire Line")}</div><div class="title-sub">${esc(ru["ui.title_sub"] ?? "")}</div></div>`;
}

/** The menu: one button per item, the keyboard's item marked. */
export function mainMenuHtml(selected: MenuItem, ru: Locale): string {
  const items = MENU_ITEMS.map(
    (id) => `<button type="button" class="mm-item${id === selected ? " on" : ""}" id="mm-${id}" data-item="${id}">${esc(ru[`ui.mm.${id}`] ?? id)}</button>`,
  ).join("");
  return `<nav class="main-menu" aria-label="${esc(ru["ui.mm.label"] ?? "")}">${items}</nav>`;
}
