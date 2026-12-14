// Stage 6, the editor in the desktop app: its start screen. The app edits
// only the author's working scenarios (`<app data>/editor/<id>/`); a built-in
// scenario is opened as a copy under a new id («Новый сценарий» → «Копия»).
// Shown when the editor opens without a working scenario: from the main menu,
// or by a link to a scenario that is not among the working ones.

import type { EditorBackend } from "./backend";
import { newScenarioDialog } from "./new-dialog";

const esc = (s: unknown) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

export interface HomeContext {
  backend: EditorBackend;
  locale: Record<string, string>;
  /** The scenario asked for that is not a working one (offered as the copy's source). */
  missing: string | null;
  /** Opens the editor on a working scenario. */
  open(id: string): void;
  /** Imports a package file as a working scenario (checked in WASM first); the id, or an error text. */
  importPackage(file: File): Promise<{ id: string } | { error: string }>;
  toMenu(): void;
}

/** The markup of the start screen (exported for tests). */
export function homeHtml(ids: string[], t: (k: string) => string, missing: string | null): string {
  const rows = ids.length
    ? `<ul class="eh-list">${ids.map((id) => `<li><button type="button" class="eh-open" data-id="${esc(id)}">${esc(id)}</button> <button type="button" class="eh-del" data-id="${esc(id)}" title="${esc(t("editor.home.delete"))}">✕</button></li>`).join("")}</ul>`
    : `<p class="muted">${esc(t("editor.home.empty"))}</p>`;
  return `<h2>${esc(t("editor.home.title"))}</h2>
    ${missing ? `<p class="bad" id="eh-missing">${esc(t("editor.home.missing").replace("{id}", missing))}</p>` : ""}
    <p class="muted">${esc(t("editor.home.help"))}</p>
    ${rows}
    <div class="menu"><button type="button" id="eh-new">${esc(t("editor.new.open"))}</button>
    <button type="button" id="eh-import">${esc(t("editor.package.import"))}</button><input type="file" id="eh-file" accept=".zip,application/zip" hidden>
    <button type="button" id="eh-menu">${esc(t("ui.mm.to_main"))}</button></div>
    <p id="eh-status" class="muted"></p>`;
}

export async function editorHome(ctx: HomeContext): Promise<void> {
  const t = (k: string) => ctx.locale[k] ?? k;
  const panel = document.getElementById("panel")!;
  const render = async () => {
    let ids: string[] = [];
    try {
      ids = await ctx.backend.list();
    } catch (e) {
      ids = [];
      console.warn(`[editor] working scenarios: ${String(e)}`);
    }
    panel.innerHTML = homeHtml(ids, t, ctx.missing);
    panel.style.display = "block";
    const status = (s: string) => (document.getElementById("eh-status")!.textContent = s);
    for (const b of panel.querySelectorAll<HTMLButtonElement>(".eh-open")) b.onclick = () => ctx.open(b.dataset.id!);
    for (const b of panel.querySelectorAll<HTMLButtonElement>(".eh-del")) {
      b.onclick = async () => {
        const id = b.dataset.id!;
        if (!ctx.backend.remove || !confirm(t("editor.home.delete_confirm").replace("{id}", id))) return;
        await ctx.backend.remove(id);
        await render();
      };
    }
    document.getElementById("eh-new")!.onclick = () =>
      void newScenarioDialog({ backend: ctx.backend, ru: ctx.locale, ...(ctx.missing ? { current: ctx.missing } : {}), created: (id) => ctx.open(id) });
    const input = document.getElementById("eh-file") as HTMLInputElement;
    document.getElementById("eh-import")!.onclick = () => input.click();
    input.onchange = async () => {
      const f = input.files?.[0];
      input.value = "";
      if (!f) return;
      const r = await ctx.importPackage(f);
      if ("id" in r) ctx.open(r.id);
      else status(r.error);
    };
    document.getElementById("eh-menu")!.onclick = () => ctx.toMenu();
  };
  await render();
}
