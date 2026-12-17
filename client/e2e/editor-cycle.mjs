// Stage 6, step 7 «Проверка сценария и приёмка этапа»: the full cycle of the
// editor without touching JSON by hand. On the dev server: a new scenario
// from a mapgen map folder (a fixture copied from the Cyprus lesson's map) →
// properties and sides → units of both sides → an objective and the victory
// threshold → an event (a reinforcement with its arrival turn, then its
// window and texts) → the briefing's texts → «Проверка» (everything `sim
// check-data` says, with links to the place: the start menu, an event after
// the last turn, a text without a translation, a unit off the passable
// ground) → save → `sim check-data` passes on the repository → export of the
// package. On a production build (vite preview: a clean copy that does not
// have the scenario) the package installs in «Пользовательские» and a game
// against the AI is played to its outcome.
// The scenario folder and the start menu entry are removed at the end.
//
//   npm run dev                                         # in another terminal
//   npm run build && npx vite preview --port 4173       # in a third one (before the run: a clean copy)
//   npm run e2e:editor-cycle — E2E_URL (dev), E2E_PREVIEW_URL (production), CHROME, SIM, E2E_SHOTS
import puppeteer from "puppeteer-core";
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const BASE = process.env.E2E_URL ?? "http://localhost:5173/";
const PREVIEW = process.env.E2E_PREVIEW_URL ?? "http://localhost:4173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const repo = fileURLToPath(new URL("../../", import.meta.url));
const work = mkdtempSync(join(tmpdir(), "cl-e2e-cycle-"));
const ID = `e2e_cycle_${process.pid}`;
const folder = join(repo, "data/scenarios", ID);
const indexFile = join(repo, "data/scenarios/index.json");
const indexBytes = readFileSync(indexFile);
const checks = {};
const errors = [];
const check = (name, ok) => { checks[name] = !!ok; };
const P = (path) => `[data-ep='${JSON.stringify(path)}']`;
const sim = process.env.SIM ?? join(repo, "target/release/sim");

// The map fixture: what `mapgen` + `mapgen bake` leave in a folder.
const source = join(repo, "data/scenarios/academy_01_cyprus74");
const mapDir = join(work, "map");
mkdirSync(mapDir);
for (const f of ["map.json", "hillshade.json", "hillshade.png", "tiles.json", "tiles", "LICENSE-DATA.md"]) cpSync(join(source, f), join(mapDir, f), { recursive: true });
const map = JSON.parse(readFileSync(join(mapDir, "map.json"), "utf8"));
const START = "1974-07-20";
// Passable hexes of each side (by the map's control), far apart.
const BLOCKED = ["water", "sea", "mountains", "high_mountains", "marsh"];
const owned = [[], []];
const water = [];
for (let r = 0; r < map.height; r++) {
  for (let c = 0; c < map.width; c++) {
    const t = map.legend[map.terrain[r][c]].terrain;
    if (t === "water" || t === "sea") water.push([c, r]);
    if (BLOCKED.includes(t)) continue;
    const s = map.control_legend?.[map.control?.[r]?.[c]];
    if (s === 0 || s === 1) owned[s].push([c, r]);
  }
}
const downloads = join(work, "downloads");
mkdirSync(downloads);
const read = (f) => JSON.parse(readFileSync(join(folder, f), "utf8"));

let browser;
try {
  if (shots) mkdirSync(shots, { recursive: true });
  if (existsSync(folder)) throw new Error(`${folder} exists`);
  check("fixture: hexes of both sides and water", owned[0].length >= 2 && owned[1].length >= 4 && water.length > 0);
  browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  const page = await browser.newPage();
  page.setDefaultTimeout(90000);
  page.setDefaultNavigationTimeout(180000);
  page.on("pageerror", (e) => errors.push(String(e)));
  // A missing card.webp (404) is how the briefing tab learns there is none.
  page.on("console", (m) => { if (m.type() === "error" && !m.text().includes("404")) errors.push(`${m.text()} ${m.location()?.url ?? ""}`); });
  const cdp = await page.createCDPSession();
  await cdp.send("Page.setDownloadBehavior", { behavior: "allow", downloadPath: downloads });
  await page.setViewport({ width: 1600, height: 1000 });
  const url = (params) => { const u = new URL(BASE); u.search = new URLSearchParams(params).toString(); return u.href; };
  const settled = () => page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const ready = async () => {
    await page.waitForSelector("#ed-tool", { visible: true, timeout: 180000 });
    await page.waitForFunction(() => !!window.__cl?.screenOf);
    await settled();
  };
  const session = () => page.evaluate((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null"), ID);
  /** Waits for the session's documents to satisfy `body` (over `d`: {scn, map, events, briefing, texts}). */
  const waitDocs = (body) => page.waitForFunction(new Function("id", `const d = JSON.parse(sessionStorage.getItem("cl.editor." + id) ?? "null"); return !!d && (${body});`), {}, ID);
  /** As `waitDocs`, or no session copy at all (the documents are back to the saved files). */
  const waitSaved = (body) => page.waitForFunction(new Function("id", `const d = JSON.parse(sessionStorage.getItem("cl.editor." + id) ?? "null"); return !d || (${body});`), {}, ID);
  const tap = async (at) => {
    await page.evaluate(([c, r]) => window.__cl.show(c, r), at);
    await settled();
    const p = await page.evaluate(([c, r]) => window.__cl.screenOf(c, r), at);
    const hit = await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, p);
    if (hit !== "CANVAS") throw new Error(`hex ${at} covered by ${hit}`);
    await page.mouse.click(p.x, p.y);
    await settled();
  };
  const setInput = (selector, value) =>
    page.evaluate(
      (s, v) => {
        const el = document.querySelector(s);
        if (!el) throw new Error(`no ${s}`);
        if (el.type === "checkbox") el.checked = v;
        else el.value = v;
        el.dispatchEvent(new Event("change", { bubbles: true }));
      },
      selector,
      value,
    );
  const openTab = async (tab) => {
    if (!(await page.$("#es-tab-props"))) await page.click("#ed-scn-open");
    // The panel re-renders after each change: click whatever button is there now.
    await page.evaluate((t) => document.getElementById(`es-tab-${t}`).click(), tab);
    await page.waitForSelector(`#es-tab-${tab}.on`);
  };
  const closePanel = () => page.evaluate(() => document.getElementById("es-close")?.click());
  const save = async () => {
    await page.click("#ed-save");
    await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === true);
  };
  /** The «Проверка» tab after its run: {errors, warnings, items: [{level, area, kind, text, links}]}. */
  const checked = async () => {
    await page.waitForSelector("#ck-summary[data-errors]", { timeout: 120000 });
    return page.evaluate(() => {
      const s = document.getElementById("ck-summary");
      return {
        errors: Number(s.dataset.errors),
        warnings: Number(s.dataset.warnings),
        items: [...document.querySelectorAll(".ck-item")].map((li) => ({
          level: li.dataset.level,
          area: li.dataset.area,
          kind: li.dataset.kind ?? null,
          text: li.textContent ?? "",
          links: [...li.querySelectorAll(".ck-go")].map((b) => JSON.parse(b.dataset.ck)),
        })),
      };
    });
  };
  /** Clicks the link `match` of the first finding `pick`. */
  const follow = (pick, match) =>
    page.evaluate(
      (pick, match) => {
        for (const li of document.querySelectorAll(".ck-item")) {
          if (pick.area && li.dataset.area !== pick.area) continue;
          if (pick.kind && li.dataset.kind !== pick.kind) continue;
          for (const b of li.querySelectorAll(".ck-go")) {
            const l = JSON.parse(b.dataset.ck);
            if (Object.entries(match).every(([k, v]) => JSON.stringify(l[k]) === JSON.stringify(v))) {
              b.click();
              return true;
            }
          }
        }
        return false;
      },
      pick,
      match,
    );
  const shot = async (name) => { if (shots) await page.screenshot({ path: join(shots, `editor-cycle-${name}.png`) }); };

  // (1) New scenario from the map folder.
  await page.goto(url({ mode: "edit", scenario: "golan67" }), { waitUntil: "networkidle0", timeout: 180000 });
  await ready();
  await page.click("#ed-new");
  await page.waitForSelector("#en-form", { visible: true });
  await page.type("#en-id", ID);
  await page.type("#en-name-ru", "Полный цикл редактора");
  await page.type("#en-name-en", "Editor full cycle");
  await page.type("#en-dir", mapDir);
  await setInput("#en-date", START);
  await page.select("#en-side0", "tur");
  await page.select("#en-side1", "cyp");
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 180000 }), page.click("#en-create")]);
  await ready();
  check("new: the editor opens the new scenario", new URL(page.url()).searchParams.get("scenario") === ID && existsSync(join(folder, "scenario.json")));

  // (2) Properties and sides.
  await openTab("props");
  await page.waitForSelector('[data-path="last_turn"]', { visible: true });
  await setInput('[data-path="last_turn"]', "3");
  await waitDocs("d.scn.last_turn === 3");
  await openTab("sides");
  await page.waitForSelector('fieldset[data-side="1"]', { visible: true });
  await setInput('fieldset[data-side="1"] [data-color]', "#2f6fb0");
  await waitDocs('d.scn.sides[1].color === "#2f6fb0"');
  await setInput('fieldset[data-side="0"] [data-num="national_morale_pct"]', "90");
  await waitDocs("d.scn.sides[0].national_morale_pct === 90");
  check("properties and sides: last turn 3, colour, morale", true);
  await closePanel();

  // (3) Units: an HQ and an infantry brigade per side.
  await page.select("#ed-tool", "unit");
  const place = async (side, cls, at, count) => {
    await page.select("#ed-side", String(side));
    await page.select("#ed-class", cls);
    await tap(at);
    await waitDocs(`d.scn.units.length === ${count}`);
    await page.keyboard.press("Escape");
  };
  // Side 0 holds two hexes of this map: its reinforcement lands in the first free hex of side 1.
  const [a0, a1, a2] = [owned[0][0], owned[0][1], owned[1][0]];
  const [b0, b1] = [owned[1][owned[1].length - 1], owned[1][owned[1].length - 2]];
  await place(0, "hq", a0, 1);
  await place(0, "infantry", a1, 2);
  await place(1, "hq", b0, 3);
  await place(1, "infantry", b1, 4);
  const units = (await session()).scn.units;
  check("units: an HQ and infantry per side", JSON.stringify(units.map((u) => [u.side, u.class])) === JSON.stringify([[0, "hq"], [0, "infantry"], [1, "hq"], [1, "infantry"]]));

  // (4) An objective and the victory threshold.
  const goal = owned[1][Math.floor(owned[1].length / 2)];
  await page.select("#ed-tool", "goals");
  await page.waitForSelector("#ed-goal", { visible: true });
  await page.select("#ed-goal", "objective");
  await tap(goal);
  await waitDocs("(d.scn.objectives ?? []).length === 1");
  await openTab("victory");
  await page.waitForSelector('[data-vic="0:victory"]', { visible: true });
  await setInput('[data-vic="0:victory"]', "5");
  await waitDocs("(d.scn.victory ?? []).some((v) => v.side === 0 && v.victory === 5)");
  check("objective and victory: one objective, side 0 wins at 5 VP", true);
  await closePanel();

  // (5) An event: a reinforcement with its arrival turn.
  await page.select("#ed-tool", "unit");
  await page.waitForSelector("#ed-arrive", { visible: true });
  await page.select("#ed-side", "0");
  await page.select("#ed-class", "infantry");
  await setInput("#ed-arrive", "2");
  await tap(a2);
  await waitDocs('d.events.events.length === 1 && d.events.events[0].id === "reinf_tur_t2" && d.events.events[0].trigger.turn === 2');
  await setInput("#ed-arrive", "");
  check("event: a reinforcement arriving on turn 2", true);

  // (6) The briefing: the four placeholder texts rewritten, in both languages.
  await openTab("briefing");
  const tk = (key, lang) => `[data-tk="${key}"][data-lang="${lang}"]`;
  const texts = {
    essay: ["Июль 1974 года. Учебный сценарий полного цикла редактора.", "July 1974. A training scenario of the editor's full cycle."],
    question: ["Удержит ли каждая сторона свой берег?", "Will each side hold its shore?"],
    "role.tur": ["Высадитесь и удержите плацдарм.", "Land and hold the bridgehead."],
    "role.cyp": ["Не дайте десанту расшириться.", "Keep the landing from growing."],
  };
  for (const [field, [ru, en]] of Object.entries(texts)) {
    const key = `briefing.${ID}.${field}`;
    await page.waitForSelector(tk(key, "ru"));
    await setInput(tk(key, "ru"), ru);
    await waitDocs(`d.texts.ru[${JSON.stringify(key)}] === ${JSON.stringify(ru)}`);
    await setInput(tk(key, "en"), en);
    await waitDocs(`d.texts.en[${JSON.stringify(key)}] === ${JSON.stringify(en)}`);
  }
  await page.waitForFunction(() => !document.getElementById("bf-placeholders"));
  check("briefing: no placeholder text left", true);
  // The objective's name on «Тексты».
  await openTab("texts");
  const placeSel = `[data-place="${goal[0]},${goal[1]}"]`;
  await page.waitForSelector(`${placeSel}[data-lang="ru"]`);
  await setInput(`${placeSel}[data-lang="ru"]`, "Высота у переправы");
  await setInput(`${placeSel}[data-lang="en"]`, "Hill at the crossing");
  await waitDocs(`d.texts.en["place.${ID}.${goal[0]}_${goal[1]}"] === "Hill at the crossing"`);
  await save();
  check("save: scenario, events, briefing texts on disk", read("scenario.json").units.length === 4 && read("events.json").events.length === 1 && read("locale/en.json")[`briefing.${ID}.essay`] === texts.essay[1]);
  await shot("01-built");

  // (7) «Проверка»: the start menu first.
  await openTab("review");
  let r = await checked();
  check("check: the only error — the scenario is not in the start menu", r.errors === 1 && r.items.length === 1 && r.items[0].area === "menu");
  await shot("02-check-menu");
  await follow({ area: "menu" }, { kind: "menu" });
  await page.waitForFunction(() => document.getElementById("ck-summary")?.dataset.errors === "0", { timeout: 120000 });
  r = await checked();
  check("check: «Внести в меню» writes index.json, no errors", r.errors === 0 && JSON.parse(readFileSync(indexFile, "utf8")).scenarios.includes(ID));
  const indexNow = readFileSync(indexFile, "utf8");
  check("menu: the rest of index.json byte for byte", indexNow.replace(new RegExp(`,\\n\\s*"${ID}"`), "") === indexBytes.toString("utf8"));

  // (8) Problems the check finds — with the way to their place.
  // An event after the last turn → the event in «События».
  await openTab("props");
  await setInput('[data-path="last_turn"]', "1");
  await waitDocs("d.scn.last_turn === 1");
  await openTab("review");
  r = await checked();
  const late = r.items.find((i) => i.kind === "event_turn_after_end");
  check("check: an event after the last turn — an error of «События и решения» linking the event", !!late && late.area === "events" && late.links.some((l) => l.kind === "record" && l.id === "reinf_tur_t2"));
  check("check: unsaved edits are checked (the file still says turn 3)", read("scenario.json").last_turn === 3);
  await follow({ kind: "event_turn_after_end" }, { kind: "record" });
  await page.waitForSelector("#es-tab-events.on");
  await page.waitForSelector('#evb-events li[data-ei="0"].on');
  check("link: opens «События» with that event", true);
  await page.click("#ed-undo");
  // Back to the saved files: the editor drops its session copy.
  await waitSaved("d.scn.last_turn === 3");

  // A unit on water → the unit's card.
  await closePanel();
  await page.select("#ed-tool", "select");
  await tap(a1);
  const before = read("scenario.json").units[1].hex;
  // The selected infantry moves to the empty hex tapped next.
  await tap(water[0]);
  await waitDocs(`d.scn.units[1].hex[0] === ${water[0][0]} && d.scn.units[1].hex[1] === ${water[0][1]}`);
  await openTab("review");
  r = await checked();
  const wet = r.items.find((i) => i.area === "units" && i.links.some((l) => l.kind === "unit" && l.unit === 1));
  check("check: a unit on water — an error of «Юниты» linking the unit", !!wet && wet.level === "error");
  await follow({ area: "units" }, { kind: "unit", unit: 1 });
  await page.waitForFunction(() => !document.getElementById("ed-scn") || document.getElementById("ed-scn").style.display === "none");
  check("link: the unit's card opens", await page.evaluate(() => (document.getElementById("ed-props")?.textContent ?? "").length > 0));
  await page.click("#ed-undo");
  await waitSaved(`d.scn.units[1].hex[0] === ${before[0]} && d.scn.units[1].hex[1] === ${before[1]}`);

  // The event's window with a title key that has no text yet → «Тексты».
  await openTab("events");
  // The link above left the event open; a click on an open record would close it.
  if (!(await page.$('#evb-events li[data-ei="0"].on'))) await page.click('#evb-events li[data-ei="0"] .evb-pick');
  await page.waitForSelector("#evb-record", { visible: true });
  await setInput(P(["events", 0, "important"]), true);
  const titleKey = `event.${ID}.landing.title`;
  await setInput(P(["events", 0, "window", "title"]), titleKey);
  await waitDocs(`d.events.events[0].window?.title === ${JSON.stringify(titleKey)}`);
  await openTab("review");
  r = await checked();
  const missing = r.items.find((i) => i.area === "texts" && i.links.some((l) => l.kind === "text" && l.key === titleKey));
  check("check: a key without a text — an error of «Тексты» linking the key", !!missing && missing.level === "error");
  // Designer 2026-12-17: the tab speaks the interface language (check.<code>), not check-data's English.
  check("check: the finding in Russian", !!missing && missing.text.includes("Ключи без текста") && !missing.text.includes("keys without a text"));
  await shot("03-check-text");
  await follow({ area: "texts" }, { kind: "text", key: titleKey });
  await page.waitForSelector("#es-tab-texts.on");
  await page.waitForSelector(`${tk(titleKey, "ru")}`);
  check("link: «Тексты» filtered to the key", (await page.$eval("#tx-filter", (e) => e.value)) === titleKey);
  await setInput(tk(titleKey, "ru"), "Подкрепления высадились");
  await waitDocs(`d.texts.ru[${JSON.stringify(titleKey)}] === "Подкрепления высадились"`);
  await setInput(tk(titleKey, "en"), "Reinforcements have landed");
  await waitDocs(`d.texts.en[${JSON.stringify(titleKey)}] === "Reinforcements have landed"`);
  await openTab("review");
  r = await checked();
  check("check: fixed in the editor — no errors, no warnings", r.errors === 0 && r.warnings === 0);
  await save();
  await page.waitForFunction(() => document.getElementById("ck-summary")?.dataset.errors === "0", { timeout: 120000 });
  await shot("04-check-clean");

  // (9) Stage acceptance: `sim check-data` on the repository passes with the scenario.
  let out = "";
  try {
    out = existsSync(sim)
      ? execFileSync(sim, ["check-data"], { cwd: repo, encoding: "utf8" })
      : execFileSync("cargo", ["run", "--release", "-q", "-p", "sim", "--", "check-data"], { cwd: repo, encoding: "utf8" });
  } catch (e) {
    errors.push(`check-data: ${e.stdout ?? ""}${e.stderr ?? ""}`);
  }
  console.log(`check-data: ${out.split("\n").filter((l) => l.startsWith(ID) || l.startsWith("data:")).join(" | ")}`);
  check("acceptance: sim check-data passes, the scenario among them (4 units at the start)", new RegExp(`^${ID}: ok \\(4 units\\)$`, "m").test(out) && /^data: ok/m.test(out));
  const files = ["scenario.json", "events.json", "briefing.json", "locale/ru.json", "locale/en.json"];
  check("acceptance: every file written by the editor", files.every((f) => existsSync(join(folder, f))));

  // (10) Export the package.
  await page.click("#ed-pkg-export");
  const zip = join(downloads, `${ID}.zip`);
  await page.waitForFunction(() => (document.getElementById("ed-status")?.textContent ?? "").includes(".zip") || (document.getElementById("ed-status")?.textContent ?? "").includes("не собран"), { timeout: 180000 });
  for (let i = 0; i < 300 && !existsSync(zip); i++) await new Promise((res) => setTimeout(res, 200));
  if (!existsSync(zip)) errors.push(`export: ${await page.$eval("#ed-status", (e) => e.textContent)}`);
  check("export: the package downloaded", existsSync(zip));
  const pkg = join(work, `${ID}.zip`);
  if (existsSync(zip)) cpSync(zip, pkg);

  // (11) A clean copy: the production build, «Пользовательские», a game against the AI to its outcome.
  const ctx = await browser.createBrowserContext();
  const prod = await ctx.newPage();
  prod.setDefaultTimeout(60000);
  prod.on("pageerror", (e) => errors.push(`production: ${e}`));
  prod.on("console", (m) => { if (m.type() === "error") errors.push(`production: ${m.text()}`); });
  await prod.setViewport({ width: 1600, height: 1000 });
  const purl = (search) => { const u = new URL(PREVIEW); u.search = search; return u.href; };
  await prod.goto(purl("menu=1"), { waitUntil: "networkidle0", timeout: 120000 });
  check("clean copy: a production build (no dev hook)", await prod.evaluate(() => !("__cl" in window)));
  await prod.evaluate(async () => {
    localStorage.clear();
    await new Promise((resolve) => { const r = indexedDB.deleteDatabase("ceasefire-line"); r.onsuccess = r.onerror = r.onblocked = () => resolve(); });
  });
  await prod.reload({ waitUntil: "networkidle0" });
  await prod.waitForSelector("#mm-hotseat", { visible: true });
  await prod.click("#mm-hotseat");
  await prod.waitForSelector("#ss-play", { visible: true });
  check("clean copy: the build does not have the scenario", !(await prod.$$eval("[data-scenario]", (els) => els.map((e) => e.dataset.scenario))).includes(ID));
  await prod.click("#ss-cancel");
  await prod.waitForSelector("#mm-user", { visible: true });
  await prod.click("#mm-user");
  await prod.waitForSelector("#us-install", { visible: true });
  const [chooser] = await Promise.all([prod.waitForFileChooser(), prod.click("#us-install")]);
  await chooser.accept([pkg]);
  await prod.waitForFunction(() => !!document.querySelector("#us-note .us-msg.ok, #us-note .us-msg.error, #us-note .us-confirm"), { timeout: 120000 });
  const note = await prod.$eval("#us-note", (e) => e.innerText);
  check("clean copy: the package installs in «Пользовательские»", (await prod.$("#us-note .us-msg.ok")) !== null && note.includes("Полный цикл редактора"));
  if (!(await prod.$("#us-note .us-msg.ok"))) errors.push(`install: ${note}`);
  await prod.click("#us-vs-ai");
  await prod.waitForSelector("#sd-ok", { visible: true });
  await prod.click("#sd-ok");
  // Game options, when the build asks for them.
  await prod.waitForFunction(() => !!document.getElementById("op-ok") || document.getElementById("top")?.textContent?.includes("Ход"), { timeout: 120000 });
  if (await prod.$("#op-ok")) await prod.click("#op-ok");
  await prod.waitForFunction(() => document.getElementById("top")?.textContent?.includes("Ход"), { timeout: 120000 });
  check("game: the user scenario against the AI", new URL(prod.url()).searchParams.get("scenario") === `user:${ID}`);
  // Windows (war aims, events, phase summaries) close as they come; the player ends each phase.
  await prod.evaluate(() =>
    setInterval(() => {
      document.getElementById("aims")?.click();
      const story = document.getElementById("story");
      if (story && story.style.display === "flex") {
        (window.__storiesSeen ??= []).push(story.innerText);
        story.querySelector(".story-ok")?.click();
      }
      const close = document.getElementById("m-close");
      if (close && document.getElementById("modal")?.style.display === "flex") close.click();
    }, 150),
  );
  const over = () => prod.evaluate(() => !!document.getElementById("again") && document.getElementById("modal")?.style.display === "flex");
  let phases = 0;
  for (let guard = 0; guard < 80 && !(await over()); guard++) {
    const button = await prod.$("#end-phase");
    if (button && (await prod.evaluate((b) => !b.disabled && b.offsetParent !== null, button))) {
      await prod.evaluate(() => document.getElementById("end-phase").click());
      await new Promise((res) => setTimeout(res, 300));
      await prod.evaluate(() => { const b = document.getElementById("end-anyway"); if (b && b.offsetParent) b.click(); });
      phases++;
    }
    await new Promise((res) => setTimeout(res, 700));
  }
  const outcome = await prod.evaluate(() => document.querySelector("#modal .panel h2")?.textContent ?? "");
  check("game: played to its outcome against the AI", (await over()) && outcome.length > 0);
  check("game: the player's phases ended through the interface", phases >= 3);
  await shot("05-outcome");
  if (shots) await prod.screenshot({ path: join(shots, "editor-cycle-06-production-outcome.png") });
  const stories = await prod.evaluate(() => window.__storiesSeen ?? []);
  check("game: the event made in the editor shows its window (a title only)", stories.some((s) => s.includes("Подкрепления высадились")));
  console.log(`outcome: ${outcome}; player phases ${phases}; windows: ${stories.length}`);
  await ctx.close();
} catch (e) {
  errors.push(`run: ${e instanceof Error ? e.stack : String(e)}`);
} finally {
  await browser?.close();
  rmSync(folder, { recursive: true, force: true });
  if (!readFileSync(indexFile).equals(indexBytes)) writeFileSync(indexFile, indexBytes);
  rmSync(work, { recursive: true, force: true });
}

const failed = Object.entries(checks).filter(([, ok]) => !ok);
for (const [name, ok] of Object.entries(checks)) console.log(`${ok ? "ok  " : "FAIL"} ${name}`);
const real = errors.filter((e) => !/favicon|\[vite\]/.test(e));
for (const e of real) console.log(`error: ${e}`);
console.log(`${Object.keys(checks).length - failed.length}/${Object.keys(checks).length} checks`);
process.exit(failed.length || real.length || !Object.keys(checks).length ? 1 : 0);
