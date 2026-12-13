// «Загрузить игру»: the autosaves in browser storage (`cl.save.<scenario>`,
// one per scenario, R-UI-05) — scenario, turn, side to move, mode. A click
// resumes the game (start.ts navigates to `?scenario=<id>&resume=1`).

import { fill, type Locale } from "../history";
import { decodeSave } from "../save";
import { userIdOf } from "../user-scenarios";
import { esc, type ScenarioCard } from "./scenario-screen";
import { difficultyLabel, formatPct, type DifficultyRules } from "./side-screen";

export const SAVE_PREFIX = "cl.save.";

/** One row of the list. */
export interface SavedGame {
  id: string;
  name: string;
  /** null — an older save without `meta`. */
  turn: number | null;
  /** Name of the side to move, or null. */
  side: string | null;
  mode: string;
}

/** The saves found in `storage` (no storage — none), in the scenario list's order; `difficulty` names the levels. */
export function listSaves(storage: () => Storage, cards: ScenarioCard[], ru: Locale, difficulty: DifficultyRules | null = null): SavedGame[] {
  const t = (k: string) => ru[k] ?? k;
  const found: [string, string][] = [];
  try {
    const s = storage();
    for (let i = 0; i < s.length; i++) {
      const key = s.key(i);
      if (!key?.startsWith(SAVE_PREFIX)) continue;
      const text = s.getItem(key);
      if (text) found.push([key.slice(SAVE_PREFIX.length), text]);
    }
  } catch {
    return [];
  }
  const order = (id: string) => {
    const i = cards.findIndex((c) => c.id === id);
    return i < 0 ? cards.length : i;
  };
  return found
    .map(([id, text]): SavedGame | null => {
      const save = decodeSave(text);
      if (!save || !save.commands.length) return null;
      const card = cards.find((c) => c.id === id);
      const keys = card?.sideKeys ?? [];
      const sideName = (n: number) => {
        const k = keys[n];
        return k ? (ru[`side.${k}`] ?? k) : String(n);
      };
      // GDD section 16: the level («Ветеран (+50%)»); a save before the levels — its MPP bonus.
      const level = difficulty?.levels.find((l) => l.id === save.difficulty.level);
      const diff = level ? difficultyLabel(level, ru) : save.aiBonus !== 0 ? fill(t("ui.diff.mpp"), { pct: formatPct(save.aiBonus) }) : null;
      const mode =
        save.ai === null
          ? t("ui.load.hotseat")
          : diff
            ? fill(t("ui.load.vs_ai_bonus"), { side: sideName(1 - save.ai), difficulty: diff })
            : fill(t("ui.load.vs_ai"), { side: sideName(1 - save.ai) });
      // Stage 6: a save of a user scenario that is not installed (left from before 2026-12-13, when deleting a package
      // began to delete its saves, or copied in) says so; the game explains on a click.
      const user = userIdOf(id);
      const name = card?.name ?? (user ? fill(t("ui.user.not_installed"), { id: user }) : (ru[`scenario.${id}.name`] ?? id));
      return { id, name, turn: save.meta?.turn ?? null, side: save.meta ? sideName(save.meta.side) : null, mode };
    })
    .filter((g): g is SavedGame => g !== null)
    .sort((a, b) => order(a.id) - order(b.id) || a.id.localeCompare(b.id));
}

/** The dialog: a table of saves (each row loads), «Отмена». */
export function loadScreenHtml(saves: SavedGame[], selected: string | null, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const rows = saves
    .map((g) => {
      const on = g.id === selected;
      return `<button type="button" class="ss-row ld-row${on ? " on" : ""}" data-load="${esc(g.id)}" role="option" aria-selected="${on}">
      <span class="ss-name">${esc(g.name)}</span><span>${g.turn ?? "—"}</span><span>${esc(g.side ?? "—")}</span><span>${esc(g.mode)}</span></button>`;
    })
    .join("");
  const empty = saves.length ? "" : `<div class="ld-none">${esc(t("ui.load.none"))}</div>`;
  const filler = `<div class="ss-empty"></div>`.repeat(Math.max(0, 6 - saves.length - (saves.length ? 0 : 1)));
  return `<div class="ss-panel ld-panel" role="dialog" aria-label="${esc(t("ui.load.title"))}">
    <h2 class="sd-head">${esc(t("ui.load.title"))}</h2>
    <div class="ss-list">
      <div class="ss-head ld-head"><span>${esc(t("ui.load.col_scenario"))}</span><span>${esc(t("ui.load.col_turn"))}</span><span>${esc(t("ui.load.col_side"))}</span><span>${esc(t("ui.load.col_mode"))}</span></div>
      <div class="ss-rows" role="listbox">${rows}${empty}${filler}</div>
    </div>
    <div class="ss-buttons"><button type="button" id="ld-cancel" class="ss-cancel">${esc(t("ui.ss.cancel"))}</button></div>
  </div>`;
}
