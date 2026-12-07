// Tests only: every text of the game in one language — the common
// data/locale/<lang>.json plus every scenario's own locale/<lang>.json
// (designer 2026-12-07: scenario texts live in the scenario folders). A key
// in two places throws, as in the game.

import { existsSync, readdirSync, readFileSync } from "node:fs";

import { withScenarioTexts, type Texts } from "./texts";

const data = new URL("../../data/", import.meta.url);

export function allTexts(lang: "ru" | "en"): Texts {
  let out = JSON.parse(readFileSync(new URL(`locale/${lang}.json`, data), "utf8")) as Texts;
  const scenarios = new URL("scenarios/", data);
  for (const id of readdirSync(scenarios).sort()) {
    const file = new URL(`${id}/locale/${lang}.json`, scenarios);
    if (existsSync(file)) out = withScenarioTexts(out, JSON.parse(readFileSync(file, "utf8")) as Texts, id);
  }
  return out;
}
