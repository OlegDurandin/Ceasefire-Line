// R-UI-01: the editor's unsaved documents in sessionStorage — they survive a
// play test (the game page reads them) and the way back to the editor.

import type { MapDoc, ScenarioDoc } from "./model";
import type { OwnTexts } from "./briefing";

/** What `sessionStorage` offers; a getter because touching it may throw. */
export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}
export type Store = () => StorageLike;

export interface EditorDocs {
  map: MapDoc;
  scn: ScenarioDoc;
  /** events.json as parsed (stage 6 step 3: saved by the editor too); absent — the scenario has none. */
  events?: unknown;
  /** briefing.json as parsed (its roles follow the sides' keys). */
  briefing?: Record<string, unknown>;
  /** Stage 6 step 6: the scenario's own texts (locale/ru.json, en.json) as parsed; absent — it has none. */
  texts?: OwnTexts;
}

/** Unsaved documents of a scenario in the editor. */
export const sessionKey = (id: string) => `cl.editor.${id}`;
/** The play test's autosave (localStorage): apart from the campaign's `cl.save.*`. */
export const playtestSaveKey = (id: string) => `cl.editor.playtest.${id}`;

export function readSession(store: Store, id: string): EditorDocs | null {
  try {
    const raw = store().getItem(sessionKey(id));
    if (!raw) return null;
    const d = JSON.parse(raw) as Partial<EditorDocs>;
    if (!(d.map && d.scn && Array.isArray(d.scn.units) && Array.isArray(d.map.terrain))) return null;
    return {
      map: d.map,
      scn: d.scn,
      ...(d.events !== undefined ? { events: d.events } : {}),
      ...(d.briefing !== undefined ? { briefing: d.briefing } : {}),
      ...(d.texts?.ru && d.texts.en ? { texts: d.texts } : {}),
    };
  } catch {
    return null;
  }
}

/** `false` when the storage is unavailable or full. */
export function writeSession(store: Store, id: string, docs: EditorDocs): boolean {
  try {
    store().setItem(sessionKey(id), JSON.stringify(docs));
    return true;
  } catch {
    return false;
  }
}

export function clearSession(store: Store, id: string) {
  try {
    store().removeItem(sessionKey(id));
  } catch {
    // no storage: nothing to forget
  }
}

/**
 * URL parameters of a play test: a new hotseat game of the edited scenario;
 * stage 6 step 5 (dev): `turn` (and `side`) — the game starts one phase
 * before that turn's phase (of that side), so ending it fires the event.
 */
export const playtestParams = (id: string, at?: { turn: number; side?: number }): Record<string, string> => ({
  scenario: id,
  vs: "hotseat",
  playtest: "1",
  ...(at ? { turn: String(at.turn), ...(at.side !== undefined ? { side: String(at.side) } : {}) } : {}),
});

/** The play test's target phase from the URL (`turn`, `side`), or null. */
export function playtestTarget(params: URLSearchParams): { turn: number; side?: number } | null {
  const turn = Number(params.get("turn"));
  if (!params.has("turn") || !Number.isInteger(turn) || turn < 1) return null;
  const side = Number(params.get("side"));
  return params.has("side") && Number.isInteger(side) ? { turn, side } : { turn };
}

/**
 * How many phases to end from `now` to stand one phase before the target
 * (turn `turn`, phase of `side` or the turn's first); sides play in `order`.
 * 0 when the target is the next phase or already past.
 */
export function phasesBefore(now: { turn: number; active_side: number }, order: number[], target: { turn: number; side?: number }): number {
  const n = order.length;
  const idx = (turn: number, side: number) => turn * n + Math.max(0, order.indexOf(side));
  const goal = idx(target.turn, target.side ?? order[0] ?? 0);
  return Math.max(0, goal - 1 - idx(now.turn, now.active_side));
}

/** The documents a play test runs on: the editor's unsaved ones (events, briefing and texts when it kept them), else the files. */
export function playtestDocs(store: Store, id: string, files: { scenario: string; map: string }): { scenario: string; map: string; edited: boolean; events?: string; briefing?: string; texts?: OwnTexts } {
  const s = readSession(store, id);
  if (!s) return { ...files, edited: false };
  return {
    scenario: JSON.stringify(s.scn),
    map: JSON.stringify(s.map),
    edited: true,
    ...(s.events !== undefined ? { events: JSON.stringify(s.events) } : {}),
    ...(s.briefing !== undefined ? { briefing: JSON.stringify(s.briefing) } : {}),
    ...(s.texts !== undefined ? { texts: s.texts } : {}),
  };
}
