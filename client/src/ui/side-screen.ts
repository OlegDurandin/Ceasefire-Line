// «Выбор стороны», as in Strategic Command (single player only): radio rows
// per side with the round flag badge, a monitor icon by the side the
// computer plays; on the right «Сложность» with ▲ ▼ over SC's five levels
// (GDD section 16, designer 2026-11-29): the level's name, SC's percentage
// and a line of the computer's bonuses (rules.json `difficulty`); «ОК».

import { fill, type Locale } from "../history";
import { flagSvg, plainFlag, type FlagSpec } from "../render/flag";
import { icon } from "./icons";
import { esc, type ScenarioCard } from "./scenario-screen";

/** One level of rules.json `difficulty.levels` (the core's `DifficultyLevel`). */
export interface DifficultyLevel {
  id: string;
  /** SC's percentage beside the name (display only). */
  sc_pct: number;
  income_bonus_pct: number;
  exp_bonus: number;
  /** R-MODE-02: stars for the player's units (level 1); absent in old data. */
  player_exp_bonus?: number;
  spotting_bonus: number;
  /** R-MODE-02 (GDD rev 264): the AI's readiness, percentage points; absent — none. */
  readiness_bonus_pct?: number;
  /** R-MODE-02 (GDD rev 264): `attack.nm_weight` of the AI on this level; absent — data/ai.json. */
  ai_nm_weight?: number;
}

type DifficultyBonusOverride = Partial<Pick<DifficultyLevel,
  "income_bonus_pct" | "readiness_bonus_pct" | "exp_bonus" | "player_exp_bonus"
>>;

/** R-MODE-02: scenario.json replacements, by AI side and level. */
export type DifficultyOverrides = Record<number, Record<string, DifficultyBonusOverride>>;

export function difficultyForSide(level: DifficultyLevel, overrides: DifficultyOverrides | undefined, aiSide: number): DifficultyLevel {
  const fields = overrides?.[aiSide]?.[level.id];
  if (!fields) return level;
  return {
    ...level,
    income_bonus_pct: fields.income_bonus_pct ?? level.income_bonus_pct,
    readiness_bonus_pct: fields.readiness_bonus_pct ?? level.readiness_bonus_pct,
    exp_bonus: fields.exp_bonus ?? level.exp_bonus,
    player_exp_bonus: fields.player_exp_bonus ?? level.player_exp_bonus,
  };
}

/**
 * R-MODE-02, GDD section 16 (rev 265): an MPP or readiness penalty (levels
 * 1–2) times the AI side's scenario `difficulty_scale_easy`, its magnitude
 * rounded half up as the core does (`scaled_penalty`); zero and positive
 * bonuses (levels 4–5) stay.
 */
export function scaledBonus(bonus: number, scale = 1): number {
  if (bonus >= 0) return bonus;
  const pct = Math.round(scale * 100);
  return Math.max(-100, -Math.floor((-bonus * pct + 50) / 100));
}

/** «+10», «−10» (a real minus sign). */
function formatSigned(n: number): string {
  return n > 0 ? `+${n}` : n < 0 ? `−${-n}` : "0";
}

/**
 * R-AI-01, R-MODE-02: data/ai.json with the level's `ai_nm_weight` for the
 * AI (the AI object plays only the AI's side); unchanged without one.
 */
export function aiParamsFor(aiJson: string, level: DifficultyLevel | null): string {
  if (level?.ai_nm_weight === undefined) return aiJson;
  const v = JSON.parse(aiJson) as { attack: Record<string, unknown> };
  v.attack.nm_weight = level.ai_nm_weight;
  return JSON.stringify(v);
}

/** rules.json `difficulty`. */
export interface DifficultyRules {
  default: string;
  levels: DifficultyLevel[];
}

/** ▲ (−1, easier) / ▼ (+1, harder): the neighbouring level's id, stopping at the ends. */
export function stepDifficulty(d: DifficultyRules, id: string, dir: -1 | 1): string {
  const ids = d.levels.map((l) => l.id);
  const i = ids.indexOf(id);
  const at = i < 0 ? Math.max(0, ids.indexOf(d.default)) : i;
  return ids[Math.min(ids.length - 1, Math.max(0, at + dir))] ?? id;
}

/** The level of `id`, else the default one. */
export function difficultyLevel(d: DifficultyRules, id: string | null | undefined): DifficultyLevel {
  return d.levels.find((l) => l.id === id) ?? d.levels.find((l) => l.id === d.default) ?? d.levels[0]!;
}

/**
 * The old `&bonus=N` of the address (the MPP bonus before 2026-11-29): the
 * level with the nearest income bonus (the weaker one on a tie); null when
 * it is not a number.
 */
export function levelForOldBonus(d: DifficultyRules, bonus: string | null): string | null {
  const n = Number(bonus);
  if (bonus === null || bonus === "" || !Number.isFinite(n)) return null;
  let best: DifficultyLevel | null = null;
  for (const l of d.levels) if (!best || Math.abs(l.income_bonus_pct - n) < Math.abs(best.income_bonus_pct - n)) best = l;
  return best?.id ?? null;
}

/** «+10%», «0%», «−20%» (a real minus sign). */
export function formatPct(pct: number): string {
  return pct > 0 ? `+${pct}%` : pct < 0 ? `−${-pct}%` : "0%";
}

/** «Ветеран (+50%)». */
export function difficultyLabel(level: DifficultyLevel, ru: Locale): string {
  return fill(ru["ui.diff.label"] ?? "{name} ({pct})", { name: ru[`ui.diff.${level.id}`] ?? level.id, pct: formatPct(level.sc_pct) });
}

/**
 * R-MODE-02: «MPP ИИ +10%, опыт ИИ +1, разведка ИИ +1 (с туманом войны)»,
 * «MPP ИИ −20%, опыт ваших юнитов +1»; zero bonuses left out; none — «без бонусов».
 */
export function bonusLine(level: DifficultyLevel, ru: Locale, scale = 1): string {
  const t = (k: string) => ru[k] ?? k;
  const parts: string[] = [];
  const income = scaledBonus(level.income_bonus_pct, scale);
  const readiness = scaledBonus(level.readiness_bonus_pct ?? 0, scale);
  if (income) parts.push(fill(t("ui.diff.mpp"), { pct: formatPct(income) }));
  if (level.exp_bonus) parts.push(fill(t("ui.diff.exp"), { n: level.exp_bonus }));
  if (level.player_exp_bonus) parts.push(fill(t("ui.diff.player_exp"), { n: level.player_exp_bonus }));
  if (readiness) parts.push(fill(t("ui.diff.readiness"), { n: formatSigned(readiness) }));
  if (level.ai_nm_weight !== undefined) parts.push(t("ui.diff.bold"));
  if (level.spotting_bonus) parts.push(fill(t("ui.diff.spotting"), { n: level.spotting_bonus }));
  return parts.length ? parts.join(", ") : t("ui.diff.no_bonus");
}

/** A round flag badge (the flag stretched into a circle); a plain disc of the side colour without a flag. */
export function flagBadge(flag: FlagSpec | null | undefined, color = "#8a8478", size = 26): string {
  const f = flag ?? plainFlag(color);
  return `<span class="flag-badge" style="width:${size}px;height:${size}px">${flagSvg(f, 30, 30)}</span>`;
}

/** The dialog for `card`: `side` — the player's side key, `level` — the difficulty level id. */
export function sideScreenHtml(card: ScenarioCard, side: string, level: string, d: DifficultyRules, ru: Locale): string {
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
  const lv = difficultyLevel(d, level);
  const i = d.levels.indexOf(lv);
  // R-MODE-02: the computer plays the other side of a two-sided scenario; its `difficulty_scale_easy`.
  const me = card.sideKeys.indexOf(side);
  const aiSide = card.sideKeys.length === 2 && me >= 0 ? 1 - me : null;
  const aiScale = aiSide === null ? 1 : card.sideDifficultyScalesEasy?.[aiSide] ?? 1;
  const effective = aiSide === null ? lv : difficultyForSide(lv, card.difficultyOverrides, aiSide);
  return `<div class="sd-panel" role="dialog" aria-label="${esc(t("ui.side.title"))}">
    <h2 class="sd-head">${esc(t("ui.side.title"))}</h2>
    <div class="sd-body">
      <div class="sd-sides">
        <div class="sd-title">${esc(fill(t("ui.side.choose"), { side: name(card.sideKeys[0] ?? "") }))}</div>
        <div role="radiogroup">${rows}</div>
      </div>
      <div class="sd-diff">
        <div class="sd-title">${esc(t("ui.side.difficulty"))}</div>
        <div class="sd-pick"><div class="sd-level" id="sd-level" data-level="${esc(lv.id)}">${esc(difficultyLabel(lv, ru))}</div>
          <div class="op-arrows"><button type="button" data-diff="-1" aria-label="${esc(t("ui.opt.prev"))}"${i <= 0 ? " disabled" : ""}>▲</button><button type="button" data-diff="1" aria-label="${esc(t("ui.opt.next"))}"${i >= d.levels.length - 1 ? " disabled" : ""}>▼</button></div></div>
        <div class="sd-note">${esc(fill(t("ui.side.bonus_note"), { bonuses: bonusLine(effective, ru, aiScale) }))}</div>
      </div>
    </div>
    <div class="ss-buttons sd-buttons"><button type="button" id="sd-ok">${esc(t("ui.side.ok"))}</button><button type="button" id="sd-cancel" class="ss-cancel">${esc(t("ui.ss.cancel"))}</button></div>
  </div>`;
}
