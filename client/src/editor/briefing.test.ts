import { readFileSync, readdirSync } from "node:fs";

import { describe, expect, it } from "vitest";

import {
  addBriefingText,
  briefingKeys,
  isCommon,
  isPlaceholder,
  nameProblems,
  namedKeys,
  places,
  setPlaceName,
  setSources,
  setText,
  textRows,
  type NamesCheck,
  type OwnTexts,
} from "./briefing";
import { briefingTabHtml, textsTabHtml, type TextsContext } from "./briefing-form";
import { keepFormat } from "./json-keep";
import type { ScenarioDoc } from "./model";
import { PLACEHOLDERS, skeletonTexts } from "./new-scenario";
import { eventStory } from "../history";

const data = new URL("../../../data/", import.meta.url);
const read = (path: string) => readFileSync(new URL(path, data), "utf8");
const json = <T>(path: string) => JSON.parse(read(path)) as T;
const common = json<Record<string, string>>("locale/ru.json");
const golan = () => ({
  scn: json<ScenarioDoc>("scenarios/golan67/scenario.json"),
  map: json<unknown>("scenarios/golan67/map.json"),
  events: json<unknown>("scenarios/golan67/events.json"),
  briefing: json<Record<string, unknown>>("scenarios/golan67/briefing.json"),
  texts: { ru: json<Record<string, string>>("scenarios/golan67/locale/ru.json"), en: json<Record<string, string>>("scenarios/golan67/locale/en.json") } as OwnTexts,
});

/** A stand-in for the WASM check (crate ceasefire-package `forbidden_names`, tested in Rust). */
const stubCheck: NamesCheck = (lang, texts) =>
  Object.entries(JSON.parse(texts) as Record<string, string>)
    .filter(([k, v]) => k.startsWith("event.") && v.includes(lang === "ru" ? "Даян" : "Dayan"))
    .map(([key]) => ({ key, name: lang === "ru" ? "Даян" : "Dayan" }));

const ctx = (g: ReturnType<typeof golan>, names = new Map<string, string[]>()): TextsContext => ({
  id: "golan67",
  scn: g.scn,
  briefing: g.briefing,
  common,
  texts: g.texts,
  ui: { ...common, ...g.texts.ru },
  names,
  pictures: ["briefing_golan67"],
  card: null,
  root: "/",
});

describe("scenario texts (stage 6 step 6)", () => {
  it("a new key goes into both languages; an existing translation stays", () => {
    const t: OwnTexts = { ru: { a: "А" }, en: { a: "A" } };
    setText(t, "a", "ru", "Б");
    expect(t).toEqual({ ru: { a: "Б" }, en: { a: "A" } });
    setText(t, "b", "en", "New");
    expect(t).toEqual({ ru: { a: "Б", b: "New" }, en: { a: "A", b: "New" } });
  });

  it("R-UI-07: the briefing's keys in the window's order, each side's role last; a field without a key gets briefing.<id>.…", () => {
    const g = golan();
    expect(briefingKeys(g.briefing, g.scn).map((f) => f.side ?? f.field)).toEqual(["title", "dates", "essay", "question", "isr", "syr"]);
    expect(briefingKeys(g.briefing, g.scn).every((f) => f.key && f.key in g.texts.ru)).toBe(true);
    const b: Record<string, unknown> = { roles: {} };
    const t: OwnTexts = { ru: {}, en: {} };
    expect(addBriefingText(b, t, "x", "role", "", "isr")).toBe("briefing.x.role.isr");
    expect(addBriefingText(b, t, "x", "essay", "Текст")).toBe("briefing.x.essay");
    expect(b).toEqual({ roles: { isr: "briefing.x.role.isr" }, essay: "briefing.x.essay" });
    expect(t.en).toEqual({ "briefing.x.role.isr": "", "briefing.x.essay": "Текст" });
    setSources(b, " Один\n\n Два \n");
    expect(b.sources).toEqual(["Один", "Два"]);
  });

  it("Golan-67's briefing text edited and reverted gives the file's bytes back; the edit alone is one line", () => {
    const file = read("scenarios/golan67/locale/ru.json");
    const g = golan();
    const before = g.texts.ru["briefing.golan67.question"]!;
    setText(g.texts, "briefing.golan67.question", "ru", "Новый вопрос?");
    const edited = keepFormat(file, g.texts.ru);
    expect(edited).toBe(file.replace(JSON.stringify(before), JSON.stringify("Новый вопрос?")));
    setText(g.texts, "briefing.golan67.question", "ru", before);
    expect(keepFormat(file, g.texts.ru)).toBe(file);
  });

  it("R-NM-02: places — cities, objectives, sources and every hex the texts name, in map order; a name both empty goes", () => {
    const g = golan();
    const p = places(g.scn, g.texts, "golan67");
    expect(p.map((x) => x.hex.join("_"))).toEqual(["16_0", "6_4", "2_5", "7_6", "1_14"]);
    expect(p.find((x) => x.hex.join("_") === "7_6")!.roles).toEqual(["cities", "sources", "objectives"]);
    const t: OwnTexts = { ru: {}, en: {} };
    setPlaceName(t, "x", [3, 4], "ru", " Город ");
    expect(t).toEqual({ ru: { "place.x.3_4": "Город" }, en: { "place.x.3_4": "Город" } });
    setPlaceName(t, "x", [3, 4], "en", "Town");
    setPlaceName(t, "x", [3, 4], "ru", "");
    expect(t.en["place.x.3_4"]).toBe("Town");
    setPlaceName(t, "x", [3, 4], "en", "");
    expect(t).toEqual({ ru: {}, en: {} });
    // A new objective wants a name: it is listed without one.
    const scn = { ...g.scn, objectives: [...((g.scn as unknown as { objectives: unknown[] }).objectives ?? []), { hex: [9, 9], vp: 1, nm_value: 1 }] } as unknown as ScenarioDoc;
    expect(places(scn, g.texts, "golan67").some((x) => x.hex.join("_") === "9_9" && x.roles[0] === "objectives")).toBe(true);
  });

  it("every scenario: each key its files name has a text (common or own) — the «Тексты» tab lists none missing", () => {
    const ids = readdirSync(new URL("scenarios/", data), { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name);
    for (const id of ids) {
      const f = (n: string) => {
        try {
          return JSON.parse(read(`scenarios/${id}/${n}`)) as unknown;
        } catch {
          return undefined;
        }
      };
      const scn = f("scenario.json") as ScenarioDoc | undefined;
      if (!scn) continue;
      const own = f("locale/ru.json") as Record<string, string> | undefined;
      const texts = own ? { ru: own, en: f("locale/en.json") as Record<string, string> } : undefined;
      const named = namedKeys([f("map.json"), scn, f("events.json"), f("briefing.json")], scn, common, texts);
      expect(textRows(named, common, texts).filter((r) => r.missing), id).toEqual([]);
    }
  });

  it("a key named but without a text is listed first as missing; common keys are shown, not changed", () => {
    const g = golan();
    const events = { events: [{ id: "x", window: { title: "event.golan67.new_title", text: "event.golan67.isr_reserves.text" } }] };
    const rows = textRows(namedKeys([g.scn, events], g.scn, common, g.texts), common, g.texts);
    expect(rows[0]).toEqual({ key: "event.golan67.new_title", missing: true });
    expect(rows.filter((r) => r.missing)).toHaveLength(1);
    expect(isCommon(common, g.texts, "side.isr")).toBe(true);
    expect(isCommon(common, g.texts, "briefing.golan67.title")).toBe(false);
  });

  it("new scenario placeholders are marked until rewritten", () => {
    const t = skeletonTexts({ id: "n", name: { ru: "Н" }, from: { kind: "map", dir: "/m" }, startDate: "1974-07-20", sides: ["tur", "cyp"] });
    expect(isPlaceholder(t.ru!["briefing.n.essay"])).toBe(true);
    expect(isPlaceholder(t.en!["briefing.n.role.cyp"])).toBe(true);
    expect(isPlaceholder(t.ru!["briefing.n.title"])).toBe(false);
    expect(isPlaceholder("Свой текст.")).toBe(false);
  });

  it("AGENTS.md «Содержание и тон»: forbidden names by key and language, highlighted in «Тексты»", () => {
    const g = golan();
    setText(g.texts, "event.golan67.isr_reserves", "ru", "Даян приказал резервам выйти.");
    g.texts.en["event.golan67.isr_reserves"] = "Dayan ordered the reserves out.";
    const names = nameProblems(g.texts, stubCheck);
    expect([...names]).toEqual([["event.golan67.isr_reserves", ["ru: Даян", "en: Dayan"]]]);
    expect(nameProblems(g.texts, undefined).size).toBe(0);
    const html = textsTabHtml(ctx(g, names), places(g.scn, g.texts, "golan67"), textRows(new Set(), common, g.texts), "");
    const rows = html.split('<div class="tx-row');
    const row = rows.find((r) => r.includes('data-key="event.golan67.isr_reserves"'))!;
    expect(row.startsWith(' bad-row"')).toBe(true);
    expect(row).toMatch(/class="bad tx-name">[^<]*Даян/);
    expect(rows.filter((r) => r.startsWith(' bad-row"'))).toHaveLength(1);
    expect(html.match(/<li>/g)).toHaveLength(1);
    expect(html.match(/data-place="7,6"/g)).toHaveLength(2);
    expect(html).toContain('value="Кунейтра"');
  });

  it("R-UI-07: the «Брифинг» tab — inputs in both languages, sources, picture, card", () => {
    const g = golan();
    const html = briefingTabHtml(ctx(g));
    expect(html.match(/data-tk="briefing\.golan67\.essay"/g)).toHaveLength(2);
    expect(html).toContain(`<textarea data-tk="briefing.golan67.essay" data-lang="ru"`);
    expect(html).toContain(`<input type="text" data-tk="briefing.golan67.title" data-lang="en" aria-label="briefing.golan67.title en" value="${g.texts.en["briefing.golan67.title"]}">`);
    expect(/data-bf="sources"[^>]*>([^<]*)<\/textarea>/.exec(html)![1]!.split("\n")).toHaveLength(4);
    expect(html).toContain('src="/assets/briefing/briefing_golan67.webp"');
    expect(html).toContain('id="bf-card-none"');
    expect(html).not.toContain("bf-placeholders");
    // A new scenario's placeholders are counted.
    const fresh = { ...g, texts: { ru: { ...g.texts.ru, "briefing.golan67.essay": PLACEHOLDERS.essay.ru }, en: g.texts.en } };
    expect(briefingTabHtml(ctx(fresh))).toMatch(/id="bf-placeholders">[^<]*1/);
  });

  it("R-UI-07: the event window is the game's — the editor's preview leaves the date out", () => {
    const w = eventStory({ title: "t.title", text: "t.text" }, "+1 NM", { "t.title": "Заголовок", "t.text": "Один\n\nДва", "ui.game_effect": "Игровой эффект", "ui.ok": "OK" }, "9 июня 1967");
    expect(w.strip).toBe("9 июня 1967: Заголовок");
    expect(w.body).toBe('<p>Один</p><p>Два</p><p class="story-effect"><b>Игровой эффект:</b> +1 NM</p>');
    expect(eventStory({ title: "t", text: "" }, "", {}).strip).toBe("t");
    // Stage 6 step 7: a window with a title only (made in the editor) has no paragraphs, and no error.
    expect(eventStory({ title: "t.title" }, "+1 NM", { "t.title": "Заголовок", "ui.game_effect": "Игровой эффект" }).body).toBe('<p class="story-effect"><b>Игровой эффект:</b> +1 NM</p>');
  });
});
