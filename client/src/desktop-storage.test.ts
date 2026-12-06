import { path } from "pixi.js";
import { describe, expect, it } from "vitest";

import { FileStorage, openDesktopStorage, PENDING_KEY, type FileBackend } from "./desktop-storage";
import { appStorage, desktopAssetRoot, isDesktop } from "./storage";

/** A Storage in memory (the page's sessionStorage in the tests). */
function memoryStorage(): Storage {
  const m = new Map<string, string>();
  return {
    get length() {
      return m.size;
    },
    key: (i) => [...m.keys()][i] ?? null,
    getItem: (k) => m.get(k) ?? null,
    setItem: (k, v) => void m.set(k, v),
    removeItem: (k) => void m.delete(k),
    clear: () => m.clear(),
  };
}

/** Files in memory; `hold` keeps the writes unanswered (a page left before they finished). */
function memoryFiles(initial: Record<string, string> = {}, hold = false) {
  const files = new Map(Object.entries(initial));
  const waiting: (() => void)[] = [];
  const answer = (apply: () => void) =>
    new Promise<void>((resolve) => {
      const run = () => {
        apply();
        resolve();
      };
      if (hold) waiting.push(run);
      else run();
    });
  const backend: FileBackend = {
    load: () => Promise.resolve(Object.fromEntries(files)),
    set: (k, v) => answer(() => files.set(k, v)),
    remove: (k) => answer(() => files.delete(k)),
  };
  return { files, backend, flush: () => waiting.splice(0).forEach((f) => f()) };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

describe("desktop storage (files instead of localStorage)", () => {
  it("outside the desktop app the client storage is localStorage", () => {
    expect(isDesktop({})).toBe(false);
    expect(isDesktop({ __TAURI_INTERNALS__: {} })).toBe(true);
    const fake = memoryStorage();
    const g = globalThis as { localStorage?: Storage };
    const before = g.localStorage;
    g.localStorage = fake;
    try {
      expect(appStorage()).toBe(fake);
    } finally {
      g.localStorage = before;
    }
  });

  it("Pixi resolves the desktop page's /assets/… under tauri://localhost/, not tauri://assets/…", () => {
    const url = "/assets/units_minis/isr/isr_centurion.png";
    expect(path.toAbsolute(url, "tauri://localhost/")).toBe("tauri://assets/units_minis/isr/isr_centurion.png");
    const root = desktopAssetRoot("tauri://localhost/?scenario=golan67&vs=hotseat");
    expect(root).toBe("tauri://localhost/");
    expect(path.toAbsolute(url, "tauri://localhost/", root)).toBe("tauri://localhost/assets/units_minis/isr/isr_centurion.png");
  });

  it("reads the files synchronously and writes every change through", async () => {
    const { files, backend } = memoryFiles({ "cl.settings": '{"lang":"en"}', "cl.save.golan67": "S" });
    const session = memoryStorage();
    const s = await openDesktopStorage(backend, () => session);
    expect(s.getItem("cl.settings")).toBe('{"lang":"en"}');
    expect(s.length).toBe(2);
    expect([0, 1].map((i) => s.key(i)).sort()).toEqual(["cl.save.golan67", "cl.settings"]);
    s.setItem("cl.save.sinai67", "T");
    s.removeItem("cl.save.golan67");
    s.removeItem("cl.missing");
    await settle();
    expect(Object.fromEntries(files)).toEqual({ "cl.settings": '{"lang":"en"}', "cl.save.sinai67": "T" });
    expect(session.getItem(PENDING_KEY)).toBeNull();
  });

  it("a change still in flight at a navigation is replayed by the next page", async () => {
    const first = memoryFiles({ "cl.save.golan67": "old" }, true);
    const session = memoryStorage();
    const page1 = await openDesktopStorage(first.backend, () => session);
    page1.setItem("cl.save.golan67", "new");
    page1.setItem("cl.academy.progress", "P");
    page1.removeItem("cl.save.golan67");
    await settle();
    // The page navigates away: the held writes never reach the files.
    expect(JSON.parse(session.getItem(PENDING_KEY) ?? "{}")).toEqual({ "cl.save.golan67": null, "cl.academy.progress": "P" });
    const second = memoryFiles(Object.fromEntries(first.files));
    const page2 = await openDesktopStorage(second.backend, () => session);
    expect(page2.getItem("cl.save.golan67")).toBeNull();
    expect(page2.getItem("cl.academy.progress")).toBe("P");
    await settle();
    expect(Object.fromEntries(second.files)).toEqual({ "cl.academy.progress": "P" });
    expect(session.getItem(PENDING_KEY)).toBeNull();
  });

  it("the note of a key stays while a later change of it is in flight", async () => {
    const { backend, flush } = memoryFiles({}, true);
    const session = memoryStorage();
    const s = new FileStorage({}, backend, () => session);
    s.setItem("k", "1");
    s.setItem("k", "2");
    expect(JSON.parse(session.getItem(PENDING_KEY) ?? "{}")).toEqual({ k: "2" });
    await settle();
    flush();
    await settle();
    // The first write landed; the second (sent only now, one at a time) still keeps the note.
    expect(JSON.parse(session.getItem(PENDING_KEY) ?? "{}")).toEqual({ k: "2" });
    flush();
    await settle();
    expect(session.getItem(PENDING_KEY)).toBeNull();
  });
});
