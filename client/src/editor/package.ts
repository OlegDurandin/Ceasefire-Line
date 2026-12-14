// Scenario package (ZIP, designer 2026-12-05) in the editor: export of the
// saved scenario folder and import of a package. The archive is written and
// checked in WASM by the same code as `sim package` (crate ceasefire-package:
// manifest, SHA-256, versions, safety, the scenario through the core); this
// module only fetches the files and hands an accepted package to the dev
// server, which installs it into data/scenarios/<id>.

import { LANGS } from "../settings";
import type { Review } from "./check";

/** wasm `PackageFiles`. */
export interface FilesSink {
  add(path: string, bytes: Uint8Array): void;
}

/** wasm `OpenedPackage`. */
export interface Opened {
  id(): string;
  manifestJson(): string;
  warnings(): string[];
  paths(): string[];
  file(path: string): Uint8Array | undefined;
}

/** The wasm side the editor needs (wasm `Core` and `PackageFiles`). */
export interface PackageCore {
  newFiles(): FilesSink;
  /** `locales` — the common texts `{"ru": {…}, "en": {…}}` (data/locale): the scenario's own must complete them. */
  exportPackage(id: string, revision: number, config: string, files: FilesSink, tables: FilesSink, locales: string): Uint8Array;
  openPackage(archive: Uint8Array, config: string, tables: FilesSink, locales: string): Opened;
  /** Stage 6 step 7: `review_scenario` — the JSON `{units, findings}` (see `check.ts`). */
  reviewScenario?(id: string, files: FilesSink, locales: string, names?: string | null, profiles?: string | null, config?: string | null): string;
}

export interface PackageIO {
  bytes(url: string): Promise<Uint8Array>;
  text(url: string): Promise<string>;
  post(url: string, body: string): Promise<{ status: number; text: string }>;
}

export const fetchIO: PackageIO = {
  async bytes(url) {
    const r = await fetch(url);
    if (!r.ok) throw new Error(`${url}: ${r.status}`);
    return new Uint8Array(await r.arrayBuffer());
  },
  async text(url) {
    const r = await fetch(url);
    if (!r.ok) throw new Error(`${url}: ${r.status} ${await r.text()}`);
    return r.text();
  },
  async post(url, body) {
    const r = await fetch(url, { method: "POST", body });
    return { status: r.status, text: await r.text() };
  },
};

/** `data/package.json`, the shared tables it names and the common texts of every interface language (designer 2026-12-07). */
async function settings(io: PackageIO, core: PackageCore, root: string) {
  const config = await io.text(`${root}data/package.json`);
  const tables = core.newFiles();
  for (const t of (JSON.parse(config) as { tables: string[] }).tables) tables.add(t, await io.bytes(`${root}data/${t}`));
  const texts: Record<string, unknown> = {};
  for (const lang of LANGS) texts[lang] = JSON.parse(await io.text(`${root}data/locale/${lang}.json`));
  return { config, tables, locales: JSON.stringify(texts) };
}

/** The package of the saved folder data/scenarios/<id> (the dev server lists its files). */
export async function exportScenario(io: PackageIO, core: PackageCore, root: string, id: string): Promise<Uint8Array> {
  const paths = JSON.parse(await io.text(`/__editor/files?scenario=${encodeURIComponent(id)}`)) as string[];
  const files = core.newFiles();
  for (const p of paths) files.add(p, await io.bytes(`${root}data/scenarios/${id}/${p}`));
  const { config, tables, locales } = await settings(io, core, root);
  return core.exportPackage(id, 1, config, files, tables, locales);
}

/**
 * Stage 6 step 7, «Проверка»: the scenario as `sim check-data` sees it — the
 * folder's files (the dev server lists the ones the check reads) with
 * `overlay` (the editor's unsaved documents, `checkFiles`) over them, checked
 * in WASM by `review_scenario` with the repository's content rules (real
 * names), the bake profiles' road exceptions and the card picture's limits;
 * plus whether the start menu lists it.
 */
export async function reviewScenario(
  io: PackageIO,
  core: PackageCore,
  root: string,
  id: string,
  overlay: (disk: Map<string, Uint8Array>) => Map<string, Uint8Array>,
): Promise<{ review: Review; menu: boolean }> {
  const ctx = JSON.parse(await io.text(`/__editor/check-context?scenario=${encodeURIComponent(id)}`)) as { files: string[]; profiles: Record<string, string>; menu: boolean };
  const disk = new Map<string, Uint8Array>();
  for (const p of ctx.files) disk.set(p, await io.bytes(`${root}data/scenarios/${id}/${p}`));
  const files = core.newFiles();
  for (const [p, b] of overlay(disk)) files.add(p, b);
  const { config, locales } = await settings(io, core, root);
  const names = await io.text(`${root}data/names_check.json`);
  if (!core.reviewScenario) throw new Error("no reviewScenario in this build");
  const review = JSON.parse(core.reviewScenario(id, files, locales, names, JSON.stringify(ctx.profiles), config)) as Review;
  return { review, menu: ctx.menu };
}

/** `manifest` — manifest.json as JSON text (stage 6: the user scenario's record reads its revision). */
export type OpenResult = { ok: true; id: string; manifest: string; warnings: string[]; files: Map<string, Uint8Array> } | { ok: false; error: string };

/** Opens and checks a package; nothing is installed here. */
export async function openScenario(io: PackageIO, core: PackageCore, root: string, archive: Uint8Array): Promise<OpenResult> {
  const { config, tables, locales } = await settings(io, core, root);
  let opened: Opened;
  try {
    opened = core.openPackage(archive, config, tables, locales);
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e.message : String(e) };
  }
  const files = new Map<string, Uint8Array>();
  for (const p of opened.paths()) files.set(p, opened.file(p)!);
  return { ok: true, id: opened.id(), manifest: opened.manifestJson(), warnings: opened.warnings(), files };
}

/** Base64 of bytes, in chunks (no call-stack limit on large files). */
export function toBase64(bytes: Uint8Array): string {
  let s = "";
  const CHUNK = 0x8000;
  for (let i = 0; i < bytes.length; i += CHUNK) s += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
  return btoa(s);
}

/** Hands an accepted package to the dev server: «exists» — the folder is there and `replace` was not given. */
export async function installScenario(io: PackageIO, id: string, files: Map<string, Uint8Array>, replace: boolean): Promise<"installed" | "exists"> {
  const body = JSON.stringify({ files: Object.fromEntries([...files].map(([p, b]) => [p, toBase64(b)])) });
  const r = await io.post(`/__editor/import?scenario=${encodeURIComponent(id)}&replace=${replace ? 1 : 0}`, body);
  if (r.status === 409) return "exists";
  if (r.status !== 200) throw new Error(r.text);
  return "installed";
}

/** Saves bytes as a file in the browser. */
export function download(bytes: Uint8Array, name: string) {
  const url = URL.createObjectURL(new Blob([bytes.slice()], { type: "application/zip" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
