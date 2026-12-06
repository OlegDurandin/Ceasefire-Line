// The desktop app's storage (Tauri, desktop/src-tauri): a Storage over files
// in the app data folder. The client reads storage synchronously, so all keys
// are loaded into memory once per page (`storage_load`) and every change is
// written through to its file (`storage_set` / `storage_remove`, one at a
// time in the order made). Pages navigate right after saving, which may drop
// an IPC call still in flight: each change is first noted in sessionStorage
// (same window, survives navigation) and the note is cleared once the file is
// written; the next page replays what is still noted.

import { invoke } from "@tauri-apps/api/core";

/** sessionStorage key of the changes not yet confirmed on disk: key → value (null: removed). */
export const PENDING_KEY = "cl.desktop.pending";

type Pending = Record<string, string | null>;

/** How the storage reaches the files (Tauri commands; replaced in tests). */
export interface FileBackend {
  load(): Promise<Record<string, string>>;
  set(key: string, value: string): Promise<void>;
  remove(key: string): Promise<void>;
}

export const tauriBackend: FileBackend = {
  load: () => invoke<Record<string, string>>("storage_load"),
  set: (key, value) => invoke<void>("storage_set", { key, value }),
  remove: (key) => invoke<void>("storage_remove", { key }),
};

function readPending(session: () => Storage): Pending {
  try {
    const v = JSON.parse(session().getItem(PENDING_KEY) ?? "{}") as unknown;
    return v && typeof v === "object" && !Array.isArray(v) ? (v as Pending) : {};
  } catch {
    return {};
  }
}

function writePending(session: () => Storage, p: Pending) {
  try {
    if (Object.keys(p).length === 0) session().removeItem(PENDING_KEY);
    else session().setItem(PENDING_KEY, JSON.stringify(p));
  } catch {
    // No session storage: a change in flight at a navigation may be lost.
  }
}

/** A Storage over the backend's files: all keys in memory, changes written through. */
export class FileStorage implements Storage {
  private readonly map: Map<string, string>;
  /** Changes per key not yet confirmed (a later change keeps the note alive). */
  private readonly inFlight = new Map<string, number>();
  /** The writes, one after another. */
  private queue: Promise<void> = Promise.resolve();

  constructor(
    initial: Record<string, string>,
    private readonly backend: FileBackend,
    private readonly session: () => Storage,
  ) {
    this.map = new Map(Object.entries(initial));
  }

  get length(): number {
    return this.map.size;
  }

  key(index: number): string | null {
    return [...this.map.keys()][index] ?? null;
  }

  getItem(key: string): string | null {
    return this.map.get(String(key)) ?? null;
  }

  setItem(key: string, value: string): void {
    const k = String(key);
    const v = String(value);
    this.map.set(k, v);
    this.persist(k, v);
  }

  removeItem(key: string): void {
    const k = String(key);
    if (!this.map.delete(k)) return;
    this.persist(k, null);
  }

  clear(): void {
    for (const k of [...this.map.keys()]) this.removeItem(k);
  }

  /** Note the change, send it to the file, drop the note once written. */
  persist(key: string, value: string | null): void {
    const pending = readPending(this.session);
    pending[key] = value;
    writePending(this.session, pending);
    this.inFlight.set(key, (this.inFlight.get(key) ?? 0) + 1);
    const done = () => {
      const left = (this.inFlight.get(key) ?? 1) - 1;
      if (left > 0) {
        this.inFlight.set(key, left);
        return;
      }
      this.inFlight.delete(key);
      const now = readPending(this.session);
      delete now[key];
      writePending(this.session, now);
    };
    // One write at a time, in the order made: a later change of a key always lands last.
    this.queue = this.queue
      .then(() => (value === null ? this.backend.remove(key) : this.backend.set(key, value)))
      .then(done, (e: unknown) => {
        // The note stays: the next page retries the change.
        console.warn(`[storage] ${key}: ${String(e)}`);
      });
  }
}

/** Load the files, replay the changes a previous page left unconfirmed, and return the storage. */
export async function openDesktopStorage(backend: FileBackend = tauriBackend, session: () => Storage = () => sessionStorage): Promise<FileStorage> {
  const storage = new FileStorage(await backend.load(), backend, session);
  for (const [key, value] of Object.entries(readPending(session))) {
    if (value === null) {
      if (storage.getItem(key) !== null) storage.removeItem(key);
      else storage.persist(key, null);
    } else if (typeof value === "string") storage.setItem(key, value);
  }
  return storage;
}
