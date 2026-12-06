// R-UI-04 action bar above the bottom panel, as in SC: one long bar across
// the panel — the selected unit's actions on the left (hexagonal, greyed when
// not available, the reason in the tooltip), ◀ ▶ (N) in a raised tab in the
// centre, the map layer toggles on the right and «i» (unit / hex) as a
// separate button at the far right. Whether an action is available and why
// not come from the core's dry run (`Game.check`); this module only lays the
// buttons out.

import { attrText } from "../explain";
import { icon } from "./icons";

type Locale = Record<string, string>;

export type ActionId = "reinforce" | "elite" | "transfer" | "pin" | "bombard" | "bridge" | "heli" | "embark" | "land" | "fortify" | "ground" | "undo";
export const ACTIONS: ActionId[] = ["reinforce", "elite", "transfer", "pin", "bombard", "bridge", "heli", "embark", "land", "fortify", "ground", "undo"];

/** R-UI-02 map layers (toggles on the right of the bar). */
export type Layer = "supply" | "zoc" | "hq" | "umbrella" | "objectives" | "trail" | "intent";
export const LAYERS: Layer[] = ["supply", "zoc", "hq", "umbrella", "objectives", "trail", "intent"];

/** R-UI-02: debug layers, shown only in developer mode (settings or `?dev=1`). */
export const DEV_LAYERS: Layer[] = ["intent"];

/** The toggles on the bar: the debug ones only in developer mode. */
export function visibleLayers(dev: boolean): Layer[] {
  return dev ? LAYERS : LAYERS.filter((l) => !DEV_LAYERS.includes(l));
}

/** R-UI-04/05 layer hotkeys (GDD: S, Z, H, A, O, T), with the same physical key in the Russian
 * layout; shown in the toggle's tooltip and in the help. The debug layer has none. */
export const LAYER_KEYS: Partial<Record<Layer, { key: string; ru: string }>> = {
  supply: { key: "s", ru: "ы" },
  zoc: { key: "z", ru: "я" },
  hq: { key: "h", ru: "р" },
  umbrella: { key: "a", ru: "ф" },
  objectives: { key: "o", ru: "щ" },
  trail: { key: "t", ru: "е" },
};

/** The layer a key toggles, or null; the caller passes only keys without Ctrl / Cmd / Alt (Ctrl+Z is undo). */
export function layerForKey(key: string): Layer | null {
  const k = key.toLowerCase();
  for (const l of LAYERS) {
    const b = LAYER_KEYS[l];
    if (b && (k === b.key || k === b.ru)) return l;
  }
  return null;
}

/** A layer toggle's tooltip: its name and hotkey («Снабжение (S)»). */
export function layerTip(l: Layer, ru: Locale): string {
  const name = ru[`ui.layer.${l}`] ?? l;
  const b = LAYER_KEYS[l];
  return b ? `${name} (${b.key.toUpperCase()})` : name;
}

/** The help line of the layer keys except supply (it has its own line): «Z — ZOC · H — Штабы · …». */
export function layerKeysHelp(ru: Locale): string {
  return LAYERS.filter((l) => l !== "supply" && LAYER_KEYS[l])
    .map((l) => `${LAYER_KEYS[l]!.key.toUpperCase()} — ${ru[`ui.layer.${l}`] ?? l}`)
    .join(" · ");
}

export interface ActionState {
  enabled: boolean;
  /** The tooltip: what the action does, or why it is not available. */
  tip: string;
  /** A mode is on (transfer waiting for a hex). */
  on?: boolean;
}

export function actionBarHtml(states: Record<ActionId, ActionState>, info: "unit" | "hex", ru: Locale, layers: ReadonlySet<Layer> = new Set(), dev = false, amphibious: "embark" | "land" | null = null, showFortify = false, showGround = false): string {
  const t = (k: string) => ru[k] ?? k;
  const round = (id: string, name: string, label: string, cls = "", attrs = "") =>
    `<button type="button" id="${id}" class="ab-round${cls}" ${attrs} aria-label="${attrText(label)}" title="${attrText(label)}">${icon(name, 18, 2.4)}</button>`;
  // R-AIR-01: «on the ground» only for a selected fighter.
  const hexes = ACTIONS.filter((a) => a === "ground" ? showGround : a === "fortify" ? showFortify && !amphibious : (a !== "embark" && a !== "land") || a === amphibious).map((a) => {
    const s = states[a];
    return `<button type="button" class="ab-hex${s.enabled ? "" : " off"}${s.on ? " on" : ""}" data-action="${a}" data-tut="act-${a}" aria-label="${attrText(t(`ui.act.${a}`))}" title="${attrText(s.tip)}" aria-disabled="${!s.enabled}"${s.on === undefined ? "" : ` aria-pressed="${s.on}"` }><span>${icon(a, 20, 2.4)}</span></button>`;
  }).join("");
  const toggles = visibleLayers(dev).map((l) => {
    const on = layers.has(l);
    return round(`layer-${l}`, l, layerTip(l, ru), " ab-layer", `data-layer="${l}" aria-pressed="${on}"${on ? ' data-on=""' : ""}`);
  }).join("");
  return `<div class="ab" role="toolbar" aria-label="${attrText(t("ui.act.bar"))}">
    <div class="ab-acts">${hexes}</div>
    <div class="ab-nav">${round("prev-unit", "prev", t("ui.prev_unit"))}${round("next-unit", "next", t("ui.next_unit"))}</div>
    <div class="ab-layers" role="group" aria-label="${attrText(t("ui.layers"))}">${toggles}</div>
  </div>
  <div class="ab-info">${round("info-mode", "info", t("ui.act.info"), info === "hex" ? " info on" : " info")}</div>`;
}
