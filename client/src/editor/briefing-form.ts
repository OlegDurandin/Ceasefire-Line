// Stage 6, step 6: the «Брифинг» and «Тексты» tabs of the scenario panel —
// markup only (briefing.ts holds the edits). Inputs say what they change:
// `data-tk` (a text key) with `data-lang`, `data-tadd` (a briefing field
// without a key, `data-side` for a role), `data-bf` (a briefing.json field),
// `data-place` (a hex's name, «c,r») with `data-lang`; editor.ts wires them,
// each change one undo step.

import {
  LANGS,
  SHORT_FIELDS,
  briefingKeys,
  isCommon,
  isPlaceholder,
  placeKey,
  textOf,
  type OwnTexts,
  type Place,
  type Texts,
  type TextLang,
} from "./briefing";
import type { ScenarioDoc } from "./model";

const esc = (s: unknown) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

export interface TextsContext {
  id: string;
  scn: ScenarioDoc;
  briefing: Record<string, unknown> | undefined;
  /** The common texts in Russian (data/locale/ru.json) — shown, never changed here. */
  common: Texts;
  texts: OwnTexts | undefined;
  /** The interface's texts (common + own). */
  ui: Texts;
  /** Forbidden real names by key (`data/names_check.json`). */
  names: Map<string, string[]>;
  /** Pictures of assets/briefing (ids), for the image field. */
  pictures: string[];
  /** URL of the scenario folder's card.webp, or null when it has none. */
  card: string | null;
  root: string;
}

/** The warnings under a text: forbidden names (red), placeholder (amber), no text (red). */
function notes(c: TextsContext, key: string, missing = false): string {
  const t = (k: string) => c.ui[k] ?? k;
  const out: string[] = [];
  const names = c.names.get(key);
  if (names) out.push(`<div class="bad tx-name">${esc(t("editor.txt.real_name").replace("{names}", names.join(", ")))}</div>`);
  if (LANGS.some((l) => isPlaceholder(c.texts?.[l][key]))) out.push(`<div class="tx-placeholder">${esc(t("editor.txt.placeholder"))}</div>`);
  if (missing) out.push(`<div class="bad">${esc(t("editor.txt.missing"))}</div>`);
  return out.join("");
}

/** A key's text in both languages: inputs of the scenario's own text, a read-only line of a common one. */
function textInputs(c: TextsContext, key: string, long: boolean, missing = false): string {
  const t = (k: string) => c.ui[k] ?? k;
  if (isCommon(c.common, c.texts, key)) {
    return `<div class="muted tx-common">${esc(c.common[key])} <i>(${esc(t("editor.txt.common"))})</i></div>`;
  }
  const one = (lang: TextLang) => {
    const v = c.texts?.[lang][key] ?? "";
    const attrs = `data-tk="${esc(key)}" data-lang="${lang}" aria-label="${esc(`${key} ${lang}`)}"`;
    const input = long ? `<textarea ${attrs} rows="${Math.min(10, Math.max(2, Math.ceil(v.length / 60)))}">${esc(v)}</textarea>` : `<input type="text" ${attrs} value="${esc(v)}">`;
    return `<label class="tx-lang"><span>${lang}</span>${input}</label>`;
  };
  return `${LANGS.map(one).join("")}${notes(c, key, missing)}`;
}

/** «Брифинг»: the window's texts, picture, sources, the package card and the preview (R-UI-07). */
export function briefingTabHtml(c: TextsContext): string {
  const t = (k: string) => c.ui[k] ?? k;
  if (!c.briefing) return `<p class="muted">${esc(t("editor.brf.none"))}</p><button type="button" id="bf-create">${esc(t("editor.brf.create"))}</button>`;
  const b = c.briefing;
  const sideName = (key: string) => c.ui[`side.${key}`] ?? key;
  const placeholders = briefingKeys(b, c.scn).filter((f) => f.key && LANGS.some((l) => isPlaceholder(c.texts?.[l][f.key!]))).length;
  const fields = briefingKeys(b, c.scn)
    .map((f) => {
      const label = f.side ? `${t("editor.brf.role")}: ${sideName(f.side)}` : t(`editor.brf.${f.field}`);
      const body = f.key
        ? `<div class="muted tx-key">${esc(f.key)}</div>${textInputs(c, f.key, !SHORT_FIELDS.includes(f.field))}`
        : `<button type="button" data-tadd="${esc(f.field)}"${f.side ? ` data-side="${esc(f.side)}"` : ""}>${esc(t("editor.brf.add_text"))}</button>`;
      return `<fieldset class="tx-field" data-field="${esc(f.side ? `role.${f.side}` : f.field)}"><legend>${esc(label)}</legend>${body}</fieldset>`;
    })
    .join("");
  const image = typeof b.image === "string" ? b.image : "";
  const thumb = image ? `<img class="bf-thumb" alt="" src="${esc(`${c.root}assets/briefing/${image}.webp`)}" data-missing="${esc(t("editor.brf.no_picture"))}">` : "";
  const sources = Array.isArray(b.sources) ? (b.sources as unknown[]).map(String).join("\n") : "";
  const card = c.card ? `<img class="bf-thumb" id="bf-card-img" alt="" src="${esc(c.card)}">` : `<span class="muted" id="bf-card-none">${esc(t("editor.brf.card_none"))}</span>`;
  return `<div class="evb-row"><button type="button" id="bf-preview">${esc(t("editor.brf.preview"))}</button>${placeholders ? `<span class="tx-placeholder" id="bf-placeholders">${esc(t("editor.brf.placeholders").replace("{n}", String(placeholders)))}</span>` : ""}</div>
    ${fields}
    <fieldset class="tx-field"><legend>${esc(t("editor.brf.image"))}</legend>
      <label class="evb-field"><span>assets/briefing/…webp</span><input type="text" data-bf="image" list="bf-pictures" value="${esc(image)}"></label>
      <datalist id="bf-pictures">${c.pictures.map((p) => `<option value="${esc(p)}">`).join("")}</datalist>${thumb}
    </fieldset>
    <fieldset class="tx-field"><legend>${esc(t("editor.brf.sources"))}</legend>
      <textarea data-bf="sources" rows="${Math.min(8, Math.max(3, sources.split("\n").length + 1))}" aria-label="${esc(t("editor.brf.sources"))}">${esc(sources)}</textarea>
      <div class="muted tx-key">${esc(t("editor.brf.sources_help"))}</div>
    </fieldset>
    <fieldset class="tx-field"><legend>${esc(t("editor.brf.card"))}</legend>
      ${card}
      <div class="evb-row"><button type="button" id="bf-card-pick">${esc(t("editor.brf.card_pick"))}</button>${c.card ? `<button type="button" id="bf-card-del">${esc(t("editor.brf.card_delete"))}</button>` : ""}<input type="file" id="bf-card-file" accept="image/webp,.webp" hidden></div>
      <div class="muted tx-key">${esc(t("editor.brf.card_help"))}</div>
    </fieldset>`;
}

const ROLE_KEYS: Record<string, string> = { cities: "editor.vic.cities", sources: "editor.txt.source", objectives: "editor.vic.objectives", key_hexes: "editor.vic.key_hexes", supply_vp: "editor.txt.supply_vp" };

/** «Тексты»: names check, place names, every text of the scenario with a filter. */
export function textsTabHtml(c: TextsContext, places: Place[], rows: { key: string; missing: boolean }[], filter: string): string {
  const t = (k: string) => c.ui[k] ?? k;
  const names = [...c.names.entries()];
  const check = names.length
    ? `<div class="bad" id="tx-names"><b>${esc(t("editor.txt.names_found").replace("{n}", String(names.length)))}</b><ul>${names.map(([k, n]) => `<li><button type="button" class="ev-hex" data-tgo="${esc(k)}">${esc(k)}</button> — ${esc(n.join(", "))}</li>`).join("")}</ul></div>`
    : `<div class="muted" id="tx-names">${esc(t("editor.txt.names_ok"))}</div>`;
  const place = (p: Place) => {
    const key = placeKey(c.id, p.hex);
    const inputs = LANGS.map((l) => `<input type="text" data-place="${p.hex[0]},${p.hex[1]}" data-lang="${l}" aria-label="${esc(`${key} ${l}`)}" value="${esc(textOf(c.common, c.texts, key, l) ?? "")}" placeholder="${l}">`).join("");
    const roles = p.roles.map((r) => t(ROLE_KEYS[r] ?? r)).join(", ");
    return `<tr data-place-row="${p.hex[0]},${p.hex[1]}"><td><button type="button" class="ev-hex" data-show="${p.hex[0]},${p.hex[1]}">[${p.hex[0]}, ${p.hex[1]}]</button><div class="muted tx-key">${esc(roles)}</div></td><td>${inputs}</td></tr>`;
  };
  const row = (r: { key: string; missing: boolean }) => {
    const long = (c.texts?.ru[r.key] ?? "").length > 60 || /\.(essay|text|question|role\.)/.test(r.key);
    const bad = r.missing || c.names.has(r.key);
    return `<div class="tx-row${bad ? " bad-row" : ""}" data-key="${esc(r.key)}"><div class="tx-key"><b>${esc(r.key)}</b></div>${textInputs(c, r.key, long, r.missing)}</div>`;
  };
  return `${check}
    <h4>${esc(t("editor.txt.places"))}</h4>
    ${places.length ? `<table class="ev-table tx-places"><tbody>${places.map(place).join("")}</tbody></table>` : `<p class="muted">${esc(t("editor.txt.no_places"))}</p>`}
    <h4>${esc(t("editor.txt.all"))}</h4>
    <input type="search" id="tx-filter" placeholder="${esc(t("editor.txt.filter"))}" value="${esc(filter)}">
    <div id="tx-rows">${rows.map(row).join("")}</div>`;
}

/** Hides the rows of «Тексты» that match neither by key nor by text (no re-render: typing keeps focus). */
export function applyFilter(root: HTMLElement, filter: string) {
  const f = filter.trim().toLowerCase();
  for (const el of root.querySelectorAll<HTMLElement>(".tx-row")) {
    const hay = `${el.dataset.key ?? ""} ${[...el.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>("[data-tk]")].map((i) => i.value).join(" ")} ${el.querySelector(".tx-common")?.textContent ?? ""}`.toLowerCase();
    el.hidden = !!f && !hay.includes(f);
  }
}
