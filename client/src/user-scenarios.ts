// User scenarios (designer 2026-12-07 and 2026-12-12, stage 6): packages
// (.zip from crates/package) the player installs outside the dev server.
// The archive is checked in WASM by the same code as `sim package verify`
// before it is stored, and again each time the game opens it (the tables of
// a later build may differ).
//
// Storage: the checked archive bytes plus a small record for the menu (the
// package id and revision, the install date, its scenario.json, briefing.json
// and own texts, so the «Пользовательские» list and the side screen need no
// unpacking). The browser keeps them in IndexedDB; the macOS app (Tauri) in
// files of its app data folder (desktop/src-tauri/src/user_scenarios.rs).
//
// Names: user scenarios are a namespace of their own — the game, URLs and
// saves call one `user:<id>` — so a package with the id of a built-in
// scenario (an exported «Голаны-67») installs next to it and never replaces
// it. Within user scenarios an id is unique: installing it again replaces it
// after a question.

import { toBase64 } from "./editor/package";
import { isDesktop } from "./storage";

/** The prefix of a user scenario's reference: `?scenario=user:<id>`, save key `cl.save.user:<id>`. */
export const USER_PREFIX = "user:";

/** The reference of a user scenario by its package id. */
export const userRef = (id: string): string => `${USER_PREFIX}${id}`;

/** The package id of a reference `user:<id>`; null for a built-in scenario. */
export function userIdOf(ref: string): string | null {
  if (!ref.startsWith(USER_PREFIX)) return null;
  const id = ref.slice(USER_PREFIX.length);
  return PACKAGE_ID.test(id) ? id : null;
}

/** crates/package `check_id`: `a–z 0–9 _`. */
const PACKAGE_ID = /^[a-z0-9_]{1,64}$/;

/** What the menu knows of an installed user scenario without opening its archive. */
export interface UserMeta {
  /** The package id (manifest `id`, scenario.json `id`). */
  id: string;
  /** manifest `package_version`: the author's revision. */
  packageVersion: number;
  /** When it was installed, ISO time. */
  installed: string;
  /** scenario.json `start_date`, if any. */
  startDate: string | null;
  /** scenario.json as text (the menu's card). */
  scenario: string;
  /** briefing.json as text, if any. */
  briefing: string | null;
  /** The package's own texts by language (`locale/<lang>.json`). */
  texts: Record<string, Record<string, string>>;
  /** The warnings the install showed (e.g. another tables version). */
  warnings: string[];
  /** The package's card picture `card.webp` as a data URL (designer 2026-12-13); absent in records before it. */
  card?: string | null;
  /** The map's one-tile overview (the coarsest baked level) as a data URL, the card's fallback picture. */
  preview?: string | null;
}

/** The package's card picture at its root (crates/package `CARD`). */
export const CARD_FILE = "card.webp";

/** A data URL of a package file. */
function dataUrl(path: string, bytes: Uint8Array): string {
  return `data:${mediaType(path)};base64,${toBase64(bytes)}`;
}

/** The path of the one-tile overview of the baked map (tiles.json's coarsest level), if it has one. */
export function overviewTile(tilesJson: string | null): string | null {
  if (!tilesJson) return null;
  try {
    const t = JSON.parse(tilesJson) as { format?: string; levels?: { z: number; cols: number; rows: number }[] };
    const top = t.levels?.[t.levels.length - 1];
    return top && top.cols === 1 && top.rows === 1 ? `tiles/${top.z}/0_0.${t.format ?? "webp"}` : null;
  } catch {
    return null;
  }
}

/** Where the archives and their records live. */
export interface UserStore {
  /** The installed scenarios (any order). */
  list(): Promise<UserMeta[]>;
  /** The archive of `id`, or null if there is none. */
  archive(id: string): Promise<Uint8Array | null>;
  /** Stores (or replaces) one scenario: its record and its archive together. */
  put(meta: UserMeta, archive: Uint8Array): Promise<void>;
  remove(id: string): Promise<void>;
}

const decoder = new TextDecoder();

/** The record of a checked package (`files` without the manifest). */
export function metaFromPackage(id: string, manifestJson: string, files: Map<string, Uint8Array>, warnings: string[], now: Date = new Date()): UserMeta {
  const text = (path: string) => {
    const b = files.get(path);
    return b ? decoder.decode(b) : null;
  };
  const scenario = text("scenario.json");
  if (scenario === null) throw new Error("scenario.json is missing");
  const manifest = JSON.parse(manifestJson) as { package_version?: number };
  const texts: Record<string, Record<string, string>> = {};
  for (const [path, bytes] of files) {
    const m = /^locale\/([a-z]+)\.json$/.exec(path);
    if (m) texts[m[1]!] = JSON.parse(decoder.decode(bytes)) as Record<string, string>;
  }
  return {
    id,
    packageVersion: manifest.package_version ?? 1,
    installed: now.toISOString(),
    startDate: (JSON.parse(scenario) as { start_date?: string }).start_date ?? null,
    scenario,
    briefing: text("briefing.json"),
    texts,
    warnings,
    card: files.has(CARD_FILE) ? dataUrl(CARD_FILE, files.get(CARD_FILE)!) : null,
    preview: ((p) => (p && files.has(p) ? dataUrl(p, files.get(p)!) : null))(overviewTile(text("tiles.json"))),
  };
}

/**
 * The picture on a user scenario's card (designer 2026-12-13): the package's
 * own `card.webp`; else its briefing illustration if this build has it (an
 * exported built-in scenario); else the map's overview; else none (the
 * card's name plate, as built-ins without a picture).
 */
export function userPicture(meta: UserMeta, illustration: (id: string) => string | null): string | null {
  if (meta.card) return meta.card;
  let image: string | undefined;
  try {
    image = meta.briefing ? (JSON.parse(meta.briefing) as { image?: string }).image : undefined;
  } catch {
    image = undefined;
  }
  return (image ? illustration(image) : null) ?? meta.preview ?? null;
}

/**
 * Forgets what the game keeps of a deleted user scenario (designer
 * 2026-12-13): every key of the client's storage named by its reference
 * `user:<id>` — the autosave `cl.save.user:<id>` and any other per-scenario
 * key. Returns the keys removed.
 */
export function removeUserSaves(storage: Storage, id: string): string[] {
  const suffix = `.${userRef(id)}`;
  const keys: string[] = [];
  for (let i = 0; i < storage.length; i++) {
    const k = storage.key(i);
    if (k?.startsWith("cl.") && k.endsWith(suffix)) keys.push(k);
  }
  for (const k of keys) storage.removeItem(k);
  return keys;
}

/** The scenario's name in `lang` (its own texts, then Russian, then the common texts), else its id. */
export function userTitle(meta: UserMeta, lang: string, common: Record<string, string> = {}): string {
  const key = `scenario.${meta.id}.name`;
  return meta.texts[lang]?.[key] ?? meta.texts.ru?.[key] ?? common[key] ?? meta.id;
}

/** Newest install first, then by id. */
export function sortUser(list: UserMeta[]): UserMeta[] {
  return [...list].sort((a, b) => b.installed.localeCompare(a.installed) || a.id.localeCompare(b.id));
}

/**
 * Stores a checked package: «exists» — a user scenario with this id is
 * installed and `replace` was not given (the menu asks, then calls again).
 */
export async function installUser(store: UserStore, meta: UserMeta, archive: Uint8Array, replace: boolean): Promise<"installed" | "exists"> {
  if (!PACKAGE_ID.test(meta.id)) throw new Error(`bad package id ${meta.id}`);
  if (!replace && (await store.list()).some((m) => m.id === meta.id)) return "exists";
  await store.put(meta, archive);
  return "installed";
}

/** A store in memory (tests). */
export function memoryStore(): UserStore & { archives: Map<string, Uint8Array> } {
  const metas = new Map<string, UserMeta>();
  const archives = new Map<string, Uint8Array>();
  return {
    archives,
    list: () => Promise.resolve([...metas.values()]),
    archive: (id) => Promise.resolve(archives.get(id) ?? null),
    put: (meta, archive) => {
      metas.set(meta.id, meta);
      archives.set(meta.id, archive);
      return Promise.resolve();
    },
    remove: (id) => {
      metas.delete(id);
      archives.delete(id);
      return Promise.resolve();
    },
  };
}

const DB = "ceasefire-line";
const DB_VERSION = 1;
const META = "user_scenarios";
const ARCHIVES = "user_archives";

function request<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error ?? new Error("IndexedDB request failed"));
  });
}

function done(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error ?? new Error("IndexedDB transaction failed"));
    tx.onabort = () => reject(tx.error ?? new Error("IndexedDB transaction aborted"));
  });
}

/** The browser's store: IndexedDB `ceasefire-line`, a record store and an archive store, written in one transaction. */
export function idbStore(factory: IDBFactory = indexedDB): UserStore {
  let db: Promise<IDBDatabase> | null = null;
  const open = () => {
    db ??= new Promise((resolve, reject) => {
      const r = factory.open(DB, DB_VERSION);
      r.onupgradeneeded = () => {
        const d = r.result;
        if (!d.objectStoreNames.contains(META)) d.createObjectStore(META, { keyPath: "id" });
        if (!d.objectStoreNames.contains(ARCHIVES)) d.createObjectStore(ARCHIVES);
      };
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error ?? new Error("IndexedDB is not available"));
    });
    return db;
  };
  return {
    async list() {
      const d = await open();
      return request(d.transaction(META, "readonly").objectStore(META).getAll() as IDBRequest<UserMeta[]>);
    },
    async archive(id) {
      const d = await open();
      const v = (await request(d.transaction(ARCHIVES, "readonly").objectStore(ARCHIVES).get(id))) as unknown;
      if (v instanceof Uint8Array) return v;
      if (v instanceof ArrayBuffer) return new Uint8Array(v);
      return null;
    },
    async put(meta, archive) {
      const d = await open();
      const tx = d.transaction([META, ARCHIVES], "readwrite");
      tx.objectStore(META).put(meta);
      tx.objectStore(ARCHIVES).put(archive, meta.id);
      await done(tx);
      // Ask the browser not to evict the site's data under storage pressure (best effort).
      void navigator.storage?.persist?.().catch(() => false);
    },
    async remove(id) {
      const d = await open();
      const tx = d.transaction([META, ARCHIVES], "readwrite");
      tx.objectStore(META).delete(id);
      tx.objectStore(ARCHIVES).delete(id);
      await done(tx);
    },
  };
}

/** The desktop command's error for an archive that is not there (user_scenarios.rs). */
export const NOT_INSTALLED = "not installed";

/** Tauri's `invoke` (replaced in tests). */
export type Invoke = <T>(cmd: string, args?: unknown, options?: { headers: Record<string, string> }) => Promise<T>;

/**
 * The desktop app's store: files in `<app data>/user-scenarios/` through the
 * app's commands (desktop/src-tauri/src/user_scenarios.rs). The archive goes
 * as the raw request body; the record as JSON text.
 */
export function tauriStore(invoke: Invoke): UserStore {
  return {
    async list() {
      const texts = await invoke<string[]>("user_scenarios_list");
      const out: UserMeta[] = [];
      for (const t of texts) {
        try {
          out.push(JSON.parse(t) as UserMeta);
        } catch {
          // A damaged record: not listed (its archive stays until deleted by hand).
        }
      }
      return out;
    },
    async archive(id) {
      let v: ArrayBuffer | number[];
      try {
        v = await invoke<ArrayBuffer | number[]>("user_scenario_archive", { id });
      } catch (e) {
        if (String(e).includes(NOT_INSTALLED)) return null;
        throw e;
      }
      return v instanceof ArrayBuffer ? new Uint8Array(v) : Uint8Array.from(v);
    },
    async put(meta, archive) {
      // The archive first, then the record: a record always has its archive.
      await invoke<void>("user_scenario_put_archive", archive, { headers: { "x-scenario-id": meta.id } });
      await invoke<void>("user_scenario_put_meta", { id: meta.id, meta: JSON.stringify(meta) });
    },
    async remove(id) {
      await invoke<void>("user_scenario_remove", { id });
    },
  };
}

let chosen: UserStore | null = null;

/** The store of this build: files in the desktop app, IndexedDB in the browser. */
export async function userStore(): Promise<UserStore> {
  if (chosen) return chosen;
  if (isDesktop()) {
    const { invoke } = await import("@tauri-apps/api/core");
    chosen = tauriStore(invoke as Invoke);
  } else chosen = idbStore();
  return chosen;
}

/** A scenario's files as the game reads them: texts, and URLs for pictures (textures, CSS, the minimap). */
export interface ScenarioFolder {
  text(path: string): Promise<string | undefined>;
  url(path: string): string;
}

/** A built-in scenario: files under a URL folder. */
export function urlFolder(base: string, fetchText: (url: string) => Promise<string | undefined>): ScenarioFolder {
  return { text: (path) => fetchText(`${base}/${path}`), url: (path) => `${base}/${path}` };
}

const TYPES: Record<string, string> = { png: "image/png", webp: "image/webp", jpg: "image/jpeg", jpeg: "image/jpeg", json: "application/json", md: "text/markdown" };

/** The media type of a package file by its extension. */
export function mediaType(path: string): string {
  return TYPES[path.slice(path.lastIndexOf(".") + 1).toLowerCase()] ?? "application/octet-stream";
}

/** A user scenario: its unpacked files in memory; pictures get object URLs (made once, on first use). */
export function memoryFolder(files: Map<string, Uint8Array>, objectUrl: (b: Blob) => string = (b) => URL.createObjectURL(b)): ScenarioFolder {
  const urls = new Map<string, string>();
  return {
    text: (path) => {
      const b = files.get(path);
      return Promise.resolve(b ? decoder.decode(b) : undefined);
    },
    url: (path) => {
      let u = urls.get(path);
      if (!u) {
        const b = files.get(path);
        // A missing file: a URL that fails to load, as a 404 would.
        u = b ? objectUrl(new Blob([b.slice()], { type: mediaType(path) })) : `blob:missing/${path}`;
        urls.set(path, u);
      }
      return u;
    },
  };
}
