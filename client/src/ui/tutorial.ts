// The lesson engine's client side (GDD section 16, R-TUT-02…05) shared by
// the «Академия командования» (ui/academy): the lesson meta the client
// reads, the core's step status, the stable HUD ids a step may light up and
// the glow. Whether a step is done is decided by the core's tutorial
// tracker (WASM `Game.tutorialStatus`), never here. The «Обучение» tab of
// the «Срединные земли» lessons was removed (designer decision 2026-11-30).

/** `tutorial.json` fields the client reads besides the steps (the tracker has those). */
export interface LessonMeta {
  block: "academy";
  order: number;
  name: string;
  about: string;
  summary: string;
  player: number;
  windows?: boolean;
  /** R-ACAD-02: `passive` (default) or `ai` — the live AI v1. */
  opponent?: "passive" | "ai";
}

/** WASM `tutorialStatus()`: what the lesson window shows. */
export interface TutorialStatus {
  attempt?: { text: string; unit: number; target: number } | null;
  index: number;
  total: number;
  finished: boolean;
  id: string | null;
  text: string | null;
  hex: [number, number] | null;
  ui: string | null;
  failed: string | null;
  summary: string;
  passed: string[];
  skipped: string[];
}

/** Stable ids a step may light up (R-TUT-03): element ids or `data-tut` values in the HUD. */
export const TUTORIAL_UI_IDS = [
  "end-phase",
  "layer-supply",
  "layer-zoc",
  "layer-hq",
  "layer-umbrella",
  "layer-objectives",
  "layer-trail",
  "settings",
  "help",
  "save-game",
  "to-menu",
  "prev-unit",
  "next-unit",
  "info-mode",
  "strike",
  "advance",
  "act-reinforce",
  "act-elite",
  "act-transfer",
  "act-pin",
  "act-bombard",
  "act-bridge",
  "act-heli",
  "act-undo",
  "tab-map",
  "tab-purchases",
  "tab-reinforcements",
  "tab-tech",
  "tab-reports",
  "tab-decisions",
] as const;

/** The scenario the menu shows first (and the default of a page without `scenario`). */
export const FIRST_SCENARIO = "golan67";

/** CSS that lights the step's interface element (survives HUD re-renders). */
export function glowCss(ui: string | null): string {
  if (!ui || !/^[a-z0-9-]+$/.test(ui)) return "";
  return `#${ui}, [data-tut="${ui}"] { animation: tut-glow 1.1s ease-in-out infinite alternate; }`;
}
