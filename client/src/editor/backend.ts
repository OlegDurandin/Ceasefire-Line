// Stage 6, the editor outside the dev server (designer 2026-12-07 (6)): where
// the editor's files live, behind one interface with two implementations.
//
// - `devBackend` — the Vite dev server (client/vite.config.ts, save-path.ts,
//   sim-hint.ts): data/scenarios/<id> of the repository, `sim` for the hint.
// - `tauriBackend` — the macOS app (desktop/src-tauri/src/editor.rs, hint.rs):
//   the author's working scenarios in `<app data>/editor/<id>/`, apart from
//   the installed packages; the built-in scenarios of the app are read from
//   its bundle (data/editor-builtin.json lists them) and opened only as copies;
//   the hint runs natively (crates/ai `series`, the same games as `sim`).
//
// The web build has no backend: its menu has no editor (no place to keep a
// working scenario but the browser, and no `sim` for the hint).

import { keepFormat } from "./json-keep";
import { checkedFiles } from "./check";
import { copyFiles, mapFolderTexts, newFromMap, sideLooks, type NewScenarioSpec } from "./new-scenario";
import type { SimRun } from "./thresholds";
import { memoryFolder, urlFolder, type ScenarioFolder } from "../user-scenarios";

/** The file `data/editor-builtin.json` of the build (client/save-path.ts `builtinIndex`). */
export interface BuiltinIndex {
  /** Every built-in scenario folder and its files. */
  scenarios: Record<string, string[]>;
  /** The bake profiles `data/mapgen*.json`. */
  profiles: string[];
  /** The ids of `assets/briefing/*.webp`. */
  briefing: string[];
}

/** A scenario «Новый сценарий» may copy: a working one or a built-in one of the app. */
export interface CopySource {
  id: string;
  origin: "work" | "builtin";
}

/** What «Проверка» needs besides the files (client/save-path.ts `checkContext`). */
export interface CheckContext {
  /** The folder's files the check reads. */
  files: string[];
  /** The bake profiles by `data/<name>` (road exceptions). */
  profiles: Record<string, string>;
  /** The start menu lists it (dev); it is installed in «Пользовательские» (desktop). */
  menu: boolean;
}

/** A mapgen map folder the author picked (desktop: the system folder dialog). */
export interface MapFolder {
  name: string;
  files: Record<string, Uint8Array>;
}

export type HintProgress = (done: number, total: number) => void;

/** The editor's documents (client/save-path.ts `SAVABLE`). */
export type DocFile = "map.json" | "scenario.json" | "events.json" | "briefing.json" | "locale/ru.json" | "locale/en.json";

export const CARD_FILE = "card.webp";

export interface EditorBackend {
  readonly kind: "dev" | "desktop";
  /** Whether a running hint can be stopped (desktop: between games). */
  readonly hintCancel: boolean;
  /** The scenarios the editor opens in place (dev: every data/scenarios folder; desktop: the working ones). */
  list(): Promise<string[]>;
  /** What «Новый сценарий» may copy. */
  copySources(): Promise<CopySource[]>;
  /** The saved folder's files (relative paths). */
  files(id: string): Promise<string[]>;
  readFile(id: string, path: string): Promise<Uint8Array>;
  /** The folder as the game and the editor read it (desktop: all files in memory). */
  folder(id: string): Promise<ScenarioFolder>;
  /** Writes one document; the parts it did not change keep the file's own formatting (`keepFormat`). */
  save(id: string, file: DocFile, doc: unknown): Promise<void>;
  /** The briefing pictures of the build, and the folder's card picture as a URL (null — none). */
  pictures(id: string): Promise<{ briefing: string[]; card: string | null }>;
  putCard(id: string, bytes: Uint8Array): Promise<void>;
  deleteCard(id: string): Promise<void>;
  /** R-NM-02: AI v2 against AI v2 on the saved scenario (`sim ai-vs-ai --players v2,v2 --json`). */
  hint(id: string, runs: number, seed: number, progress?: HintProgress, signal?: AbortSignal): Promise<SimRun>;
  /** A new scenario (`spec`): from a map folder (`map` — picked files on desktop) or a copy of `origin`. */
  create(spec: NewScenarioSpec, opts?: { origin?: CopySource["origin"]; map?: MapFolder; seed?: number }): Promise<"created" | "exists">;
  /** Desktop: the system folder dialog for a mapgen map folder; null — cancelled. Dev: none (a path is typed). */
  pickMapFolder?(): Promise<MapFolder | null>;
  checkContext(id: string): Promise<CheckContext>;
  /** Dev: adds the scenario to the start menu (index.json). Desktop: none (the editor installs it in «Пользовательские»). */
  addToMenu?(id: string): Promise<void>;
  /** Writes a checked package's files as the scenario `id`; «exists» — there is one and `replace` was not given. */
  install(id: string, files: Map<string, Uint8Array>, replace: boolean): Promise<"installed" | "exists">;
  /** The exported package: a download (dev, its name) or a file picked in the save dialog (desktop, its path; null — cancelled). */
  savePackage(bytes: Uint8Array, name: string): Promise<string | null>;
  /** Desktop: deletes a working scenario. */
  remove?(id: string): Promise<void>;
}

const decoder = new TextDecoder();
const encoder = new TextEncoder();

/**
 * The academy lessons' ids (data/academy.json `lessons`; no file — none).
 * «Новый сценарий» → «Копия» does not offer them (designer 2026-12-17): a
 * lesson is a tutorial with steps and a solution, not a scenario to start from.
 */
export function academyLessons(text: string | undefined | null): Set<string> {
  if (!text) return new Set();
  const academy = JSON.parse(text) as { lessons?: { id?: string }[] };
  return new Set((academy.lessons ?? []).flatMap((l) => (typeof l.id === "string" ? [l.id] : [])));
}

/** Fetch's part the dev backend uses (replaced in tests). */
export type Fetch = (url: string, init?: { method?: string; body?: string | Uint8Array }) => Promise<{ ok: boolean; status: number; text(): Promise<string>; arrayBuffer(): Promise<ArrayBuffer> }>;

/** The response, or its text as the error (`prefix: text` with a prefix). */
async function must(r: Awaited<ReturnType<Fetch>>, prefix?: string) {
  if (!r.ok) {
    const text = await r.text();
    throw new Error(prefix ? `${prefix}: ${text}` : text);
  }
  return r;
}

/** Base64 of bytes, in chunks (no call-stack limit on large files). */
function base64(bytes: Uint8Array): string {
  let s = "";
  const CHUNK = 0x8000;
  for (let i = 0; i < bytes.length; i += CHUNK) s += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
  return btoa(s);
}

/**
 * The dev server's endpoints (client/vite.config.ts). `root` — the site's
 * base (paths.ts ROOT); `download` saves bytes as a browser download.
 */
export function devBackend(fetch: Fetch, root: string, download: (bytes: Uint8Array, name: string) => void, pollMs = 1000): EditorBackend {
  const q = encodeURIComponent;
  const json = async <T>(url: string) => JSON.parse(await (await must(await fetch(url), `${url}`)).text()) as T;
  const fileUrl = (id: string, path: string) => `${root}data/scenarios/${id}/${path}`;
  const backend: EditorBackend = {
    kind: "dev",
    hintCancel: false,
    list: () => json<string[]>("/__editor/scenarios"),
    async copySources() {
      const r = await fetch(`${root}data/academy.json`);
      const lessons = academyLessons(r.ok ? await r.text() : null);
      return (await backend.list()).filter((id) => !lessons.has(id)).map((id) => ({ id, origin: "work" as const }));
    },
    files: (id) => json<string[]>(`/__editor/files?scenario=${q(id)}`),
    async readFile(id, path) {
      return new Uint8Array(await (await must(await fetch(fileUrl(id, path)), fileUrl(id, path))).arrayBuffer());
    },
    folder: (id) =>
      Promise.resolve(
        urlFolder(`${root}data/scenarios/${id}`, async (url) => {
          const r = await fetch(url);
          return r.ok ? r.text() : undefined;
        }),
      ),
    async save(id, file, doc) {
      // The dev server keeps the file's formatting itself (keepFormat).
      await must(await fetch(`/__editor/save?scenario=${id}&file=${file}`, { method: "POST", body: JSON.stringify(doc) }), file);
    },
    async pictures(id) {
      const d = await json<{ briefing: string[]; card: boolean }>(`/__editor/pictures?scenario=${q(id)}`);
      return { briefing: d.briefing, card: d.card ? `${fileUrl(id, CARD_FILE)}?v=${Date.now()}` : null };
    },
    async putCard(id, bytes) {
      await must(await fetch(`/__editor/card?scenario=${q(id)}`, { method: "POST", body: bytes }));
    },
    async deleteCard(id) {
      await must(await fetch(`/__editor/card?scenario=${q(id)}`, { method: "DELETE" }));
    },
    async hint(id, runs, seed, progress, signal) {
      const r = await fetch(`/__editor/hint?scenario=${q(id)}&runs=${runs}&seed=${seed}`, { method: "POST" });
      const body = JSON.parse(await r.text()) as { job?: string; error?: string };
      if (!r.ok || !body.job) throw new Error(body.error ?? String(r.status));
      for (;;) {
        progress?.(0, runs);
        await new Promise((res) => setTimeout(res, pollMs));
        if (signal?.aborted) throw new Error("cancelled");
        const s = JSON.parse(await (await fetch(`/__editor/hint?job=${body.job}`)).text()) as { state: string; result?: SimRun; error?: string };
        if (s.state === "running") continue;
        if (s.state !== "done" || !s.result) throw new Error(s.error ?? "sim");
        return s.result;
      }
    },
    async create(spec) {
      const r = await fetch("/__editor/new", { method: "POST", body: JSON.stringify(spec) });
      if (r.status === 409) return "exists";
      await must(r);
      return "created";
    },
    checkContext: (id) => json<CheckContext>(`/__editor/check-context?scenario=${q(id)}`),
    async addToMenu(id) {
      const r = await fetch(`/__editor/menu?scenario=${q(id)}`, { method: "POST" });
      await must(r, String(r.status));
    },
    async install(id, files, replace) {
      const body = JSON.stringify({ files: Object.fromEntries([...files].map(([p, b]) => [p, base64(b)])) });
      const r = await fetch(`/__editor/import?scenario=${q(id)}&replace=${replace ? 1 : 0}`, { method: "POST", body });
      if (r.status === 409) return "exists";
      await must(r);
      return "installed";
    },
    savePackage(bytes, name) {
      download(bytes, name);
      return Promise.resolve(name);
    },
  };
  return backend;
}

/** Files in one byte string (desktop/src-tauri/src/editor.rs `pack`): u32 LE path length, path, u32 LE length, bytes. */
export function pack(files: Iterable<[string, Uint8Array]>): Uint8Array {
  const parts: Uint8Array[] = [];
  let size = 0;
  for (const [p, b] of files) {
    const path = encoder.encode(p);
    const head = new Uint8Array(4 + path.length + 4);
    const v = new DataView(head.buffer);
    v.setUint32(0, path.length, true);
    head.set(path, 4);
    v.setUint32(4 + path.length, b.length, true);
    parts.push(head, b);
    size += head.length + b.length;
  }
  const out = new Uint8Array(size);
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

export function unpack(bytes: Uint8Array): Map<string, Uint8Array> {
  const out = new Map<string, Uint8Array>();
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let at = 0;
  const need = (n: number) => {
    if (at + n > bytes.length) throw new Error("a packed folder is cut short");
  };
  while (at < bytes.length) {
    need(4);
    const n = v.getUint32(at, true);
    need(4 + n);
    const path = decoder.decode(bytes.subarray(at + 4, at + 4 + n));
    at += 4 + n;
    need(4);
    const m = v.getUint32(at, true);
    need(4 + m);
    out.set(path, bytes.slice(at + 4, at + 4 + m));
    at += 4 + m;
  }
  return out;
}

/** The pseudo-file of a picked map folder's name (editor.rs `FOLDER_NAME`). */
export const FOLDER_NAME = "@folder";
/** The desktop command's error for a scenario or file that is not there (editor.rs `NOT_FOUND`). */
export const NOT_FOUND = "not found";

/** Tauri's `invoke` (replaced in tests). */
export type Invoke = <T>(cmd: string, args?: unknown, options?: { headers: Record<string, string> }) => Promise<T>;

/** The game tables of this build the native hint plays with (desktop/src-tauri/src/hint.rs `HintData`). */
export interface HintTables {
  rules: string;
  terrain: string;
  units: string;
  tech: string;
  ai: string;
}

export interface DesktopDeps {
  invoke: Invoke;
  /** Reads a file of the app's bundle (`${ROOT}data/…`, `${ROOT}assets/…`): text, or bytes; undefined — none. */
  bundleText(path: string): Promise<string | undefined>;
  bundleBytes(path: string): Promise<Uint8Array | undefined>;
  tables(): Promise<HintTables>;
  /** Whether «Пользовательские» has a scenario with this id (the desktop «menu»). */
  installed(id: string): Promise<boolean>;
  /** An object URL for bytes (the card picture, the folder's pictures). */
  objectUrl?: (b: Blob) => string;
  pollMs?: number;
}

const bytesOf = (v: ArrayBuffer | number[] | Uint8Array): Uint8Array => (v instanceof Uint8Array ? v : v instanceof ArrayBuffer ? new Uint8Array(v) : Uint8Array.from(v));

/**
 * The desktop app's commands (desktop/src-tauri/src/editor.rs, hint.rs):
 * working scenarios in the app data folder; built-in scenarios read from the
 * bundle, written only as copies under a new id.
 */
export function tauriBackend(d: DesktopDeps): EditorBackend {
  let index: Promise<BuiltinIndex> | null = null;
  const builtin = () =>
    (index ??= d.bundleText("data/editor-builtin.json").then((t) => (t ? (JSON.parse(t) as BuiltinIndex) : { scenarios: {}, profiles: [], briefing: [] })));
  const readFolder = async (id: string) => unpack(bytesOf(await d.invoke<ArrayBuffer | number[]>("editor_read_folder", { id })));
  const readBuiltin = async (id: string) => {
    const paths = (await builtin()).scenarios[id];
    if (!paths) throw new Error(`no built-in scenario ${id}`);
    const out: Record<string, Uint8Array> = {};
    for (const p of paths) {
      const b = await d.bundleBytes(`data/scenarios/${id}/${p}`);
      if (b) out[p] = b;
    }
    return out;
  };
  const write = (id: string, path: string, bytes: Uint8Array) => d.invoke<void>("editor_write_file", bytes, { headers: { "x-scenario-id": id, "x-path": path } });
  const put = async (id: string, files: Iterable<[string, Uint8Array]>, replace: boolean) =>
    (await d.invoke<string>("editor_put_folder", pack(files), { headers: { "x-scenario-id": id, "x-replace": replace ? "1" : "0" } })) === "exists" ? "exists" : "installed";
  const backend: EditorBackend = {
    kind: "desktop",
    hintCancel: true,
    list: () => d.invoke<string[]>("editor_list"),
    async copySources() {
      const work = (await backend.list()).map((id) => ({ id, origin: "work" as const }));
      const lessons = academyLessons(await d.bundleText("data/academy.json"));
      const own = Object.keys((await builtin()).scenarios)
        .filter((id) => !lessons.has(id))
        .map((id) => ({ id, origin: "builtin" as const }));
      return [...work, ...own];
    },
    async files(id) {
      return [...(await readFolder(id)).keys()];
    },
    async readFile(id, path) {
      return bytesOf(await d.invoke<ArrayBuffer | number[]>("editor_read_file", { id, path }));
    },
    async folder(id) {
      return memoryFolder(await readFolder(id), d.objectUrl);
    },
    async save(id, file, doc) {
      let original: string | null = null;
      try {
        original = decoder.decode(await backend.readFile(id, file));
      } catch (e) {
        if (!String(e).includes(NOT_FOUND)) throw e;
      }
      await write(id, file, encoder.encode(keepFormat(original, doc)));
    },
    async pictures(id) {
      let card: string | null = null;
      try {
        const b = await backend.readFile(id, CARD_FILE);
        card = (d.objectUrl ?? ((x) => URL.createObjectURL(x)))(new Blob([b.slice()], { type: "image/webp" }));
      } catch (e) {
        if (!String(e).includes(NOT_FOUND)) throw e;
      }
      return { briefing: (await builtin()).briefing, card };
    },
    putCard: (id, bytes) => write(id, CARD_FILE, bytes),
    deleteCard: (id) => d.invoke<void>("editor_remove_file", { id, path: CARD_FILE }),
    async hint(id, runs, seed, progress, signal) {
      const job = await d.invoke<number>("editor_hint_start", { id, runs, seed, data: await d.tables() });
      const cancel = () => void d.invoke<void>("editor_hint_cancel", { job });
      signal?.addEventListener("abort", cancel);
      try {
        for (;;) {
          const s = await d.invoke<{ state: string; done?: number; total?: number; result?: SimRun; error?: string }>("editor_hint_poll", { job });
          if (s.state === "running") {
            progress?.(s.done ?? 0, s.total ?? runs);
            await new Promise((res) => setTimeout(res, d.pollMs ?? 500));
            continue;
          }
          if (s.state === "done" && s.result) return s.result;
          throw new Error(s.state === "cancelled" ? "cancelled" : (s.error ?? s.state));
        }
      } finally {
        signal?.removeEventListener("abort", cancel);
      }
    },
    async create(spec, opts = {}) {
      if ((await backend.list()).includes(spec.id)) return "exists";
      let files: Record<string, Uint8Array>;
      if (spec.from.kind === "copy") {
        const from = spec.from.scenario;
        const src = opts.origin === "builtin" ? await readBuiltin(from) : Object.fromEntries(await readFolder(from));
        files = copyFiles(src, from, spec.id);
      } else {
        if (!opts.map) throw new Error("no map folder picked");
        const scenarios: string[] = [];
        for (const id of Object.keys((await builtin()).scenarios)) {
          const t = await d.bundleText(`data/scenarios/${id}/scenario.json`);
          if (t) scenarios.push(t);
        }
        files = newFromMap(spec, opts.map.files, sideLooks(scenarios), opts.seed ?? Date.now() % 1_000_000, mapFolderTexts(opts.map.files));
      }
      return (await put(spec.id, Object.entries(files), false)) === "exists" ? "exists" : "created";
    },
    async pickMapFolder() {
      const files = unpack(bytesOf(await d.invoke<ArrayBuffer | number[]>("editor_pick_map_folder")));
      const name = files.get(FOLDER_NAME);
      if (!name) return null;
      files.delete(FOLDER_NAME);
      return { name: decoder.decode(name), files: Object.fromEntries(files) };
    },
    async checkContext(id) {
      const idx = await builtin();
      const profiles: Record<string, string> = {};
      for (const name of idx.profiles) {
        const t = await d.bundleText(`data/${name}`);
        if (t !== undefined) profiles[`data/${name}`] = t;
      }
      return { files: checkedFiles(await backend.files(id)), profiles, menu: await d.installed(id) };
    },
    install: (id, files, replace) => put(id, files, replace),
    async savePackage(bytes, name) {
      return d.invoke<string | null>("editor_save_package", bytes, { headers: { "x-file-name": name } });
    },
    remove: (id) => d.invoke<void>("editor_remove", { id }),
  };
  return backend;
}
