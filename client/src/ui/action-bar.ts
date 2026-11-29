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

export type ActionId = "reinforce" | "elite" | "transfer" | "pin" | "bombard" | "bridge" | "heli" | "undo";
export const ACTIONS: ActionId[] = ["reinforce", "elite", "transfer", "pin", "bombard", "bridge", "heli", "undo"];

/** R-UI-02 map layers (toggles on the right of the bar). */
export type Layer = "supply" | "zoc" | "hq" | "umbrella" | "objectives" | "trail" | "intent";
export const LAYERS: Layer[] = ["supply", "zoc", "hq", "umbrella", "objectives", "trail", "intent"];

/** R-UI-05 layer hotkeys (as before the move to the action bar: S — supply), with the key in
 * the Russian layout; shown in the toggle's tooltip. */
export const LAYER_KEYS: Partial<Record<Layer, { key: string; ru: string }>> = { supply: { key: "s", ru: "ы" } };

/** The layer a key toggles (no modifiers), or null. */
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

export interface ActionState {
  enabled: boolean;
  /** The tooltip: what the action does, or why it is not available. */
  tip: string;
  /** A mode is on (transfer waiting for a hex). */
  on?: boolean;
}

export function actionBarHtml(states: Record<ActionId, ActionState>, info: "unit" | "hex", ru: Locale, layers: ReadonlySet<Layer> = new Set()): string {
  const t = (k: string) => ru[k] ?? k;
  const round = (id: string, name: string, label: string, cls = "", attrs = "") =>
    `<button type="button" id="${id}" class="ab-round${cls}" ${attrs} aria-label="${attrText(label)}" title="${attrText(label)}">${icon(name, 18, 2.4)}</button>`;
  const hexes = ACTIONS.map((a) => {
    const s = states[a];
    return `<button type="button" class="ab-hex${s.enabled ? "" : " off"}${s.on ? " on" : ""}" data-action="${a}" data-tut="act-${a}" aria-label="${attrText(t(`ui.act.${a}`))}" title="${attrText(s.tip)}" aria-disabled="${!s.enabled}"><span>${icon(a, 20, 2.4)}</span></button>`;
  }).join("");
  const toggles = LAYERS.map((l) => {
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
