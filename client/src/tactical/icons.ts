// Inline SVG icons of the tactical HUD: support kinds (top bar and the
// sheet's call buttons) and the score's «i». currentColor, 24 × 24 view box.

import type { SupportKind } from "./text";

const svg = (body: string) =>
  `<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;

export const SUPPORT_ICONS: Record<SupportKind, string> = {
  // A shell bursting.
  artillery: svg(
    '<circle cx="12" cy="12" r="3.2" fill="currentColor"/><path d="M12 2.5v4M12 17.5v4M2.5 12h4M17.5 12h4M5.2 5.2l2.8 2.8M16 16l2.8 2.8M5.2 18.8 8 16M16 8l2.8-2.8"/>',
  ),
  // A cloud.
  smoke: svg('<path d="M7 18h10.5a3.5 3.5 0 0 0 .4-7 5 5 0 0 0-9.6-1.4A4 4 0 0 0 7 18z" fill="currentColor" fill-opacity="0.35"/>'),
  // A mortar tube on a base plate.
  mortar: svg('<path d="M8 17 16 5"/><path d="M14.2 3.8l3.6 2.4"/><path d="M4 19.5h10"/><path d="M11 12.5l3 7"/>'),
  // An aircraft from above.
  air: svg('<path d="M12 2.8c.9 0 1.4 1 1.4 2.4v4.3l7.3 4.1v2l-7.3-2.1v3.9l2.3 1.7v1.6L12 19.8l-3.7.9v-1.6l2.3-1.7v-3.9l-7.3 2.1v-2l7.3-4.1V5.2c0-1.4.5-2.4 1.4-2.4z" fill="currentColor" stroke-width="1"/>'),
  // A star: any kind.
  any: svg('<path d="M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.8L12 16.8l-5.2 2.8 1-5.8-4.3-4.1 5.9-.8z" fill="currentColor" fill-opacity="0.35"/>'),
};

export const INFO_ICON = `<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9.5"/><path d="M12 11v6M12 7.2v.6" stroke-linecap="round"/></svg>`;

export const FLAG_ICON = `<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" fill="currentColor"><path d="M5 21V3.5h1.8V4h11.7l-2.6 4.3 2.6 4.2H6.8V21z"/></svg>`;
