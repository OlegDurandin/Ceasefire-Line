// Stage 6, step 3 «Новый сценарий и свойства» (dev server): a new scenario
// from a mapgen map folder (a fixture copied from the Cyprus lesson's map:
// map.json, hillshade, tiles, LICENSE-DATA.md), two sides, one unit each,
// properties and sides edited in the forms, saved (scenario.json,
// events.json, briefing.json), «Проверить в игре», the package exported from
// the editor and installed in «Пользовательские» — the game runs.
// The scenario folder is made in data/scenarios/<id> and removed at the end.
//
//   npm run dev                                         # in another terminal
//   npm run e2e:editor-new — E2E_URL, CHROME, E2E_SHOTS (directory)
import puppeteer from "puppeteer-core";
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const BASE = process.env.E2E_URL ?? "http://localhost:5173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const repo = fileURLToPath(new URL("../../", import.meta.url));
const work = mkdtempSync(join(tmpdir(), "cl-e2e-new-"));
const ID = `e2e_new_${process.pid}`;
const folder = join(repo, "data/scenarios", ID);
const checks = {};
const errors = [];
const check = (name, ok) => { checks[name] = !!ok; };
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

// The map fixture: what `mapgen` + `mapgen bake` leave in a folder.
const source = join(repo, "data/scenarios/academy_01_cyprus74");
const mapDir = join(work, "map");
mkdirSync(mapDir);
for (const f of ["map.json", "hillshade.json", "hillshade.png", "tiles.json", "tiles", "LICENSE-DATA.md"]) cpSync(join(source, f), join(mapDir, f), { recursive: true });
const map = JSON.parse(readFileSync(join(mapDir, "map.json"), "utf8"));
const START = "1974-07-20";
// Two passable hexes far apart for the sides' units.
const land = [];
for (let r = 0; r < map.height; r++) for (let c = 0; c < map.width; c++) if (!["water", "sea", "mountains", "high_mountains"].includes(map.legend[map.terrain[r][c]].terrain)) land.push([c, r]);
const [at0, at1] = [land[0], land[land.length - 1]];
const downloads = join(work, "downloads");
mkdirSync(downloads);
const read = (f) => JSON.parse(readFileSync(join(folder, f), "utf8"));

let browser;
try {
  if (shots) mkdirSync(shots, { recursive: true });
  if (existsSync(folder)) throw new Error(`${folder} exists`);
  browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  const page = await browser.newPage();
  page.setDefaultTimeout(90000);
  page.setDefaultNavigationTimeout(180000);
  page.on("pageerror", (e) => errors.push(String(e)));
  // The 409 of the «same id again» check is expected.
  page.on("console", (m) => { if (m.type() === "error" && !m.text().includes("409")) errors.push(`${m.text()} ${m.location()?.url ?? ""}`); });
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
  const waitSession = (predicate, ...args) => page.waitForFunction(predicate, {}, ID, ...args);
  const tap = async (at) => {
    await page.evaluate(([c, r]) => window.__cl.show(c, r), at);
    await settled();
    const p = await page.evaluate(([c, r]) => window.__cl.screenOf(c, r), at);
    const hit = await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, p);
    if (hit !== "CANVAS") throw new Error(`hex ${at} covered by ${hit}`);
    await page.mouse.click(p.x, p.y);
    await settled();
  };
  /** Sets an input of the scenario panel and fires its change (colour pickers cannot be typed into). */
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
  const shot = async (name) => { if (shots) await page.screenshot({ path: join(shots, `editor-new-${name}.png`) }); };

  // «Новый сценарий» from the golan67 editor.
  await page.goto(url({ mode: "edit", scenario: "golan67" }), { waitUntil: "networkidle0", timeout: 180000 });
  await ready();
  await page.click("#ed-new");
  await page.waitForSelector("#en-form", { visible: true });
  // Designer 2026-12-17: «Копия» offers scenarios, not academy lessons.
  const copyOf = await page.$$eval("#en-copy-of option", (os) => os.map((o) => o.value));
  check("new: «Копия» lists scenarios but no academy lesson", copyOf.includes("work:golan67") && !copyOf.some((v) => v.includes("academy_")));
  await page.type("#en-id", "Bad-Id");
  await page.click("#en-create");
  check("new: a bad id and missing fields are refused in the dialog", (await page.$eval("#en-error", (e) => e.textContent)).includes("a–z"));
  await page.click("#en-id", { clickCount: 3 });
  await page.type("#en-id", ID);
  await page.type("#en-name-ru", "Проверка редактора");
  await page.type("#en-name-en", "Editor check");
  await page.type("#en-dir", mapDir);
  await setInput("#en-date", START);
  await page.select("#en-side0", "tur");
  await page.select("#en-side1", "cyp");
  await shot("01-dialog");
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 180000 }), page.click("#en-create")]);
  await ready();
  check("new: the editor opens the new scenario", new URL(page.url()).searchParams.get("scenario") === ID);
  const made = existsSync(folder) ? readdirSync(folder).sort() : [];
  check("new: the folder has the map's files, scenario, events, briefing and texts", same(made, ["LICENSE-DATA.md", "briefing.json", "events.json", "hillshade.json", "hillshade.png", "locale", "map.json", "scenario.json", "tiles", "tiles.json"]));
  check("new: the map folder's files byte for byte", ["map.json", "tiles.json", "hillshade.png"].every((f) => readFileSync(join(folder, f)).equals(readFileSync(join(mapDir, f)))));
  const fresh = read("scenario.json");
  check("new: two sides, no units, the date and the map's hex", same(fresh.sides.map((s) => s.key), ["tur", "cyp"]) && fresh.units.length === 0 && fresh.start_date === START && fresh.hex_km === map.geo.hex_km);
  check("new: the same id again is refused", (await page.evaluate(async (body) => (await fetch("/__editor/new", { method: "POST", body })).status, JSON.stringify({ id: ID, name: { ru: "x" }, from: { kind: "map", dir: mapDir }, startDate: START, sides: ["tur", "cyp"] }))) === 409);

  // «Свойства»: the last turn and the turn length.
  await page.click("#ed-scn-open");
  await page.waitForSelector('[data-path="last_turn"]', { visible: true });
  await setInput('[data-path="last_turn"]', "6");
  await waitSession((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.last_turn === 6);
  await setInput('[data-path="time.turn_hours"]', "24");
  await waitSession((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.time?.turn_hours === 24);
  check("properties: last turn 6, turn length 24 h", (await session()).scn.last_turn === 6 && (await session()).scn.time.turn_hours === 24);
  await setInput('[data-path="time.turn_hours"]', "");
  await waitSession((id) => !JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.time);
  check("properties: an emptied field goes back to the rules", !("time" in (await session()).scn));
  // Designer 2026-12-17: «Ревизия пакета» — scenario.json package_version, the manifest's revision.
  await setInput('[data-path="package_version"]', "3");
  await waitSession((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.package_version === 3);
  check("properties: package revision 3", (await session()).scn.package_version === 3);
  await setInput('[data-path="start_turn"]', "");
  check("properties: a required field cannot be emptied", (await session()).scn.start_turn === 1 && (await page.$eval("#ed-status", (e) => e.textContent)).length > 0);

  // «Стороны»: key, colour, flag, technology, morale, night combat.
  await page.click("#es-tab-sides");
  await page.waitForSelector('fieldset[data-side="1"]', { visible: true });
  await shot("02-sides");
  await setInput('fieldset[data-side="1"] [data-key]', "un");
  await waitSession((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.sides[1].key === "un");
  check("sides: a new key, its briefing role follows", same(Object.keys((await session()).briefing.roles), ["tur", "un"]));
  await setInput('fieldset[data-side="1"] [data-key]', "tur");
  check("sides: another side's key is refused", (await session()).scn.sides[1].key === "un");
  await setInput('fieldset[data-side="1"] [data-color]', "#336699");
  await waitSession((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.sides[1].color === "#336699");
  const flagBefore = await page.$eval('fieldset[data-side="0"] [data-preview]', (e) => e.innerHTML);
  await page.click('fieldset[data-side="0"] [data-stripe-add]');
  await waitSession((id) => { const f = JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.sides[0].flag; return Array.isArray(f) ? f.length >= 2 : (f?.stripes?.length ?? 0) >= 2; });
  await setInput('fieldset[data-side="0"] [data-stripe="1"][data-part="color"]', "#00aa00");
  await waitSession((id) => JSON.stringify(JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.sides[0].flag).includes("#00aa00"));
  check("sides: a stripe added and coloured, the preview redrawn", (await page.$eval('fieldset[data-side="0"] [data-preview]', (e) => e.innerHTML)) !== flagBefore);
  await page.select('fieldset[data-side="0"] [data-tech="armor"]', "2");
  await waitSession((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.sides[0].tech.armor === 2);
  await setInput('fieldset[data-side="1"] [data-num="national_morale_pct"]', "80");
  await waitSession((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.sides[1].national_morale_pct === 80);
  await setInput('fieldset[data-side="0"] [data-night="infantry"]', true);
  await waitSession((id) => (JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.sides[0].night_combat ?? []).includes("infantry"));
  check("sides: technology by branch, morale, night combat", (await session()).scn.sides[0].tech.armor === 2 && (await session()).scn.sides[1].national_morale_pct === 80);
  // Undo goes back over the forms too.
  await page.evaluate(() => document.activeElement?.blur());
  await page.click("#ed-undo");
  await waitSession((id) => !(JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.sides[0].night_combat ?? []).includes("infantry"));
  check("undo: the last form change taken back", !((await session()).scn.sides[0].night_combat ?? []).includes("infantry"));
  await page.click("#es-close");

  // One unit per side.
  await page.select("#ed-tool", "unit");
  // The core wants a headquarters per side: each side's one unit is its HQ.
  await page.select("#ed-class", "hq");
  await page.select("#ed-side", "0");
  await tap(at0);
  await waitSession((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.units.length === 1);
  await page.keyboard.press("Escape");
  await page.select("#ed-side", "1");
  await tap(at1);
  await waitSession((id) => JSON.parse(sessionStorage.getItem(`cl.editor.${id}`) ?? "null")?.scn.units.length === 2);
  const units = (await session()).scn.units;
  check("units: one per side (its HQ)", same(units.map((u) => u.side).sort(), [0, 1]) && units.every((u) => u.class === "hq"));
  check("toolbar: side names follow the new key", (await page.$$eval("#ed-side option", (os) => os.map((o) => o.textContent))).includes("Силы ООН"));
  await shot("03-units");

  // Save: scenario.json, and briefing.json (its roles changed); events.json as made.
  const eventsBefore = readFileSync(join(folder, "events.json"));
  await page.click("#ed-save");
  await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === true);
  const saved = read("scenario.json");
  check("save: scenario.json has the forms' fields and the units", saved.last_turn === 6 && saved.sides[1].key === "un" && saved.sides[1].color === "#336699" && saved.sides[0].tech.armor === 2 && saved.units.length === 2 && saved.package_version === 3);
  check("save: briefing.json roles follow the key", same(Object.keys(read("briefing.json").roles), ["tur", "un"]));
  check("save: events.json and map.json untouched (unchanged)", readFileSync(join(folder, "events.json")).equals(eventsBefore) && readFileSync(join(folder, "map.json")).equals(readFileSync(join(mapDir, "map.json"))));
  const issues = await page.$eval("#panel", (e) => e.innerText);
  check("validation: no problems", !issues.includes("Проблемы сценария"));

  // «Проверить в игре».
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 180000 }), page.click("#ed-playtest")]);
  await page.waitForSelector("#playtest-bar", { visible: true, timeout: 180000 });
  await page.waitForFunction(() => !!window.__cl?.game, { timeout: 180000 });
  const state = await page.evaluate(() => JSON.parse(window.__cl.game.state()));
  check("play test: the new scenario runs with both units", state.units.length === 2 && new URL(page.url()).searchParams.get("scenario") === ID);
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 180000 }), page.evaluate(() => document.getElementById("playtest-back").click())]);
  await ready();

  // Export the package from the editor.
  await page.click("#ed-pkg-export");
  const zip = join(downloads, `${ID}.zip`);
  // The package is written in WASM, then downloaded: wait for the status line, then the file.
  await page.waitForFunction(() => (document.getElementById("ed-status")?.textContent ?? "").length > 0, { timeout: 180000 });
  for (let i = 0; i < 300 && !existsSync(zip); i++) await new Promise((r) => setTimeout(r, 200));
  if (!existsSync(zip)) errors.push(`export: ${await page.$eval("#ed-status", (e) => e.textContent)}`);
  check("export: the package downloaded", existsSync(zip) && (await page.$eval("#ed-status", (e) => e.textContent)).includes(`${ID}.zip`));
  check("export: the manifest carries the package revision", existsSync(zip) && JSON.parse(execFileSync("unzip", ["-p", zip, "manifest.json"], { encoding: "utf8" })).package_version === 3);

  // Install it in «Пользовательские» and play.
  await page.goto(url({ menu: "1" }), { waitUntil: "networkidle0", timeout: 180000 });
  await page.evaluate(async () => {
    await new Promise((resolve) => { const r = indexedDB.deleteDatabase("ceasefire-line"); r.onsuccess = r.onerror = r.onblocked = () => resolve(); });
  });
  await page.reload({ waitUntil: "networkidle0" });
  await page.waitForSelector("#mm-user", { visible: true, timeout: 180000 });
  await page.click("#mm-user");
  await page.waitForSelector("#us-install", { visible: true });
  const [chooser] = await Promise.all([page.waitForFileChooser(), page.click("#us-install")]);
  await chooser.accept([zip]);
  await page.waitForFunction(() => !!document.querySelector("#us-note .us-msg.ok, #us-note .us-msg.error, #us-note .us-confirm"), { timeout: 180000 });
  const note = await page.$eval("#us-note", (e) => e.innerText);
  check("import: the package installs", (await page.$("#us-note .us-msg.ok")) !== null && note.includes("Проверка редактора"));
  if (!(await page.$("#us-note .us-msg.ok"))) errors.push(`install: ${note}`);
  await page.click("#us-hotseat");
  await page.waitForSelector("#op-ok", { visible: true });
  await page.click("#op-ok");
  await page.waitForFunction(() => document.getElementById("top")?.textContent?.includes("Ход"), { timeout: 180000 });
  await page.waitForFunction(() => !!window.__cl?.game, { timeout: 180000 });
  const game = await page.evaluate(() => JSON.parse(window.__cl.game.state()));
  check("import: the game runs — user scenario, two units", new URL(page.url()).searchParams.get("scenario") === `user:${ID}` && game.units.length === 2);
  await shot("04-game");
} catch (e) {
  errors.push(`run: ${e instanceof Error ? e.stack : String(e)}`);
} finally {
  await browser?.close();
  rmSync(folder, { recursive: true, force: true });
  rmSync(work, { recursive: true, force: true });
}

const failed = Object.entries(checks).filter(([, ok]) => !ok);
for (const [name, ok] of Object.entries(checks)) console.log(`${ok ? "ok  " : "FAIL"} ${name}`);
for (const e of errors) console.log(`error: ${e}`);
console.log(`${Object.keys(checks).length - failed.length}/${Object.keys(checks).length} checks`);
process.exit(failed.length || errors.length || !Object.keys(checks).length ? 1 : 0);
