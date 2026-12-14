// Stage 6 step 3, «Новый сценарий»: the dialog (in the editor's toolbar and,
// in the desktop app, on the editor's start screen). The scenario is made by
// the editor's backend (backend.ts): the dev server writes data/scenarios/<id>
// from a typed map folder path; the desktop app writes a working scenario from
// a map folder picked in the system dialog, or a copy of a working or built-in
// scenario (a built-in one is never written in place).

import type { CopySource, EditorBackend, MapFolder } from "./backend";
import { specProblems, type NewScenarioSpec } from "./new-scenario";

const esc = (s: unknown) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

export interface NewDialog {
  backend: EditorBackend;
  /** The interface texts (the side keys come from its `side.*`). */
  ru: Record<string, string>;
  /** The scenario open now (preselected as the copy's source), if any. */
  current?: string;
  /** Called with the new id once it is written. */
  created(id: string): void;
}

/** The value of a copy source in the dialog's list. */
export const sourceValue = (s: CopySource) => `${s.origin}:${s.id}`;

export function parseSource(v: string): CopySource | null {
  const m = /^(work|builtin):([a-z0-9_]{1,64})$/.exec(v);
  return m ? { origin: m[1] as CopySource["origin"], id: m[2]! } : null;
}

/** Opens the dialog in `#modal`. */
export async function newScenarioDialog(ctx: NewDialog): Promise<void> {
  const t = (k: string) => ctx.ru[k] ?? k;
  const desktop = ctx.backend.kind === "desktop";
  let sources: CopySource[] = [];
  try {
    sources = await ctx.backend.copySources();
  } catch {
    sources = ctx.current ? [{ id: ctx.current, origin: "work" }] : [];
  }
  const sideKeys = Object.keys(ctx.ru)
    .filter((k) => /^side\.[a-z0-9_]+$/.test(k))
    .map((k) => k.slice(5));
  const opt = (v: string, label: string, sel = false) => `<option value="${esc(v)}"${sel ? " selected" : ""}>${esc(label)}</option>`;
  const keys = sideKeys.map((k) => opt(k, `${t(`side.${k}`)} (${k})`)).join("");
  const label = (s: CopySource) => (s.origin === "builtin" && desktop ? `${s.id} ${t("editor.new.builtin")}` : s.id);
  const current = sources.find((s) => s.id === ctx.current && s.origin === "work") ?? sources.find((s) => s.id === ctx.current);
  const copyOptions = sources.map((s) => opt(sourceValue(s), label(s), s === current)).join("");
  const dir = desktop
    ? `<label>${esc(t("editor.new.dir"))} <span class="en-pick"><input type="text" id="en-dir" readonly placeholder="—"> <button type="button" id="en-pick">${esc(t("editor.new.pick"))}</button></span></label>`
    : `<label>${esc(t("editor.new.dir"))} <input type="text" id="en-dir" placeholder="/path/to/mapgen-out"></label>`;
  const modal = document.getElementById("modal")!;
  const box = modal.querySelector(".panel")!;
  box.innerHTML = `<h2>${esc(t("editor.new.title"))}</h2>
      <form id="en-form" class="en-form" novalidate>
        <label>${esc(t("editor.new.id"))} <input type="text" id="en-id" pattern="[a-z0-9_]{1,64}" required></label>
        <label>${esc(t("editor.new.name_ru"))} <input type="text" id="en-name-ru" required></label>
        <label>${esc(t("editor.new.name_en"))} <input type="text" id="en-name-en"></label>
        <fieldset><legend>${esc(t("editor.new.source"))}</legend>
          <label class="es-check"><input type="radio" name="en-from" value="map" checked> ${esc(t("editor.new.from_map"))}</label>
          <label class="es-check"><input type="radio" name="en-from" value="copy"> ${esc(t("editor.new.from_copy"))}</label>
          <div id="en-map">
            ${dir}
            <label>${esc(t("editor.new.date"))} <input type="date" id="en-date"></label>
            <label>${esc(t("editor.new.side0"))} <select id="en-side0">${keys}</select></label>
            <label>${esc(t("editor.new.side1"))} <select id="en-side1">${keys}</select></label>
          </div>
          <div id="en-copy" hidden><label>${esc(t("editor.new.copy_of"))} <select id="en-copy-of">${copyOptions}</select></label></div>
        </fieldset>
        <p class="help muted">${esc(t(desktop ? "editor.new.help_desktop" : "editor.new.help"))}</p>
        <div id="en-error" class="bad"></div>
        <div class="menu"><button type="submit" id="en-create">${esc(t("editor.new.create"))}</button><button type="button" id="en-cancel">${esc(t("ui.cancel"))}</button></div>
      </form>`;
  modal.style.display = "flex";
  const val = (id: string) => (document.getElementById(id) as HTMLInputElement | HTMLSelectElement).value;
  const side1 = document.getElementById("en-side1") as HTMLSelectElement;
  if (side1.options.length > 1) side1.selectedIndex = 1;
  const mode = () => (document.querySelector<HTMLInputElement>('input[name="en-from"]:checked')?.value === "copy" ? "copy" : "map");
  for (const r of document.querySelectorAll<HTMLInputElement>('input[name="en-from"]')) {
    r.onchange = () => {
      document.getElementById("en-map")!.hidden = mode() !== "map";
      document.getElementById("en-copy")!.hidden = mode() !== "copy";
    };
  }
  const close = () => (modal.style.display = "none");
  document.getElementById("en-cancel")!.onclick = close;
  const error = (text: string) => (document.getElementById("en-error")!.textContent = text);
  /** Desktop: the map folder picked in the system dialog. */
  let picked: MapFolder | null = null;
  const pick = document.getElementById("en-pick");
  if (pick && ctx.backend.pickMapFolder) {
    const pickMap = ctx.backend.pickMapFolder.bind(ctx.backend);
    pick.onclick = async () => {
      try {
        const f = await pickMap();
        if (!f) return;
        picked = f;
        (document.getElementById("en-dir") as HTMLInputElement).value = f.name;
        error("");
      } catch (e) {
        error(t("editor.new.failed").replace("{error}", e instanceof Error ? e.message : String(e)));
      }
    };
  }
  (document.getElementById("en-form") as HTMLFormElement).onsubmit = async (e) => {
    e.preventDefault();
    const source = parseSource(val("en-copy-of"));
    const spec: NewScenarioSpec = {
      id: val("en-id").trim(),
      name: { ru: val("en-name-ru"), en: val("en-name-en") },
      from: mode() === "map" ? { kind: "map", dir: val("en-dir").trim() } : { kind: "copy", scenario: source?.id ?? "" },
      ...(mode() === "map" ? { startDate: val("en-date"), sides: [val("en-side0"), val("en-side1")] as [string, string] } : {}),
    };
    const bad = specProblems(spec);
    if (bad.length) return error(bad.map((b) => t(`editor.new.bad.${b}`)).join(" "));
    let r: "created" | "exists";
    try {
      r = await ctx.backend.create(spec, { ...(source ? { origin: source.origin } : {}), ...(picked ? { map: picked } : {}) });
    } catch (err) {
      return error(t("editor.new.failed").replace("{error}", err instanceof Error ? err.message : String(err)));
    }
    if (r === "exists") return error(t("editor.new.exists").replace("{id}", spec.id));
    close();
    ctx.created(spec.id);
  };
  document.getElementById("en-id")!.focus();
}
