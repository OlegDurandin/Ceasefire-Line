import { describe, expect, it } from "vitest";

import { CARD_FILE, FOLDER_NAME, NOT_FOUND, devBackend, pack, tauriBackend, unpack, type BuiltinIndex, type DesktopDeps, type Fetch, type Invoke } from "./backend";
import { keepFormat } from "./json-keep";
import { parseSource, sourceValue } from "./new-dialog";
import { homeHtml } from "./home";

const enc = (s: string) => new TextEncoder().encode(s);
const dec = (b: Uint8Array) => new TextDecoder().decode(b);

/** A dev server in memory: GET by URL, POSTs recorded. */
function server(get: Record<string, string>, status: Record<string, number> = {}) {
  const calls: { url: string; method: string; body?: string | Uint8Array }[] = [];
  const fetch: Fetch = async (url, init) => {
    calls.push({ url, method: init?.method ?? "GET", ...(init?.body !== undefined ? { body: init.body } : {}) });
    const key = url.split("&job=")[0]!;
    const code = status[url] ?? status[key] ?? (url in get || init?.method ? 200 : 404);
    const text = get[url] ?? (code === 200 ? "ok" : "bad request");
    return { ok: code === 200, status: code, text: async () => text, arrayBuffer: async () => enc(text).buffer as ArrayBuffer };
  };
  return { fetch, calls };
}

describe("editor backend: dev server", () => {
  it("a build without the academy offers every folder for copying", async () => {
    const { fetch } = server({ "/__editor/scenarios": JSON.stringify(["demo"]) });
    expect(await devBackend(fetch, "/", () => {}).copySources()).toEqual([{ id: "demo", origin: "work" }]);
  });

  it("lists, reads and saves through the /__editor endpoints", async () => {
    const { fetch, calls } = server({
      "/__editor/scenarios": JSON.stringify(["academy_01_cyprus74", "demo", "golan67"]),
      "/__editor/files?scenario=demo": JSON.stringify(["map.json", "scenario.json"]),
      "/data/scenarios/demo/map.json": "M",
      "/data/academy.json": JSON.stringify({ lessons: [{ id: "academy_01_cyprus74", status: "available" }] }),
    });
    const b = devBackend(fetch, "/", () => {});
    expect(b.kind).toBe("dev");
    expect(b.hintCancel).toBe(false);
    // The editor opens an academy lesson in place on the dev server, but «Копия» does not offer it (designer 2026-12-17).
    expect(await b.list()).toEqual(["academy_01_cyprus74", "demo", "golan67"]);
    expect(await b.copySources()).toEqual([
      { id: "demo", origin: "work" },
      { id: "golan67", origin: "work" },
    ]);
    expect(await b.files("demo")).toEqual(["map.json", "scenario.json"]);
    expect(dec(await b.readFile("demo", "map.json"))).toBe("M");
    await expect(b.readFile("demo", "nope.json")).rejects.toThrow("bad request");
    await b.save("demo", "scenario.json", { id: "demo" });
    expect(calls.at(-1)).toEqual({ url: "/__editor/save?scenario=demo&file=scenario.json", method: "POST", body: '{"id":"demo"}' });
    // The game reads the folder by URL.
    const folder = await b.folder("demo");
    expect(folder.url("tiles/0/0_0.webp")).toBe("/data/scenarios/demo/tiles/0/0_0.webp");
    expect(await folder.text("map.json")).toBe("M");
    expect(await folder.text("missing.json")).toBeUndefined();
  });

  it("keeps the server's error text (the editor shows it as before)", async () => {
    const { fetch } = server({}, { "/__editor/save?scenario=demo&file=map.json": 400, "/__editor/new": 400, "/__editor/card?scenario=demo": 400 });
    const b = devBackend(fetch, "/", () => {});
    await expect(b.save("demo", "map.json", {})).rejects.toThrow("map.json: bad request");
    await expect(b.create({ id: "x", name: { ru: "X" }, from: { kind: "copy", scenario: "demo" } })).rejects.toThrow(/^bad request$/);
    await expect(b.putCard("demo", enc("RIFF"))).rejects.toThrow(/^bad request$/);
  });

  it("creates, installs (base64), adds to the menu, downloads the package", async () => {
    const { fetch, calls } = server({}, { "/__editor/import?scenario=taken&replace=0": 409 });
    const downloads: string[] = [];
    const b = devBackend(fetch, "/", (_b, name) => downloads.push(name));
    expect(await b.create({ id: "x", name: { ru: "X" }, from: { kind: "copy", scenario: "demo" } })).toBe("created");
    expect(await b.install("demo", new Map([["map.json", enc("M")]]), false)).toBe("installed");
    expect(calls.at(-1)!.url).toBe("/__editor/import?scenario=demo&replace=0");
    expect(JSON.parse(calls.at(-1)!.body as string)).toEqual({ files: { "map.json": "TQ==" } });
    expect(await b.install("taken", new Map([["map.json", enc("M")]]), false)).toBe("exists");
    await b.addToMenu!("demo");
    expect(calls.at(-1)).toMatchObject({ url: "/__editor/menu?scenario=demo", method: "POST" });
    expect(await b.savePackage(enc("PK"), "demo.zip")).toBe("demo.zip");
    expect(downloads).toEqual(["demo.zip"]);
  });

  it("the card picture: a URL of the folder's file, or none", async () => {
    const { fetch } = server({ "/__editor/pictures?scenario=demo": JSON.stringify({ briefing: ["golan67"], card: true }), "/__editor/pictures?scenario=bare": JSON.stringify({ briefing: [], card: false }) });
    const b = devBackend(fetch, "/", () => {});
    const p = await b.pictures("demo");
    expect(p.briefing).toEqual(["golan67"]);
    expect(p.card).toMatch(/^\/data\/scenarios\/demo\/card\.webp\?v=\d+$/);
    expect((await b.pictures("bare")).card).toBeNull();
  });

  it("the hint: starts `sim` and polls the job", async () => {
    let polls = 0;
    const result = { runs: 2, vp_margins_by_date: [1, 2], sudden_death_share: 0, sudden_death_wins: [0, 0], wins: [0.5, 0.5], draws: 0 };
    const fetch: Fetch = async (url, init) => {
      if (init?.method === "POST") return { ok: true, status: 200, text: async () => JSON.stringify({ job: "7" }), arrayBuffer: async () => new ArrayBuffer(0) };
      polls++;
      const body = polls < 2 ? { state: "running" } : { state: "done", result };
      expect(url).toBe("/__editor/hint?job=7");
      return { ok: true, status: 200, text: async () => JSON.stringify(body), arrayBuffer: async () => new ArrayBuffer(0) };
    };
    const b = devBackend(fetch, "/", () => {}, 1);
    expect(await b.hint("demo", 2, 1)).toEqual(result);
    expect(polls).toBe(2);
  });
});

/** The desktop app's commands in memory (desktop/src-tauri/src/editor.rs, hint.rs). */
function desktop(builtin: BuiltinIndex, bundle: Record<string, string>, opts: { installed?: string[]; hint?: { state: string; done?: number; total?: number; result?: unknown; error?: string }[] } = {}) {
  const store = new Map<string, Map<string, Uint8Array>>();
  const calls: { cmd: string; args?: unknown; headers?: Record<string, string> }[] = [];
  let picked: Uint8Array = new Uint8Array();
  const hint = [...(opts.hint ?? [])];
  const invoke = (async (cmd: string, args?: unknown, options?: { headers: Record<string, string> }) => {
    calls.push({ cmd, args, ...(options ? { headers: options.headers } : {}) });
    const a = args as Record<string, unknown>;
    const h = options?.headers ?? {};
    switch (cmd) {
      case "editor_list":
        return [...store.keys()].sort();
      case "editor_read_folder": {
        const f = store.get(a.id as string);
        if (!f) throw NOT_FOUND;
        return pack([...f].sort(([a], [b]) => (a < b ? -1 : 1))).buffer;
      }
      case "editor_read_file": {
        const b = store.get(a.id as string)?.get(a.path as string);
        if (!b) throw NOT_FOUND;
        return [...b];
      }
      case "editor_write_file":
        store.get(h["x-scenario-id"]!)!.set(h["x-path"]!, args as Uint8Array);
        return null;
      case "editor_remove_file":
        store.get(a.id as string)?.delete(a.path as string);
        return null;
      case "editor_put_folder": {
        const id = h["x-scenario-id"]!;
        if (store.has(id) && h["x-replace"] !== "1") return "exists";
        store.set(id, unpack(args as Uint8Array));
        return "installed";
      }
      case "editor_remove":
        store.delete(a.id as string);
        return null;
      case "editor_pick_map_folder":
        return picked.buffer;
      case "editor_save_package":
        return `/Users/me/${h["x-file-name"]}`;
      case "editor_hint_start":
        return 3;
      case "editor_hint_poll":
        return hint.shift() ?? { state: "failed", error: "no more" };
      case "editor_hint_cancel":
        return null;
    }
    throw new Error(`unknown command ${cmd}`);
  }) as Invoke;
  const deps: DesktopDeps = {
    invoke,
    bundleText: async (p) => (p === "data/editor-builtin.json" ? JSON.stringify(builtin) : bundle[p]),
    bundleBytes: async (p) => (p in bundle ? enc(bundle[p]!) : undefined),
    tables: async () => ({ rules: "R", terrain: "T", units: "U", tech: "X", ai: "A" }),
    installed: async (id) => (opts.installed ?? []).includes(id),
    objectUrl: () => "blob:card",
    pollMs: 1,
  };
  return { backend: tauriBackend(deps), store, calls, pick: (b: Uint8Array) => (picked = b) };
}

const builtin: BuiltinIndex = {
  scenarios: { academy_01_cyprus74: ["map.json", "scenario.json"], golan67: ["map.json", "scenario.json", "locale/ru.json", "tutorial.json"] },
  profiles: ["mapgen-golan67.json"],
  briefing: ["golan67_brief"],
};
const bundle = {
  "data/scenarios/golan67/map.json": '{"labels":[]}',
  "data/scenarios/golan67/scenario.json": '{"id":"golan67","sides":[{"id":0,"key":"israel","color":"#123456"},{"id":1,"key":"syria"}]}',
  "data/scenarios/golan67/locale/ru.json": '{"scenario.golan67.name":"Голаны"}',
  "data/scenarios/golan67/tutorial.json": "{}",
  "data/mapgen-golan67.json": '{"road_exceptions":[]}',
  // Designer 2026-12-17: academy lessons are not offered for copying.
  "data/academy.json": JSON.stringify({ lessons: [{ id: "academy_01_cyprus74", status: "available" }] }),
};

describe("editor backend: desktop app", () => {
  it("packs files as editor.rs does", () => {
    expect([...pack([["a", new Uint8Array([7])]])]).toEqual([1, 0, 0, 0, 97, 1, 0, 0, 0, 7]);
    const files = new Map([
      ["map.json", enc("{}")],
      ["tiles/0/0_0.webp", new Uint8Array([1, 2, 3])],
      ["locale/ru.json", enc("{\"k\":\"ключ\"}")],
    ]);
    expect(unpack(pack(files))).toEqual(files);
    expect(unpack(new Uint8Array())).toEqual(new Map());
    expect(() => unpack(pack(files).subarray(0, 10))).toThrow("cut short");
  });

  it("copies a built-in scenario under a new id, never in place", async () => {
    const d = desktop(builtin, bundle);
    expect(await d.backend.copySources()).toEqual([{ id: "golan67", origin: "builtin" }]);
    expect(await d.backend.create({ id: "my_golan", name: { ru: "Мои Голаны" }, from: { kind: "copy", scenario: "golan67" } }, { origin: "builtin" })).toBe("created");
    const f = d.store.get("my_golan")!;
    // Lesson files are left out; keys and the id follow the new id.
    expect([...f.keys()].sort()).toEqual(["locale/ru.json", "map.json", "scenario.json"]);
    expect(JSON.parse(dec(f.get("scenario.json")!)).id).toBe("my_golan");
    expect(dec(f.get("locale/ru.json")!)).toContain("scenario.my_golan.name");
    expect(d.store.has("golan67")).toBe(false);
    // Working scenarios are copy sources too; a taken id is «exists».
    expect(await d.backend.copySources()).toEqual([
      { id: "my_golan", origin: "work" },
      { id: "golan67", origin: "builtin" },
    ]);
    expect(await d.backend.create({ id: "my_golan", name: { ru: "X" }, from: { kind: "copy", scenario: "golan67" } }, { origin: "builtin" })).toBe("exists");
    expect(await d.backend.create({ id: "second", name: { ru: "X" }, from: { kind: "copy", scenario: "my_golan" } }, { origin: "work" })).toBe("created");
    expect(JSON.parse(dec(d.store.get("second")!.get("scenario.json")!)).id).toBe("second");
  });

  it("makes a scenario from a map folder picked in the system dialog", async () => {
    const d = desktop(builtin, bundle);
    expect(await d.backend.pickMapFolder!()).toBeNull();
    d.pick(pack([[FOLDER_NAME, enc("golan-map")], ["map.json", enc('{"geo":{"hex_km":10},"labels":[{"key":"place.x"}]}')], ["locale/ru.json", enc('{"place.x":"Икс"}')], ["tiles/0/0_0.webp", enc("W")]]));
    const map = await d.backend.pickMapFolder!();
    expect(map!.name).toBe("golan-map");
    expect(Object.keys(map!.files).sort()).toEqual(["locale/ru.json", "map.json", "tiles/0/0_0.webp"]);
    const spec = { id: "new_one", name: { ru: "Новый" }, from: { kind: "map" as const, dir: map!.name }, startDate: "1967-06-09", sides: ["israel", "syria"] as [string, string] };
    await expect(d.backend.create(spec)).rejects.toThrow("no map folder");
    expect(await d.backend.create(spec, { map: map!, seed: 5 })).toBe("created");
    const f = d.store.get("new_one")!;
    const scn = JSON.parse(dec(f.get("scenario.json")!));
    expect(scn.id).toBe("new_one");
    // A side takes the look of a built-in side of the same key.
    expect(scn.sides[0].color).toBe("#123456");
    expect(JSON.parse(dec(f.get("locale/ru.json")!))["place.x"]).toBe("Икс");
    expect(f.has("tiles/0/0_0.webp")).toBe(true);
  });

  it("saves keeping the file's formatting, the card as a file", async () => {
    const d = desktop(builtin, bundle);
    const original = '{\n    "id": "demo",\n    "sides": [ {"id": 0}, {"id": 1} ],\n    "turns": 10\n}\n';
    d.store.set("demo", new Map([["scenario.json", enc(original)], ["map.json", enc("{}")]]));
    const doc = { id: "demo", sides: [{ id: 0 }, { id: 1 }], turns: 12 };
    await d.backend.save("demo", "scenario.json", doc);
    // The same bytes as the dev server writes (vite.config.ts: keepFormat of the file on disk).
    const saved = dec(d.store.get("demo")!.get("scenario.json")!);
    expect(saved).toBe(keepFormat(original, doc));
    expect(saved).not.toBe(JSON.stringify(doc, null, 2) + "\n");
    // A new document (the first own text).
    await d.backend.save("demo", "locale/ru.json", { a: "б" });
    expect(JSON.parse(dec(d.store.get("demo")!.get("locale/ru.json")!))).toEqual({ a: "б" });
    expect((await d.backend.pictures("demo")).card).toBeNull();
    await d.backend.putCard("demo", enc("RIFF....WEBP"));
    expect(await d.backend.pictures("demo")).toEqual({ briefing: ["golan67_brief"], card: "blob:card" });
    await d.backend.deleteCard("demo");
    expect(d.store.get("demo")!.has(CARD_FILE)).toBe(false);
    const write = d.calls.find((c) => c.cmd === "editor_write_file")!;
    expect(write.headers).toEqual({ "x-scenario-id": "demo", "x-path": "scenario.json" });
  });

  it("the check: the folder's checked files, the bake profiles, «Пользовательские» as the menu", async () => {
    const d = desktop(builtin, bundle, { installed: ["demo"] });
    d.store.set("demo", new Map([["scenario.json", enc("{}")], ["map.json", enc("{}")], ["tiles/0/0_0.webp", enc("W")], ["locale/en.json", enc("{}")]]));
    expect(await d.backend.checkContext("demo")).toEqual({
      files: ["locale/en.json", "map.json", "scenario.json"],
      profiles: { "data/mapgen-golan67.json": '{"road_exceptions":[]}' },
      menu: true,
    });
    d.store.set("other", new Map([["scenario.json", enc("{}")]]));
    expect((await d.backend.checkContext("other")).menu).toBe(false);
    expect(d.backend.addToMenu).toBeUndefined();
  });

  it("installs a checked package, exports through the save dialog, removes", async () => {
    const d = desktop(builtin, bundle);
    const files = new Map([["scenario.json", enc("{}")], ["map.json", enc("{}")]]);
    expect(await d.backend.install("pkg", files, false)).toBe("installed");
    expect(await d.backend.install("pkg", files, false)).toBe("exists");
    expect(await d.backend.install("pkg", files, true)).toBe("installed");
    expect(await d.backend.files("pkg")).toEqual(["map.json", "scenario.json"]);
    expect(await d.backend.savePackage(enc("PK"), "pkg.zip")).toBe("/Users/me/pkg.zip");
    await d.backend.remove!("pkg");
    expect(await d.backend.list()).toEqual([]);
  });

  it("the native hint: progress, result, cancel", async () => {
    const result = { runs: 2, vp_margins_by_date: [3], sudden_death_share: 0.5, sudden_death_wins: [0.5, 0], wins: [1, 0], draws: 0 };
    const d = desktop(builtin, bundle, { hint: [{ state: "running", done: 0, total: 2 }, { state: "running", done: 1, total: 2 }, { state: "done", result }] });
    const seen: number[] = [];
    expect(await d.backend.hint("demo", 2, 1, (done) => seen.push(done))).toEqual(result);
    expect(seen).toEqual([0, 1]);
    // The client's tables go with the start (hint.rs `HintData`).
    expect(d.calls.find((c) => c.cmd === "editor_hint_start")!.args).toEqual({ id: "demo", runs: 2, seed: 1, data: { rules: "R", terrain: "T", units: "U", tech: "X", ai: "A" } });
    const c = desktop(builtin, bundle, { hint: [{ state: "running", done: 0, total: 9 }, { state: "cancelled" }] });
    const stop = new AbortController();
    const run = c.backend.hint("demo", 9, 1, () => stop.abort(), stop.signal);
    await expect(run).rejects.toThrow("cancelled");
    expect(c.calls.some((x) => x.cmd === "editor_hint_cancel" && (x.args as { job: number }).job === 3)).toBe(true);
    const f = desktop(builtin, bundle, { hint: [{ state: "failed", error: "bad scenario" }] });
    await expect(f.backend.hint("demo", 1, 1)).rejects.toThrow("bad scenario");
  });

  it("the game reads a working scenario from memory", async () => {
    const d = desktop(builtin, bundle);
    d.store.set("demo", new Map([["scenario.json", enc('{"id":"demo"}')], ["map.json", enc("{}")]]));
    const folder = await d.backend.folder("demo");
    expect(await folder.text("scenario.json")).toBe('{"id":"demo"}');
    expect(await folder.text("events.json")).toBeUndefined();
  });
});

describe("new scenario dialog and the desktop start screen", () => {
  it("copy sources keep their origin", () => {
    expect(parseSource(sourceValue({ id: "golan67", origin: "builtin" }))).toEqual({ id: "golan67", origin: "builtin" });
    expect(parseSource("work:my_1")).toEqual({ id: "my_1", origin: "work" });
    expect(parseSource("disk:../x")).toBeNull();
  });

  it("the start screen lists working scenarios and names a missing one", () => {
    const t = (k: string) => ({ "editor.home.missing": "нет «{id}»" })[k] ?? k;
    const html = homeHtml(["a_1", "b<2"], t, "golan67");
    expect(html).toContain('data-id="a_1"');
    expect(html).toContain("b&lt;2");
    expect(html).toContain("нет «golan67»");
    expect(homeHtml([], t, null)).toContain("editor.home.empty");
  });
});
