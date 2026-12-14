import { describe, expect, it } from "vitest";

import { exportScenario, openScenario, toBase64, type FilesSink, type PackageCore, type PackageIO } from "./package";

class Files implements FilesSink {
  map = new Map<string, Uint8Array>();
  add(path: string, bytes: Uint8Array) {
    this.map.set(path, bytes);
  }
}

const enc = (s: string) => new TextEncoder().encode(s);

function io(files: Record<string, string>): PackageIO {
  return {
    bytes: async (url) => {
      if (!(url in files)) throw new Error(`404 ${url}`);
      return enc(files[url]!);
    },
    text: async (url) => {
      if (!(url in files)) throw new Error(`404 ${url}`);
      return files[url]!;
    },
  };
}

const served = {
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
    // The editor's backend lists and reads the folder (backend.ts).
    const src = {
      files: async (id: string) => (id === "demo" ? ["map.json", "scenario.json", "tiles/0/a.webp"] : []),
      readFile: async (id: string, p: string) => enc((served as Record<string, string>)[`/data/scenarios/${id}/${p}`]!),
    };
    const zip = await exportScenario(io(served), core, "/", "demo", src);
    expect(new TextDecoder().decode(zip)).toBe("ZIP");
    expect(seen!.id).toBe("demo");
    expect([...seen!.files.map.keys()]).toEqual(["map.json", "scenario.json", "tiles/0/a.webp"]);
    expect([...seen!.tables.map.keys()]).toEqual(["rules.json", "units.json"]);
    // Designer 2026-12-07: the common texts of every interface language, for the completeness check.
    expect(JSON.parse(seen!.locales)).toEqual({ ru: { "ui.ok": "ОК" }, en: { "ui.ok": "OK" } });
  });

  it("returns the core's refusal as an error", async () => {
    const core: PackageCore = {
      newFiles: () => new Files(),
      exportPackage: () => enc(""),
      openPackage: () => {
        throw new Error("`map.json`: SHA-256 abc, manifest.json says def — the file is damaged or changed");
      },
    };
    const r = await openScenario(io(served), core, "/", enc("PK"));
    expect(r).toEqual({ ok: false, error: expect.stringContaining("SHA-256") });
  });

  it("opens an accepted package", async () => {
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
    const r = await openScenario(io(served), core, "/", enc("PK"));
    if (!r.ok) throw new Error(r.error);
    expect(r.id).toBe("demo");
    expect([...r.files.keys()]).toEqual(["map.json"]);
  });

  it("base64 survives large files", () => {
    const big = new Uint8Array(100_000).map((_, i) => i % 251);
    expect(Buffer.from(toBase64(big), "base64").equals(Buffer.from(big))).toBe(true);
  });
});
