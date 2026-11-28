// «Отчёт о целях войны» at the start of a new game, as in Strategic Command
// («REPORT ON AXIS WAR AIMS»): a parchment sheet in a dark frame, the side's
// round flag badge, its role text from the briefing (R-UI-07
// `briefing.<id>.role.<side>`), «Щёлкните, чтобы закрыть». The full briefing
// stays in the in-game menu.

import { fill, paragraphs, type Locale } from "../history";
import { esc } from "./scenario-screen";

/** The window's markup: `side` — the side's name, `badge` — its flag badge, `roleKey` — the role text key. */
export function warAimsHtml(side: string, badge: string, roleKey: string, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const title = fill(t("ui.aims.title"), { side });
  return `<div class="wa-box" role="dialog" aria-modal="true" aria-label="${esc(title)}">
    <div class="wa-sheet">
      <div class="wa-head"><h2 class="wa-title">${esc(title)}</h2><div class="wa-flag">${badge}</div></div>
      <div class="wa-text">${paragraphs(ru, roleKey)}</div>
      <div class="wa-close">${esc(t("ui.aims.close"))}</div>
    </div>
  </div>`;
}

/** Shows the window; a click anywhere or Enter / Escape / Space closes it. */
export function showWarAims(html: string): Promise<void> {
  const root = document.createElement("div");
  root.id = "aims";
  root.innerHTML = html;
  document.body.appendChild(root);
  return new Promise((resolve) => {
    const close = () => {
      document.removeEventListener("keydown", onKey, true);
      root.remove();
      resolve();
    };
    // Captured so the game's keys (Enter = end of phase) do not fire under the window.
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Enter" || e.key === "Escape" || e.key === " ") {
        e.preventDefault();
        e.stopPropagation();
        close();
      }
    };
    document.addEventListener("keydown", onKey, true);
    root.addEventListener("click", close);
  });
}
