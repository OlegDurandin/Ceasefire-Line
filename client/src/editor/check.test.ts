import { describe, expect, it } from "vitest";

import { checkFiles, checkHtml, counts, findingLinks, findingText, menuFinding, type Finding, type Link } from "./check";
import { reviewScenario, type FilesSink, type PackageCore, type PackageIO } from "./package";

const enc = (s: string) => new TextEncoder().encode(s);
const dec = (b: Uint8Array | undefined) => new TextDecoder().decode(b);

describe("«Проверка» (stage 6 step 7)", () => {
  it("checks the files on disk with the changed documents over them", () => {
    const disk = new Map([
      ["scenario.json", enc('{\n  "id": "demo",\n  "last_turn": 5.0\n}\n')],
      ["map.json", enc('{"hex_km": 5.0}')],
      ["tiles.json", enc("{}")],
    ]);
    const files = checkFiles(disk, [
      ["scenario.json", { id: "demo", last_turn: 6 }],
      ["map.json", { hex_km: 5 }],
      ["events.json", { events: [] }],
      ["briefing.json", undefined],
    ]);
    // Changed: the editor's document; unchanged by content: the file's own bytes; new: added.
    expect(JSON.parse(dec(files.get("scenario.json")))).toEqual({ id: "demo", last_turn: 6 });
    expect(dec(files.get("map.json"))).toBe('{"hex_km": 5.0}');
    expect(JSON.parse(dec(files.get("events.json")))).toEqual({ events: [] });
    expect(files.has("briefing.json")).toBe(false);
    expect(dec(files.get("tiles.json"))).toBe("{}");
  });

  it("leads each finding to its place: unit, record, tab, hexes, texts, menu", () => {
    const units = [{ hex: [3, 4] as [number, number] }];
    const events = { events: [{ id: "e1" }], decisions: [{ id: "d1" }] };
    const issue = (kind: string, rest: Record<string, unknown>, area: Finding["area"], hexes?: [number, number][]): Finding => ({ level: "error", area, message: kind, issue: { kind, ...rest }, ...(hexes ? { hexes } : {}) });
    expect(findingLinks(issue("off_map", { unit: 0, hex: [99, 99] }, "units", [[99, 99]]), units, events)).toEqual([
      { kind: "unit", unit: 0, hex: [3, 4] },
      { kind: "hex", hex: [99, 99] },
    ]);
    // The unit's own hex is not linked twice.
    expect(findingLinks(issue("impassable", { unit: 0, hex: [3, 4] }, "units", [[3, 4]]), units, events)).toEqual([{ kind: "unit", unit: 0, hex: [3, 4] }]);
    expect(findingLinks(issue("event_turn_after_end", { event: "e1", turn: 9, last_turn: 4 }, "events"), units, events)).toEqual([{ kind: "record", list: "events", index: 0, id: "e1" }]);
    expect(findingLinks(issue("decision_turns", { id: "d1", from_turn: 3, until_turn: 2 }, "events"), units, events)).toEqual([{ kind: "record", list: "decisions", index: 0, id: "d1" }]);
    expect(findingLinks(issue("decisive_below_victory", { side: 0 }, "objectives"), units, events)).toEqual([{ kind: "tab", tab: "victory" }]);
    expect(findingLinks(issue("marker_impassable", { what: "city", hex: [1, 1] }, "objectives", [[1, 1]]), units, events)).toEqual([{ kind: "hex", hex: [1, 1] }]);
    expect(findingLinks(issue("no_hq", { side: 1 }, "units"), units, events)).toEqual([{ kind: "tab", tab: "sides" }]);
    expect(findingLinks(issue("last_turn_before_start", {}, "scenario"), units, events)).toEqual([{ kind: "tab", tab: "props" }]);
    const keys = Array.from({ length: 20 }, (_, i) => `event.demo.k${i}`);
    const texts = findingLinks({ level: "error", area: "texts", message: "texts: …", keys }, units, events);
    expect(texts).toHaveLength(8);
    expect(texts[0]).toEqual({ kind: "text", key: "event.demo.k0" });
    expect(findingLinks({ level: "warning", area: "roads", message: "road", hexes: [[0, 0], [1, 0]] }, units, events)).toEqual([
      { kind: "hex", hex: [0, 0] },
      { kind: "hex", hex: [1, 0] },
    ]);
    expect(findingLinks({ level: "error", area: "card", message: "card.webp: not WebP" }, units, events)).toEqual([{ kind: "tab", tab: "briefing" }]);
    expect(findingLinks(menuFinding(false, "not in the menu")[0]!, units, events)).toEqual([{ kind: "menu" }]);
    expect(menuFinding(true, "x")).toEqual([]);
  });

  it("groups the findings by area, errors first, with the summary and links", () => {
    const t = (k: string, f?: string) => ({ "issue.off_map": "Юнит вне карты", "editor.check.errors": "Ошибок: {errors}, предупреждений: {warnings}", "editor.check.ok": "Ошибок нет (юнитов: {units})" } as Record<string, string>)[k] ?? f ?? k;
    const findings: Finding[] = [
      { level: "warning", area: "ai", message: "AI sector s: hex [1, 1] is impassable terrain", hexes: [[1, 1]] },
      { level: "error", area: "units", message: '{"kind":"off_map","unit":0,"hex":[9,9]}', issue: { kind: "off_map", unit: 0, hex: [9, 9] }, hexes: [[9, 9]] },
    ];
    const links = (f: Finding): Link[] => (f.hexes ?? []).map((hex) => ({ kind: "hex", hex }));
    const html = checkHtml({ state: "done", units: 2, findings }, t, links, (l) => (l.kind === "hex" ? `◎ ${l.hex.join(", ")}` : l.kind));
    expect(counts(findings)).toEqual({ errors: 1, warnings: 1 });
    expect(html).toContain('id="ck-summary" class="bad" data-errors="1" data-warnings="1"');
    expect(html.indexOf('data-area="units"')).toBeLessThan(html.indexOf('data-area="ai"'));
    expect(html).toContain("Юнит вне карты");
    expect(html).toContain('data-kind="off_map"');
    expect(html).toContain(`data-ck='{&quot;kind&quot;:&quot;hex&quot;,&quot;hex&quot;:[9,9]}'`);
    const ok = checkHtml({ state: "done", units: 2, findings: [] }, t, links, () => "");
    expect(ok).toContain('class="ok" data-errors="0"');
    expect(ok).toContain("Ошибок нет (юнитов: 2)");
    expect(checkHtml({ state: "failed", error: "boom" }, (k, f) => (k === "editor.check.failed" ? "Не выполнена: {error}" : (f ?? k)), links, () => "")).toContain("Не выполнена: boom");
  });

  it("shows a coded finding in the interface language (designer 2026-12-17), its params filled in once", () => {
    const texts: Record<string, string> = {
      "check.ai_sector_impassable": "Сектор ИИ {sector}: гекс {hex} — непроходимая местность",
      "check.name_after_preposition": "Название после предлога: {what} — текст {key}",
      "editor.check.errors": "Ошибок: {errors}, предупреждений: {warnings}",
    };
    const t = (k: string, f?: string) => texts[k] ?? f ?? k;
    const findings: Finding[] = [
      { level: "warning", area: "ai", message: "AI sector s: hex [1, 1] is impassable terrain", code: "ai_sector_impassable", params: { sector: "s", hex: "[1, 1]" }, hexes: [[1, 1]] },
      // A value with braces stays as it is (no second substitution).
      { level: "error", area: "names", message: "locale/ru.json: k: «на {target}» — …", code: "name_after_preposition", params: { what: "«на {target}»", key: "k" } },
      // No text for the code in this build: the check-data message.
      { level: "error", area: "texts", message: "texts: something new", code: "brand_new" },
    ];
    const html = checkHtml({ state: "done", units: 2, findings }, t, () => [], () => "");
    expect(html).toContain("Сектор ИИ s: гекс [1, 1] — непроходимая местность");
    expect(html).not.toContain("impassable terrain");
    expect(html).toContain("Название после предлога: «на {target}» — текст k");
    expect(html).toContain("texts: something new");
    expect(html).toContain('data-code="ai_sector_impassable"');
    expect(findingText(findings[0]!, t)).toBe("Сектор ИИ s: гекс [1, 1] — непроходимая местность");
  });

  it("reviews the listed files in WASM with the repository's context", async () => {
    const served: Record<string, string> = {
      "/data/scenarios/demo/scenario.json": '{"id":"demo"}',
      "/data/scenarios/demo/locale/ru.json": "{}",
      "/data/package.json": JSON.stringify({ tables: [] }),
      "/data/locale/ru.json": "{}",
      "/data/locale/en.json": "{}",
      "/data/names_check.json": '{"names":{}}',
    };
    const io: PackageIO = {
      bytes: async (url) => enc(served[url] ?? ""),
      text: async (url) => {
        if (!(url in served)) throw new Error(`404 ${url}`);
        return served[url]!;
      },
    };
    // The editor's backend (backend.ts) gives the context and the folder's files.
    const src = {
      checkContext: async (id: string) => ({ files: id === "demo" ? ["scenario.json", "locale/ru.json"] : [], profiles: { "data/mapgen.json": "{}" }, menu: false }),
      readFile: async (id: string, p: string) => enc(served[`/data/scenarios/${id}/${p}`] ?? ""),
    };
    const seen: { files: string[]; args: unknown[] } = { files: [], args: [] };
    const core: PackageCore = {
      newFiles: (): FilesSink => ({ add: (p) => seen.files.push(p) }),
      exportPackage: () => enc(""),
      openPackage: () => {
        throw new Error("unused");
      },
      reviewScenario: (id, _files, locales, names, profiles, config) => {
        seen.args = [id, JSON.parse(locales), names, JSON.parse(profiles!), config];
        return JSON.stringify({ units: 0, findings: [] });
      },
    };
    const r = await reviewScenario(io, core, "/", "demo", (disk) => new Map([...disk, ["events.json", enc("{}")]]), src);
    expect(r).toEqual({ review: { units: 0, findings: [] }, menu: false });
    expect(seen.files).toEqual(["scenario.json", "locale/ru.json", "events.json"]);
    expect(seen.args).toEqual(["demo", { ru: {}, en: {} }, '{"names":{}}', { "data/mapgen.json": "{}" }, JSON.stringify({ tables: [] })]);
  });
});
