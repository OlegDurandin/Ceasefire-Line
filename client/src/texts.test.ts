import { describe, expect, it } from "vitest";

import { loadScenarioTexts, withScenarioTexts } from "./texts";

describe("scenario texts (designer 2026-12-07)", () => {
  it("merges the scenario's own texts over the common ones", () => {
    expect(withScenarioTexts({ "ui.ok": "ОК" }, { "formation.a": "А" }, "demo")).toEqual({ "ui.ok": "ОК", "formation.a": "А" });
  });

  it("refuses a key that is in both places", () => {
    expect(() => withScenarioTexts({ "ui.ok": "ОК" }, { "ui.ok": "Да" }, "demo")).toThrow(/demo: .*ui\.ok/);
  });

  it("loads the chosen language over Russian; no locale/ — no texts", async () => {
    const files: Record<string, string> = {
      "/s/locale/ru.json": JSON.stringify({ "formation.a": "А", "formation.b": "Б" }),
      "/s/locale/en.json": JSON.stringify({ "formation.a": "A" }),
    };
    const get = async (url: string) => files[url] ?? null;
    expect(await loadScenarioTexts("/s", "en", get)).toEqual({ "formation.a": "A", "formation.b": "Б" });
    expect(await loadScenarioTexts("/s", "ru", get)).toEqual({ "formation.a": "А", "formation.b": "Б" });
    expect(await loadScenarioTexts("/none", "en", get)).toEqual({});
  });
});
