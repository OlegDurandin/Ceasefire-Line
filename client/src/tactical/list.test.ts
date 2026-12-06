import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { academyBriefHtml, formatDate, listHtml, sourcesHtml, tacticalEpisode } from "./battles";
import { pageUrl } from "./list-page";
import { emptyResults, parseResults, readResults, recordResult, statusOf, writeResults, RESULTS_KEY } from "./results";
import { hostOf, sourceLines, sourceUrls } from "./sources";
import type { KeyValue } from "./telegram";

const read = (p: string) => readFileSync(resolve(process.cwd(), "..", p), "utf8");
const ru = JSON.parse(read("data/tactical/locale/ru.json")) as Record<string, string>;
const en = JSON.parse(read("data/tactical/locale/en.json")) as Record<string, string>;
const mainRu = JSON.parse(read("data/locale/ru.json")) as Record<string, string>;
const catalog = JSON.parse(read("data/tactical/battles.json")) as { id: string }[];
const academy = JSON.parse(read("data/academy.json")) as { lessons: { id: string; status: string; sources?: string[] }[] };

const mem = (): KeyValue & { m: Map<string, string> } => {
  const m = new Map<string, string>();
  return { m, limit: 4096, get: async (k) => m.get(k) ?? null, set: async (k, v) => void m.set(k, v), remove: async (k) => void m.delete(k) };
};

describe("sources in the player's language (P2 item 3)", () => {
  it("every source of every episode in the data has a Russian description", () => {
    for (const { id } of catalog) {
      const b = JSON.parse(read(`data/tactical/${id}/battle.json`)) as { sources?: string[] };
      expect(b.sources?.length, id).toBeGreaterThan(0);
      for (const l of sourceLines(ru, `tac.${id}`, b.sources ?? [])) expect(l.described, `${id} ${l.id}`).toBe(true);
    }
    for (const l of academy.lessons.filter((x) => x.status === "available")) {
      for (const s of sourceLines(mainRu, `academy.${l.id}`, l.sources ?? [])) expect(s.described, `${l.id} ${s.id}`).toBe(true);
    }
  });

  it("a source in English is marked «англ.» in Russian", () => {
    const b = JSON.parse(read("data/tactical/rafah67/battle.json")) as { sources: string[] };
    const lines = sourceLines(ru, "tac.rafah67", b.sources);
    expect(lines.find((l) => l.id === "S1")!.text).toContain("англ.");
    expect(lines.find((l) => l.id === "S4")!.text).not.toContain("англ.");
  });

  it("links only from the data line, without trailing punctuation", () => {
    expect(sourceUrls("S1: Wikipedia, «Tel Faher», https://en.wikipedia.org/wiki/Tel_Faher (read 2026-11-30)")).toEqual(["https://en.wikipedia.org/wiki/Tel_Faher"]);
    expect(sourceUrls("pp. 44-45, a book")).toEqual([]);
    expect(sourceUrls("see https://a.org/x; and https://b.org/y).")).toEqual(["https://a.org/x", "https://b.org/y"]);
    expect(hostOf("https://www.cia.gov/readingroom/x.pdf")).toBe("cia.gov");
  });

  it("an undescribed source falls back to the data line; an empty list says so", () => {
    expect(sourceLines({}, "tac.x", ["S9: Something"])[0]).toMatchObject({ id: "S9", described: false, text: "S9: Something" });
    expect(sourcesHtml(ru, [])).toContain(ru["tac.ui.sources.none"]);
    expect(sourcesHtml(ru, sourceLines(ru, "tac.tel_faher67", ["S1: x https://en.wikipedia.org/wiki/Tel_Faher"]))).toContain('href="https://en.wikipedia.org/wiki/Tel_Faher"');
  });
});

describe("results for the list's status", () => {
  it("records the last and the best outcome", () => {
    let r = recordResult(emptyResults(), "rafah67", "attacker_defeat", 1);
    expect(statusOf(r, "rafah67")).toBe("loss");
    r = recordResult(r, "rafah67", "attacker_victory", 2);
    r = recordResult(r, "rafah67", "draw", 3);
    expect(r.battles.rafah67).toEqual({ last: "draw", best: "attacker_victory", plays: 3, at: 3 });
    expect(statusOf(r, "rafah67")).toBe("win");
    expect(statusOf(r, "tel_faher67")).toBe("none");
  });

  it("damaged copies are dropped; the newest store wins", async () => {
    expect(parseResults("{oops")).toEqual(emptyResults());
    expect(parseResults(JSON.stringify({ at: 5, battles: { a: { last: "x", best: "draw" }, b: { last: "draw", best: "draw" } } })).battles).toEqual({ b: { last: "draw", best: "draw", plays: 1, at: 0 } });
    const a = mem();
    const b = mem();
    await writeResults([a], recordResult(emptyResults(), "x", "draw", 1));
    await writeResults([b], recordResult(emptyResults(), "x", "attacker_rout", 2));
    expect(statusOf(await readResults([a, b]), "x")).toBe("loss");
    expect(RESULTS_KEY).toMatch(/^[A-Za-z0-9_-]{1,128}$/);
  });
});

describe("the «Исторические бои» list", () => {
  const battle = JSON.parse(read("data/tactical/tel_faher67/battle.json"));
  it("a card: name, date, war, sides, length, status", () => {
    const e = tacticalEpisode(ru, battle, "win", false);
    expect(e).toMatchObject({ name: "Тель-Фахр", when: "9 июня 1967 · 12:00", sides: ["Израиль", "Сирия"], turns: 8, night: false, status: "win" });
    const html = listHtml(ru, [e], null);
    expect(html).toContain("Победа");
    expect(html).toContain('data-battle="tel_faher67"');
    expect(html).not.toContain("list-academy");
    expect(formatDate(en, "1967-06-05")).toBe("June 5, 1967");
  });

  it("an unfinished battle: the card says so, «Продолжить бой» on top", () => {
    const html = listHtml(ru, [tacticalEpisode(ru, battle, "none", true)], []);
    expect(html).toContain("Не закончен");
    expect(html).toContain("Продолжить бой: Тель-Фахр");
  });

  it("an academy episode's briefing: sides, history, sources, where it is played", () => {
    const e = { id: "academy_09_longewala71", number: 9, name: "До рассвета", period: "декабрь 1971 года", conflict: "Индо-пакистанская война 1971 года", region: "Лонгевала", sides: ["Индия", "Пакистан"], turns: 4, minutes: 10, state: "passed" as const };
    const lesson = academy.lessons.find((l) => l.id === e.id)!;
    const html = academyBriefHtml(ru, e, { context: "c", goal: "g", history: "h" }, sourceLines(mainRu, `academy.${e.id}`, lesson.sources ?? []));
    expect(html).toContain("Вы — Индия; против — Пакистан");
    expect(html).toContain("Как было на самом деле");
    expect(html).toContain("nationalwarmemorial.gov.in");
    expect(html).toContain("основной игре на компьютере");
    expect(listHtml(ru, [], [e])).toContain("Пройден");
  });

  it("the page URL keeps the language and drops the seed", () => {
    expect(pageUrl("https://x.org/tactical.html?battle=rafah67&seed=5&lang=en&fast=1", null)).toBe("https://x.org/tactical.html?lang=en&fast=1");
    expect(pageUrl("https://x.org/?lang=en", "rafah67")).toBe("https://x.org/?lang=en&battle=rafah67");
  });

  it("the list's strings exist in both languages", () => {
    for (const k of Object.keys(ru).filter((k) => k.startsWith("tac.ui.list.") || k.startsWith("tac.ui.debrief.") || k.startsWith("tac.ui.sources."))) expect(en[k], k).toBeTypeOf("string");
  });
});
