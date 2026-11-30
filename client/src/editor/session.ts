// R-UI-01: the editor's unsaved documents in sessionStorage — they survive a
// play test (the game page reads them) and the way back to the editor.

import type { MapDoc, ScenarioDoc } from "./model";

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
    return d.map && d.scn && Array.isArray(d.scn.units) && Array.isArray(d.map.terrain) ? { map: d.map, scn: d.scn } : null;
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

/** URL parameters of a play test: a new hotseat game of the edited scenario. */
export const playtestParams = (id: string): Record<string, string> => ({ scenario: id, vs: "hotseat", playtest: "1" });

/** The documents a play test runs on: the editor's unsaved ones, else the files. */
export function playtestDocs(store: Store, id: string, files: { scenario: string; map: string }): { scenario: string; map: string; edited: boolean } {
  const s = readSession(store, id);
  return s ? { scenario: JSON.stringify(s.scn), map: JSON.stringify(s.map), edited: true } : { ...files, edited: false };
}
