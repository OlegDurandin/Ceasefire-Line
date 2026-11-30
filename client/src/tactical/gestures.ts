// T-UI-02 with a mouse (T2: the desktop window in portrait size): a click is
// a tap, a second click on the same hex or target confirms, a long press or
// the right button opens the card. Pure state machine: the screen asks it
// what a tap means and gets a new selection and, on confirmation, a command.

import { offsetToAxial } from "../hex";
import type { CallKind, MoveView, SupportCall, TacCommand, TargetView } from "./types";

export type Pending =
  | { kind: "move"; col: number; row: number; path: [number, number][] }
  | { kind: "fire"; target: number; assault: boolean }
  | { kind: "support"; call: SupportCall; col: number; row: number };

export interface Selection {
  unit: number | null;
  pending: Pending | null;
  /** A support button was pressed: the next taps pick its target. */
  supportMode: CallKind | null;
  /** A confirmed call, sent with the unit's next action (T-TURN-02: before the action, once per activation). */
  support: SupportCall | null;
}

export const EMPTY: Selection = { unit: null, pending: null, supportMode: null, support: null };

/** What is under the tap. */
export interface Hit {
  col: number;
  row: number;
  /** A unit drawn there (own or a visible enemy). */
  unit: number | null;
  own: boolean;
}

/** What the selected unit may do (from the WASM bridge). */
export interface Options {
  /** Own units that can still act this turn. */
  ready: (id: number) => boolean;
  moves: MoveView[];
  targets: TargetView[];
}

export interface TapResult {
  sel: Selection;
  command: TacCommand | null;
}

const axial = (c: number, r: number) => offsetToAxial({ col: c, row: r });

function supportCall(kind: CallKind, hit: Hit): SupportCall | null {
  if (kind === "air") return hit.unit !== null && !hit.own ? { kind: "air", target: hit.unit } : null;
  return { kind, hex: axial(hit.col, hit.row) };
}

function sameCall(a: SupportCall, b: SupportCall): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** The meaning of a tap (T-UI-02). */
export function tap(sel: Selection, hit: Hit, opt: Options): TapResult {
  // Picking a support target: first tap shows it, the second confirms.
  if (sel.supportMode && sel.unit !== null) {
    const call = supportCall(sel.supportMode, hit);
    if (!call) return { sel, command: null };
    if (sel.pending?.kind === "support" && sameCall(sel.pending.call, call)) {
      return { sel: { ...sel, pending: null, supportMode: null, support: call }, command: null };
    }
    return { sel: { ...sel, pending: { kind: "support", call, col: hit.col, row: hit.row } }, command: null };
  }
  // An own ready unit: select it (a call already chosen goes with the new unit too).
  if (hit.unit !== null && hit.own) {
    if (hit.unit === sel.unit) return { sel: { ...sel, pending: null }, command: null };
    if (!opt.ready(hit.unit)) return { sel: { ...EMPTY }, command: null };
    return { sel: { ...EMPTY, unit: hit.unit, support: sel.support }, command: null };
  }
  if (sel.unit === null) return { sel, command: null };
  const unit = sel.unit;
  // An enemy target: forecast, then fire or assault.
  if (hit.unit !== null && !hit.own) {
    const t = opt.targets.find((x) => x.id === hit.unit);
    if (!t) return { sel: { ...sel, pending: null }, command: null };
    if (sel.pending?.kind === "fire" && sel.pending.target === t.id) {
      const action = sel.pending.assault ? ({ kind: "assault", target: t.id } as const) : ({ kind: "fire", target: t.id } as const);
      return { sel: { ...EMPTY }, command: { type: "act", unit, support: sel.support, action } };
    }
    return { sel: { ...sel, pending: { kind: "fire", target: t.id, assault: !t.fire && t.assault } }, command: null };
  }
  // A hex the unit can reach: the path, then the move.
  const m = opt.moves.find((x) => x.col === hit.col && x.row === hit.row);
  if (!m) return { sel: { ...sel, pending: null }, command: null };
  if (sel.pending?.kind === "move" && sel.pending.col === m.col && sel.pending.row === m.row) {
    const path = m.path.map(([c, r]) => axial(c, r));
    return { sel: { ...EMPTY }, command: { type: "act", unit, support: sel.support, action: { kind: "move", path } } };
  }
  return { sel: { ...sel, pending: { kind: "move", col: m.col, row: m.row, path: m.path } }, command: null };
}

/** Switch a pending fire between fire and assault (both possible). */
export function toggleAssault(sel: Selection, targets: TargetView[]): Selection {
  if (sel.pending?.kind !== "fire") return sel;
  const target = sel.pending.target;
  const t = targets.find((x) => x.id === target);
  if (!t) return sel;
  const assault = !sel.pending.assault;
  if ((assault && !t.assault) || (!assault && !t.fire)) return sel;
  return { ...sel, pending: { kind: "fire", target, assault } };
}

/** An action from the sheet's buttons (no target): overwatch, dig in, wait. */
export function simpleAction(sel: Selection, kind: "overwatch" | "entrench" | "wait"): TacCommand | null {
  if (sel.unit === null) return null;
  return { type: "act", unit: sel.unit, support: sel.support, action: { kind } };
}

/** Swipe down / Esc: cancel the pending step, then the support mode, then the selection. */
export function cancel(sel: Selection): Selection {
  if (sel.pending) return { ...sel, pending: null };
  if (sel.supportMode) return { ...sel, supportMode: null };
  if (sel.support) return { ...sel, support: null };
  return { ...EMPTY };
}

/** A press longer than this is a long press (card), ms. */
export const LONG_PRESS_MS = 450;
