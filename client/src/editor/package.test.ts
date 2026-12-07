import { describe, expect, it } from "vitest";

import { exportScenario, installScenario, openScenario, toBase64, type FilesSink, type PackageCore, type PackageIO } from "./package";

class Files implements FilesSink {
  map = new Map<string, Uint8Array>();
  add(path: string, bytes: Uint8Array) {
    this.map.set(path, bytes);
  }
}

const enc = (s: string) => new TextEncoder().encode(s);

function io(files: Record<string, string>, posts: { url: string; body: string }[] = [], status = 200): PackageIO {
  return {
    bytes: async (url) => {
      if (!(url in files)) throw new Error(`404 ${url}`);
      return enc(files[url]!);
    },
    text: async (url) => {
      if (!(url in files)) throw new Error(`404 ${url}`);
      return files[url]!;
    },
    post: async (url, body) => {
      posts.push({ url, body });
      return { status, text: status === 200 ? "installed" : "exists" };
    },
  };
}

const served = {
  "/__editor/files?scenario=demo": JSON.stringify(["map.json", "scenario.json", "tiles/0/a.webp"]),
  "/data/scenarios/demo/map.json": "M",
  "/data/scenarios/demo/scenario.json": "S",
  "/data/scenarios/demo/tiles/0/a.webp": "T",
  "/data/package.json": JSON.stringify({ tables: ["rules.json", "units.json"] }),
  "/data/rules.json": "R",
  "/data/units.json": "U",
  "/data/locale/ru.json": JSON.stringify({ "ui.ok": "ОК" }),
  "/data/locale/en.json": JSON.stringify({ "ui.ok": "OK" }),
};

describe("scenario package in the editor", () => {
  it("exports the folder's listed files with the shared tables", async () => {
    let seen: { id: string; files: Files; tables: Files; config: string; locales: string } | undefined;
    const core: PackageCore = {
      newFiles: () => new Files(),
      exportPackage: (id, _rev, config, files, tables, locales) => {
        seen = { id, config, files: files as Files, tables: tables as Files, locales };
        return enc("ZIP");
      },
      openPackage: () => {
        throw new Error("unused");
      },
    };
    const zip = await exportScenario(io(served), core, "/", "demo");
    expect(new TextDecoder().decode(zip)).toBe("ZIP");
    expect(seen!.id).toBe("demo");
    expect([...seen!.files.map.keys()]).toEqual(["map.json", "scenario.json", "tiles/0/a.webp"]);
    expect([...seen!.tables.map.keys()]).toEqual(["rules.json", "units.json"]);
    // Designer 2026-12-07: the common texts of every interface language, for the completeness check.
    expect(JSON.parse(seen!.locales)).toEqual({ ru: { "ui.ok": "ОК" }, en: { "ui.ok": "OK" } });
  });

  it("returns the core's refusal as an error, installs nothing", async () => {
    const posts: { url: string; body: string }[] = [];
    const core: PackageCore = {
      newFiles: () => new Files(),
      exportPackage: () => enc(""),
      openPackage: () => {
        throw new Error("`map.json`: SHA-256 abc, manifest.json says def — the file is damaged or changed");
      },
    };
    const r = await openScenario(io(served, posts), core, "/", enc("PK"));
    expect(r).toEqual({ ok: false, error: expect.stringContaining("SHA-256") });
    expect(posts).toEqual([]);
  });

  it("opens an accepted package and posts its files as base64", async () => {
    const core: PackageCore = {
      newFiles: () => new Files(),
      exportPackage: () => enc(""),
      openPackage: () => ({
        id: () => "demo",
        manifestJson: () => "{}",
        warnings: () => [],
        paths: () => ["map.json"],
        file: () => enc("M"),
      }),
    };
    const posts: { url: string; body: string }[] = [];
    const r = await openScenario(io(served, posts), core, "/", enc("PK"));
    if (!r.ok) throw new Error(r.error);
    expect(await installScenario(io(served, posts), r.id, r.files, false)).toBe("installed");
    expect(posts[0]!.url).toBe("/__editor/import?scenario=demo&replace=0");
    expect(JSON.parse(posts[0]!.body)).toEqual({ files: { "map.json": "TQ==" } });
    expect(await installScenario(io(served, [], 409), r.id, r.files, false)).toBe("exists");
  });

  it("base64 survives large files", () => {
    const big = new Uint8Array(100_000).map((_, i) => i % 251);
    expect(Buffer.from(toBase64(big), "base64").equals(Buffer.from(big))).toBe(true);
  });
});
