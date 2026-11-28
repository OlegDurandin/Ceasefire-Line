// «Выбор стороны», as in Strategic Command (single player only): radio rows
// per side with the round flag badge, a monitor icon by the side the
// computer plays; on the right «Сложность» with ▲ ▼ over the AI's MPP
// income bonus (GDD section 16, R-ECO-01 `income_bonus_pct`); «ОК».

import { fill, type Locale } from "../history";
import { flagSvg, plainFlag, type FlagSpec } from "../render/flag";
import { icon } from "./icons";
import { esc, type ScenarioCard } from "./scenario-screen";

/** The AI's income bonus levels, percent (weaker → stronger). */
export const DIFFICULTY: readonly number[] = [-20, -10, 0, 10, 25, 50];
/** Locale keys `ui.diff.<name>` of the levels above. */
const DIFFICULTY_NAMES = ["very_easy", "easy", "normal", "hard", "very_hard", "impossible"];
export const DEFAULT_DIFFICULTY = 0;

/** ▲ (−1, easier) / ▼ (+1, harder): the neighbouring level, stopping at the ends. */
export function stepDifficulty(pct: number, dir: -1 | 1): number {
  const i = DIFFICULTY.indexOf(pct);
  const at = i < 0 ? DIFFICULTY.indexOf(DEFAULT_DIFFICULTY) : i;
  return DIFFICULTY[Math.min(DIFFICULTY.length - 1, Math.max(0, at + dir))]!;
}

/** «+10%», «0%», «−20%» (a real minus sign). */
export function formatPct(pct: number): string {
  return pct > 0 ? `+${pct}%` : pct < 0 ? `−${-pct}%` : "0%";
}

/** «Трудная (+10%)»; a level outside the list — just the percent. */
export function difficultyLabel(pct: number, ru: Locale): string {
  const i = DIFFICULTY.indexOf(pct);
  if (i < 0) return formatPct(pct);
  return fill(ru["ui.diff.label"] ?? "{name} ({pct})", { name: ru[`ui.diff.${DIFFICULTY_NAMES[i]}`] ?? DIFFICULTY_NAMES[i]!, pct: formatPct(pct) });
}

/** A round flag badge (the flag stretched into a circle); a plain disc of the side colour without a flag. */
export function flagBadge(flag: FlagSpec | null | undefined, color = "#8a8478", size = 26): string {
  const f = flag ?? plainFlag(color);
  return `<span class="flag-badge" style="width:${size}px;height:${size}px">${flagSvg(f, 30, 30)}</span>`;
}

/** The dialog for `card`: `side` — the player's side key, `pct` — the AI's bonus. */
export function sideScreenHtml(card: ScenarioCard, side: string, pct: number, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const name = (k: string) => ru[`side.${k}`] ?? k;
  const rows = card.sideKeys
    .map((k, i) => {
      const on = k === side;
      const ai = !on;
      return `<button type="button" class="sd-row${on ? " on" : ""}" data-side="${esc(k)}" role="radio" aria-checked="${on}">
        <span class="sd-radio"></span><span class="sd-name">${esc(name(k))}</span>
        ${flagBadge(card.sideFlags?.[i], card.sideColors?.[i])}
        <span class="sd-ai"${ai ? ` title="${esc(t("ui.side.ai"))}"` : ""}>${ai ? icon("monitor", 20) : ""}</span></button>`;
    })
    .join("");
  const i = DIFFICULTY.indexOf(pct);
  return `<div class="sd-panel" role="dialog" aria-label="${esc(t("ui.side.title"))}">
    <h2 class="sd-head">${esc(t("ui.side.title"))}</h2>
    <div class="sd-body">
      <div class="sd-sides">
        <div class="sd-title">${esc(fill(t("ui.side.choose"), { side: name(card.sideKeys[0] ?? "") }))}</div>
        <div role="radiogroup">${rows}</div>
      </div>
      <div class="sd-diff">
        <div class="sd-title">${esc(t("ui.side.difficulty"))}</div>
        <div class="sd-pick"><div class="sd-level" id="sd-level">${esc(difficultyLabel(pct, ru))}</div>
          <div class="op-arrows"><button type="button" data-diff="-1" aria-label="${esc(t("ui.opt.prev"))}"${i <= 0 ? " disabled" : ""}>▲</button><button type="button" data-diff="1" aria-label="${esc(t("ui.opt.next"))}"${i >= DIFFICULTY.length - 1 ? " disabled" : ""}>▼</button></div></div>
        <div class="sd-note">${esc(fill(t("ui.side.bonus_note"), { pct: formatPct(pct) }))}</div>
      </div>
    </div>
    <div class="ss-buttons sd-buttons"><button type="button" id="sd-ok">${esc(t("ui.side.ok"))}</button><button type="button" id="sd-cancel" class="ss-cancel">${esc(t("ui.ss.cancel"))}</button></div>
  </div>`;
}
