// Sources of a historical episode in the player's language (designer's
// decision 2026-12-06, UI package P2, item 3): the episode's own source list
// (`sources` in data/tactical/<id>/battle.json or data/academy.json) with a
// description from the locale — in Russian, «англ.» and a Russian title for an
// English-language source — and the link only if the data line has one. No
// source is added here: what the data does not list is not shown.

import { t, type Locale } from "./text";

export interface SourceLine {
  /** The source's id in the data («S1»), or its 1-based position when the line has none. */
  id: string;
  /** The description from the locale; the data line itself when the locale has none. */
  text: string;
  /** Whether the description came from the locale (a test checks that every source has one). */
  described: boolean;
  /** Links found in the data line (http/https), in order. */
  urls: string[];
}

/** «S1: …» → «S1»; no id → null. */
export function sourceId(line: string): string | null {
  const m = /^\s*(S\d+)\s*:/.exec(line);
  return m ? m[1]! : null;
}

/** The http(s) links of a data line, without trailing punctuation. */
export function sourceUrls(line: string): string[] {
  return [...line.matchAll(/https?:\/\/[^\s;,]+/g)].map((m) => m[0].replace(/[).,;:]+$/, ""));
}

/**
 * The episode's sources as the player reads them: the locale key
 * `<prefix>.source.<id>` (id «S1» or the 1-based position) gives the text.
 */
export function sourceLines(loc: Locale, prefix: string, sources: readonly string[]): SourceLine[] {
  return sources.map((raw, i) => {
    const id = sourceId(raw) ?? String(i + 1);
    const key = `${prefix}.source.${id}`;
    const described = typeof loc[key] === "string";
    return { id, text: described ? t(loc, key) : raw, described, urls: sourceUrls(raw) };
  });
}

/** The host of a link for its label («en.wikipedia.org»). */
export function hostOf(url: string): string {
  try {
    return new URL(url).host.replace(/^www\./, "");
  } catch {
    return url;
  }
}

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);

/**
 * The sources as a list — the description, then the data's links labelled by
 * host; `none` for an episode without sources. Shared by the phone (battle
 * briefing, academy card) and the main game's academy briefing.
 */
export function sourceListHtml(lines: readonly SourceLine[], none: string): string {
  if (!lines.length) return `<p class="muted">${esc(none)}</p>`;
  return `<ol class="sources">${lines
    .map((l) => `<li>${esc(l.text)}${l.urls.map((u) => ` <a href="${esc(u)}" target="_blank" rel="noopener noreferrer">${esc(hostOf(u))}</a>`).join("")}</li>`)
    .join("")}</ol>`;
}
