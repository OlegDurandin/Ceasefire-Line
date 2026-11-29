// R-EVT-02 «Решения» (GDD R-UI-04, stage 4b): the side's decisions — title,
// text, the window of turns, the cost (NM, MPP, ceasefire shift), the state
// (available / taken / not yet / expired, the reason in a tooltip) and
// «Принять» with a confirmation. The core says whether a decision can be
// taken now (`blocked`); the window is checked here too, so the player's
// decisions read right during the other side's phase as well.

import { attrText } from "../explain";
import { fill, type Locale } from "../history";

/** The core's `DecisionError` (snake_case). */
export type DecisionBlock = "unknown" | "not_your_phase" | "taken" | "not_yet" | "expired" | "not_enough_mpp";

/** WASM `state().decisions[]`. */
export interface DecisionView {
  id: string;
  side: number;
  /** Locale keys (a missing key shows as it is). */
  title: string;
  text: string;
  from_turn: number;
  until_turn: number | null;
  cost: { nm: number; mpp: number; last_turn_shift: number };
  taken: boolean;
  blocked: DecisionBlock | null;
  /** Effects as in events.json (for the «Эффект» line), when the client knows them. */
  effects?: Record<string, unknown>[];
}

export type DecisionState = "available" | "taken" | "not_yet" | "expired" | "unaffordable" | "waiting";

/** The state of `d` on `turn` and why it cannot be taken (a locale string), null when it can. */
export function decisionState(d: DecisionView, turn: number, mpp: number, ru: Locale): { state: DecisionState; reason: string | null } {
  const t = (k: string) => ru[k] ?? k;
  if (d.taken || d.blocked === "taken") return { state: "taken", reason: t("ui.dec.reason.taken") };
  if (turn < d.from_turn || d.blocked === "not_yet") return { state: "not_yet", reason: fill(t("ui.dec.reason.not_yet"), { from: d.from_turn }) };
  if ((d.until_turn !== null && turn > d.until_turn) || d.blocked === "expired") return { state: "expired", reason: fill(t("ui.dec.reason.expired"), { until: d.until_turn ?? turn }) };
  if (d.blocked === "not_enough_mpp") return { state: "unaffordable", reason: fill(t("ui.dec.reason.not_enough_mpp"), { mpp: d.cost.mpp, have: mpp }) };
  if (d.blocked) return { state: "waiting", reason: t("ui.dec.reason.not_your_phase") };
  return { state: "available", reason: null };
}

/** «Ходы 3–8» / «С хода 3». */
export function windowLine(d: DecisionView, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  return d.until_turn === null ? fill(t("ui.dec.window_from"), { from: d.from_turn }) : fill(t("ui.dec.window_range"), { from: d.from_turn, until: d.until_turn });
}

/** «NM −5, 10 MPP, перемирие на 1 ход раньше»; nothing — «без цены». */
export function costLine(c: DecisionView["cost"], ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const parts: string[] = [];
  if (c.nm) parts.push(fill(t("ui.dec.cost_nm"), { n: c.nm }));
  if (c.mpp) parts.push(fill(t("ui.dec.cost_mpp"), { n: c.mpp }));
  if (c.last_turn_shift < 0) parts.push(fill(t("ui.dec.cost_earlier"), { n: -c.last_turn_shift }));
  if (c.last_turn_shift > 0) parts.push(fill(t("ui.dec.cost_later"), { n: c.last_turn_shift }));
  return parts.length ? parts.join(", ") : t("ui.dec.cost_none");
}

export interface DecisionsInput {
  decisions: DecisionView[];
  /** The side whose decisions are listed (hotseat: the active one; vs AI: the player's). */
  side: number;
  sideName: string;
  turn: number;
  mpp: number;
  /** The decision waiting for «Принять» to be confirmed. */
  confirming: string | null;
  /** The «Эффект» line of a decision's effects (history.ts `effectLine`). */
  effect?: (d: DecisionView) => string | null;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** The panel's markup. Buttons: `data-dec-take`, `data-dec-yes`, `data-dec-no` carry the decision id. */
export function decisionsHtml(x: DecisionsInput, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const mine = x.decisions.filter((d) => d.side === x.side);
  const head = `<b>${esc(t("ui.decisions"))}</b> · ${esc(x.sideName)}`;
  if (!mine.length) return `${head}<p class="muted">${esc(t("ui.dec.none"))}</p>`;
  const rows = mine
    .map((d) => {
      const { state, reason } = decisionState(d, x.turn, x.mpp, ru);
      const title = t(d.title);
      const cost = costLine(d.cost, ru);
      const effect = x.effect?.(d) ?? null;
      const badge = `<span class="dec-state dec-${state}"${reason ? ` title="${attrText(reason)}"` : ""}>${esc(t(`ui.dec.state.${state}`))}</span>`;
      let action = "";
      if (state === "available" && x.confirming === d.id) {
        action = `<div class="dec-confirm" role="alertdialog" aria-label="${attrText(title)}"><span>${esc(fill(t("ui.dec.confirm"), { title, cost }))}</span>
          <button type="button" class="dec-yes" data-dec-yes="${esc(d.id)}">${esc(t("ui.dec.yes"))}</button><button type="button" class="dec-no" data-dec-no="${esc(d.id)}">${esc(t("ui.dec.no"))}</button></div>`;
      } else if (state !== "taken" && state !== "expired") {
        const off = state !== "available";
        action = `<button type="button" class="dec-take" data-dec-take="${esc(d.id)}"${off ? ` disabled title="${attrText(reason ?? "")}"` : ""}>${esc(t("ui.dec.take"))}</button>`;
      }
      return `<li class="dec dec-${state}" data-decision="${esc(d.id)}">
        <div class="dec-head"><span class="dec-title">${esc(title)}</span>${badge}</div>
        <div class="dec-text">${esc(t(d.text))}</div>
        <div class="dec-facts"><span title="${attrText(t("ui.dec.window_tip"))}">${esc(windowLine(d, ru))}</span> · <span title="${attrText(t("ui.dec.cost_tip"))}">${esc(t("ui.dec.cost"))}: ${esc(cost)}</span></div>
        ${effect ? `<div class="dec-effect">${esc(t("ui.game_effect"))}: ${esc(effect)}</div>` : ""}
        ${action}</li>`;
    })
    .join("");
  return `${head}<ul class="decisions">${rows}</ul>`;
}
