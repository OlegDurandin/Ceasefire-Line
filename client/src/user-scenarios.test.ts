import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { listSaves } from "./ui/load-screen";
import { userRows, userScreenHtml } from "./ui/user-screen";
import {
  installUser,
  mediaType,
  memoryFolder,
  memoryStore,
  metaFromPackage,
  NOT_INSTALLED,
  overviewTile,
  removeUserSaves,
  sortUser,
  tauriStore,
  urlFolder,
  userIdOf,
  userRef,
  userPicture,
  userTitle,
  type Invoke,
  type UserMeta,
} from "./user-scenarios";

const ru = JSON.parse(readFileSync(new URL("../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
const golanScenario = readFileSync(new URL("../../data/scenarios/golan67/scenario.json", import.meta.url), "utf8");
const golanBriefing = readFileSync(new URL("../../data/scenarios/golan67/briefing.json", import.meta.url), "utf8");
const golanRu = readFileSync(new URL("../../data/scenarios/golan67/locale/ru.json", import.meta.url), "utf8");
const golanEn = readFileSync(new URL("../../data/scenarios/golan67/locale/en.json", import.meta.url), "utf8");
const enc = (s: string) => new TextEncoder().encode(s);

/** The files of a package of «Голаны-67» as the WASM check hands them over (manifest left out). */
function golanFiles(): Map<string, Uint8Array> {
  return new Map([
    ["scenario.json", enc(golanScenario)],
    ["briefing.json", enc(golanBriefing)],
    ["map.json", enc("{}")],
    ["locale/ru.json", enc(golanRu)],
    ["locale/en.json", enc(golanEn)],
    ["hillshade.png", new Uint8Array([0x89, 0x50, 0x4e, 0x47])],
  ]);
}
const MANIFEST = JSON.stringify({ format: "ceasefire-line-scenario", id: "golan67", package_version: 3 });

function meta(id: string, installed: string, over: Partial<UserMeta> = {}): UserMeta {
  return { ...metaFromPackage("golan67", MANIFEST, golanFiles(), [], new Date(installed)), id, ...over };
}

describe("user scenario references (stage 6: their own namespace)", () => {
  it("user:<id> names a user scenario; a built-in id is not one", () => {
    expect(userRef("golan67")).toBe("user:golan67");
    expect(userIdOf("user:golan67")).toBe("golan67");
    expect(userIdOf("golan67")).toBeNull();
    // Only package ids (a–z 0–9 _): nothing else reaches the store.
    expect(userIdOf("user:../x")).toBeNull();
    expect(userIdOf("user:")).toBeNull();
    expect(userIdOf("user:Golan")).toBeNull();
  });
});

describe("the record of a checked package", () => {
  it("keeps the revision, the start date, scenario.json, briefing.json and the own texts", () => {
    const m = metaFromPackage("golan67", MANIFEST, golanFiles(), ["tables differ"], new Date("2026-12-12T10:00:00Z"));
    expect(m.id).toBe("golan67");
    expect(m.packageVersion).toBe(3);
    expect(m.installed).toBe("2026-12-12T10:00:00.000Z");
    expect(m.startDate).toBe("1967-06-09");
    expect(m.scenario).toBe(golanScenario);
    expect(m.briefing).toBe(golanBriefing);
    expect(Object.keys(m.texts).sort()).toEqual(["en", "ru"]);
    expect(m.warnings).toEqual(["tables differ"]);
  });

  it("names the scenario from the package's texts in the language, else Russian, else its id", () => {
    const m = meta("golan67", "2026-12-12T10:00:00Z");
    expect(userTitle(m, "ru")).toBe(JSON.parse(golanRu)["scenario.golan67.name"]);
    expect(userTitle(m, "en")).toBe(JSON.parse(golanEn)["scenario.golan67.name"]);
    expect(userTitle({ ...m, texts: { ru: m.texts.ru! } }, "en")).toBe(JSON.parse(golanRu)["scenario.golan67.name"]);
    expect(userTitle({ ...m, texts: {} }, "ru")).toBe("golan67");
  });

  it("a package without scenario.json has no record", () => {
    const files = golanFiles();
    files.delete("scenario.json");
    expect(() => metaFromPackage("golan67", MANIFEST, files, [])).toThrow(/scenario.json/);
  });
});

describe("the store", () => {
  it("installs, asks before replacing a user scenario of the same id, lists and deletes", async () => {
    const store = memoryStore();
    const a = meta("golan67", "2026-12-10T10:00:00Z");
    expect(await installUser(store, a, enc("PK1"), false)).toBe("installed");
    const b = meta("golan67", "2026-12-11T10:00:00Z", { packageVersion: 4 });
    expect(await installUser(store, b, enc("PK2"), false)).toBe("exists");
    expect(new TextDecoder().decode((await store.archive("golan67"))!)).toBe("PK1");
    expect(await installUser(store, b, enc("PK2"), true)).toBe("installed");
    expect((await store.list()).map((m) => m.packageVersion)).toEqual([4]);
    expect(new TextDecoder().decode((await store.archive("golan67"))!)).toBe("PK2");
    await store.remove("golan67");
    expect(await store.list()).toEqual([]);
    expect(await store.archive("golan67")).toBeNull();
  });

  it("refuses an id outside the package alphabet", async () => {
    await expect(installUser(memoryStore(), meta("../golan", "2026-12-10T10:00:00Z"), enc("PK"), true)).rejects.toThrow(/bad package id/);
  });

  it("lists the newest install first", () => {
    const list = sortUser([meta("a", "2026-12-01T00:00:00Z"), meta("c", "2026-12-03T00:00:00Z"), meta("b", "2026-12-03T00:00:00Z")]);
    expect(list.map((m) => m.id)).toEqual(["b", "c", "a"]);
  });

  it("desktop: the archive goes as the raw body with its id, the record as JSON; a missing archive is null", async () => {
    const calls: { cmd: string; args: unknown; headers?: Record<string, string> }[] = [];
    const files = new Map<string, string | Uint8Array>();
    const invoke: Invoke = <T>(cmd: string, args?: unknown, options?: { headers: Record<string, string> }) => {
      calls.push({ cmd, args, headers: options?.headers });
      const a = args as { id?: string; meta?: string } | undefined;
      let out: unknown;
      if (cmd === "user_scenario_put_archive") files.set(`${options!.headers["x-scenario-id"]}.zip`, args as Uint8Array);
      else if (cmd === "user_scenario_put_meta") files.set(`${a!.id}.json`, a!.meta!);
      else if (cmd === "user_scenarios_list") out = [...files].filter(([k]) => k.endsWith(".json")).map(([, v]) => v).concat(["{damaged"]);
      else if (cmd === "user_scenario_archive") {
        const b = files.get(`${a!.id}.zip`);
        if (!b) return Promise.reject(new Error(NOT_INSTALLED));
        out = (b as Uint8Array).buffer;
      } else if (cmd === "user_scenario_remove") {
        files.delete(`${a!.id}.json`);
        files.delete(`${a!.id}.zip`);
      }
      return Promise.resolve(out as T);
    };
    const store = tauriStore(invoke);
    const m = meta("golan67", "2026-12-12T10:00:00Z");
    await store.put(m, enc("PK"));
    expect(calls.map((c) => c.cmd)).toEqual(["user_scenario_put_archive", "user_scenario_put_meta"]);
    expect(calls[0]!.headers).toEqual({ "x-scenario-id": "golan67" });
    expect(calls[0]!.args).toBeInstanceOf(Uint8Array);
    // A damaged record is skipped.
    expect((await store.list()).map((x) => x.id)).toEqual(["golan67"]);
    expect(new TextDecoder().decode((await store.archive("golan67"))!)).toBe("PK");
    await store.remove("golan67");
    expect(await store.archive("golan67")).toBeNull();
    await expect(tauriStore(() => Promise.reject(new Error("disk full"))).archive("x")).rejects.toThrow(/disk full/);
  });
});

describe("the files of a scenario as the game reads them", () => {
  it("a user scenario: texts from memory, each picture one object URL of its type, a missing file a URL that fails", async () => {
    const made: Blob[] = [];
    const folder = memoryFolder(golanFiles(), (b) => {
      made.push(b);
      return `blob:test/${made.length}`;
    });
    expect(JSON.parse((await folder.text("scenario.json"))!)).toEqual(JSON.parse(golanScenario));
    expect(await folder.text("events.json")).toBeUndefined();
    expect(folder.url("hillshade.png")).toBe("blob:test/1");
    expect(folder.url("hillshade.png")).toBe("blob:test/1");
    expect(made).toHaveLength(1);
    expect(made[0]!.type).toBe("image/png");
    expect(folder.url("tiles/0/0_0.webp")).toMatch(/^blob:missing\//);
  });

  it("a built-in scenario: its URL folder", async () => {
    const folder = urlFolder("/data/scenarios/golan67", (u) => Promise.resolve(u));
    expect(await folder.text("map.json")).toBe("/data/scenarios/golan67/map.json");
    expect(folder.url("tiles/0/0_0.webp")).toBe("/data/scenarios/golan67/tiles/0/0_0.webp");
  });

  it("media types by extension", () => {
    expect(mediaType("tiles/1/0_0.webp")).toBe("image/webp");
    expect(mediaType("a.JPG")).toBe("image/jpeg");
    expect(mediaType("LICENSE-DATA.md")).toBe("text/markdown");
    expect(mediaType("x.bin")).toBe("application/octet-stream");
  });
});

describe("«Пользовательские» in the menu", () => {
  it("a row per package: the card speaks with the package's texts, its id is user:<id>", () => {
    const rows = userRows([meta("golan67", "2026-12-12T10:00:00Z")], ru, "ru", 30);
    expect(rows).toHaveLength(1);
    expect(rows[0]!.card.id).toBe("user:golan67");
    expect(rows[0]!.card.name).toBe(JSON.parse(golanRu)["scenario.golan67.name"]);
    expect(rows[0]!.card.sideKeys).toEqual(["isr", "syr"]);
    expect(rows[0]!.version).toBe(3);
    const html = userScreenHtml(rows, "user:golan67", { kind: "none" }, ru);
    expect(html).toContain('data-user="user:golan67"');
    expect(html).toContain(ru["ui.user.install"]!);
    expect(html).not.toMatch(/id="us-vs-ai" disabled/);
  });

  it("an empty list explains packages; only «Установить пакет…» and «Назад» work", () => {
    const html = userScreenHtml([], null, { kind: "none" }, ru);
    expect(html).toContain(ru["ui.user.none"]!);
    expect(html).toMatch(/id="us-vs-ai" disabled/);
    expect(html).toMatch(/id="us-delete" disabled/);
    expect(html).not.toMatch(/id="us-install" disabled/);
  });

  it("a rejected package shows why; a package with warnings asks first", () => {
    const err = userScreenHtml([], null, { kind: "error", text: "Пакет bad.zip не установлен", detail: "`hillshade.png`: Invalid checksum" }, ru);
    expect(err).toContain('role="alert"');
    expect(err).toContain("Invalid checksum");
    const ask = userScreenHtml([], null, { kind: "install", name: "Голаны", warnings: ["balance may differ"], replaces: true }, ru);
    expect(ask).toContain("us-install-yes");
    expect(ask).toContain("balance may differ");
  });

  it("the card's picture: the package's card.webp, else the build's illustration, else the map overview, else the name plate", () => {
    const card = new Uint8Array([0x52, 0x49, 0x46, 0x46]);
    const tile = new Uint8Array([1, 2, 3]);
    const tiles = JSON.stringify({ format: "webp", levels: [{ z: 0, cols: 5, rows: 5 }, { z: 3, cols: 1, rows: 1 }] });
    expect(overviewTile(tiles)).toBe("tiles/3/0_0.webp");
    expect(overviewTile(JSON.stringify({ format: "webp", levels: [{ z: 0, cols: 2, rows: 1 }] }))).toBeNull();
    expect(overviewTile("not json")).toBeNull();
    const files = golanFiles();
    files.set("tiles.json", enc(tiles));
    files.set("tiles/3/0_0.webp", tile);
    files.set("card.webp", card);
    const m = metaFromPackage("golan67", MANIFEST, files, []);
    expect(m.card).toBe("data:image/webp;base64,UklGRg==");
    expect(m.preview).toBe("data:image/webp;base64,AQID");
    const art = (id: string) => (id === "briefing_golan67" ? "/assets/briefing/briefing_golan67.webp" : null);
    expect(userPicture(m, art)).toBe(m.card);
    expect(userPicture({ ...m, card: null }, art)).toBe("/assets/briefing/briefing_golan67.webp");
    expect(userPicture({ ...m, card: null }, () => null)).toBe(m.preview);
    // A record from before the pictures: the illustration or nothing.
    const old = { ...m, card: undefined, preview: undefined };
    expect(userPicture(old, () => null)).toBeNull();
    const rows = userRows([m], ru, "ru", 30, {}, art);
    expect(rows[0]!.card.image).toBe(m.card);
    expect(userScreenHtml(rows, "user:golan67", { kind: "none" }, ru)).toContain(`<img src="${m.card}"`);
    const plain = userRows([old], ru, "ru", 30);
    expect(userScreenHtml(plain, "user:golan67", { kind: "none" }, ru)).toContain("ss-noimg");
  });

  it("deleting a user scenario forgets its autosave and every key of user:<id>, nothing else", () => {
    const kept = ["cl.save.golan67", "cl.save.user:golan67x", "cl.settings", "other.user:golan67"];
    const gone = ["cl.save.user:golan67", "cl.editor.user:golan67"];
    const store = new Map([...kept, ...gone].map((k) => [k, "{}"]));
    const storage = {
      get length() {
        return store.size;
      },
      key: (i: number) => [...store.keys()][i] ?? null,
      removeItem: (k: string) => void store.delete(k),
    } as Storage;
    expect(removeUserSaves(storage, "golan67").sort()).toEqual([...gone].sort());
    expect([...store.keys()].sort()).toEqual([...kept].sort());
  });

  it("a save of a user scenario that is not installed says so in «Загрузить игру»", () => {
    const store = new Map([["cl.save.user:golan67", JSON.stringify({ commands: [{ type: "end_phase" }], facing: {}, ai: null, meta: { turn: 2, side: 0 } })]]);
    const storage = () =>
      ({
        get length() {
          return store.size;
        },
        key: (i: number) => [...store.keys()][i] ?? null,
        getItem: (k: string) => store.get(k) ?? null,
      }) as Storage;
    const [row] = listSaves(storage, [], ru);
    expect(row!.id).toBe("user:golan67");
    expect(row!.name).toBe(ru["ui.user.not_installed"]!.replace("{id}", "golan67"));
    // Installed: its card's name.
    const rows = userRows([meta("golan67", "2026-12-12T10:00:00Z")], ru, "ru", 30);
    expect(listSaves(storage, rows.map((r) => r.card), ru)[0]!.name).toBe(rows[0]!.card.name);
  });
});
