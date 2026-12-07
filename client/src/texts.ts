// Scenario texts (designer 2026-12-07, stage 6 step 2): the names, events and
// briefing of a scenario live in its folder, `data/scenarios/<id>/locale/<lang>.json`;
// the common `data/locale/<lang>.json` keep the interface and the keys several
// scenarios share. The game sees both merged; a key in both is an error
// (`sim check-data` and the package import refuse it too).

import { mergeLocale, type Lang } from "./settings";

export type Texts = Record<string, string>;

/** The common texts plus a scenario's own; throws on a key that is in both. */
export function withScenarioTexts(common: Texts, own: Texts, where: string): Texts {
  const twice = Object.keys(own).filter((k) => Object.prototype.hasOwnProperty.call(common, k));
  if (twice.length) throw new Error(`${where}: keys also in data/locale (a key lives in one place): ${twice.slice(0, 12).join(", ")}`);
  return { ...common, ...own };
}

/**
 * A scenario's own texts in `lang` over its Russian ones (as `mergeLocale`
 * does for the common texts); a scenario without `locale/` has none.
 */
export async function loadScenarioTexts(folder: string, lang: Lang, fetchText: (url: string) => Promise<string | null | undefined>): Promise<Texts> {
  const [ru, chosen] = await Promise.all([
    fetchText(`${folder}/locale/ru.json`),
    lang === "ru" ? Promise.resolve(null) : fetchText(`${folder}/locale/${lang}.json`),
  ]);
  return mergeLocale(ru ? (JSON.parse(ru) as Texts) : {}, chosen ? (JSON.parse(chosen) as Texts) : null);
}
