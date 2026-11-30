// R-UI-01: main menu → editor → unsaved edits → play test → editor → discard.
// Changes go through the UI; session documents and the game dev hook are read
// only for assertions. Never saves files or loads/clears the campaign autosave.
// npm run e2e:editor — E2E_URL, CHROME, E2E_SHOTS (directory: editor-*.png).
import puppeteer from "puppeteer-core";
import { mkdirSync, readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";

const BASE = process.env.E2E_URL ?? "http://localhost:5173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const directory = fileURLToPath(new URL("../../data/scenarios/golan67/", import.meta.url));
const files = () => Object.fromEntries(readdirSync(directory).filter((f) => f.endsWith(".json")).sort().map((f) => [f, readFileSync(join(directory, f)).toString("base64")]));
const beforeFiles = files();
const scenario = JSON.parse(readFileSync(join(directory, "scenario.json"), "utf8"));
const map = JSON.parse(readFileSync(join(directory, "map.json"), "utf8"));
const original = scenario.units.find((u) => !u.when && ["tank", "infantry", "mech"].includes(u.class));
const occupied = new Set(scenario.units.map((u) => u.hex.join(",")));
const candidates = [];
for (let r = 0; r < map.height; r++) for (let c = 0; c < map.width; c++) {
  if (!occupied.has(`${c},${r}`) && !["water", "mountains"].includes(map.legend[map.terrain[r][c]].terrain)) candidates.push([c, r]);
}
candidates.sort((a, b) => Math.hypot(a[0] - original.hex[0], a[1] - original.hex[1]) - Math.hypot(b[0] - original.hex[0], b[1] - original.hex[1]));
const [destination, duplicateAt, newAt] = candidates;
if (!newAt) throw new Error("golan67 needs three empty, passable hexes");
const checks = {};
const errors = [];
const saveRequests = [];
const sentinel = JSON.stringify({ editorE2E: "campaign autosave must remain byte-for-byte unchanged" });
let browser;
let page;
const check = (name, ok) => { checks[name] = !!ok; };
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

try {
  if (shots) mkdirSync(shots, { recursive: true });
  browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  page = await browser.newPage();
  page.setDefaultTimeout(15000);
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error") errors.push(`${m.text()} ${m.location()?.url ?? ""}`); });
  // Even a regression that accidentally calls save cannot write the repository.
  await page.setRequestInterception(true);
  page.on("request", (r) => {
    if (new URL(r.url()).pathname === "/__editor/save") {
      saveRequests.push(r.url());
      void r.respond({ status: 409, body: "editor e2e forbids saving scenario files" });
    } else void r.continue();
  });
  await page.evaluateOnNewDocument((value) => {
    if (!sessionStorage.getItem("editor-e2e-seeded")) {
      localStorage.setItem("cl.save.golan67", value);
      sessionStorage.setItem("editor-e2e-seeded", "1");
    }
  }, sentinel);
  await page.setViewport({ width: 1600, height: 1000 });
  const visible = (s) => page.evaluate((s) => {
    const e = document.querySelector(s);
    return !!e && e.getClientRects().length > 0 && getComputedStyle(e).visibility !== "hidden";
  }, s);
  const text = (s) => page.evaluate((s) => document.querySelector(s)?.textContent ?? "", s);
  const docs = () => page.evaluate(() => JSON.parse(sessionStorage.getItem("cl.editor.golan67") ?? "null"));
  const unitAt = (d, at) => d.scn.units.find((u) => same(u.hex, at));
  const ready = async () => {
    await page.waitForSelector("#ed-tool", { visible: true, timeout: 60000 });
    await page.waitForFunction(() => !!window.__cl?.screenOf);
    await settled();
  };
  // Editor refreshes rebuild the Pixi scene asynchronously; wait for its persisted
  // documents for each mutation, and render frames before pixel/UI assertions.
  const settled = () => page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const waitDocs = (predicate, ...args) => page.waitForFunction(predicate, {}, ...args);
  const selectedAt = async (at) => (await visible("#ed-props")) && (await text("#ed-props .ep-head")).includes(`[${at[0]}, ${at[1]}]`);
  const screen = async (at) => {
    await page.evaluate(([c, r]) => window.__cl.show(c, r), at);
    await settled();
    return page.evaluate(([c, r]) => window.__cl.screenOf(c, r), at);
  };
  const tap = async (at) => {
    const p = await screen(at);
    const hit = await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, p);
    if (hit !== "CANVAS") throw new Error(`hex ${at} covered by ${hit}`);
    await page.mouse.click(p.x, p.y);
    await settled();
  };
  const shot = async (name) => { if (shots) await page.screenshot({ path: join(shots, `editor-${name}.png`) }); };
  const keyboardUndo = async (redo = false) => {
    // Toolbar selects keep keyboard focus; shortcuts belong to the map.
    await page.evaluate(() => document.activeElement?.blur());
    await page.keyboard.down("Control");
    if (redo) await page.keyboard.down("Shift");
    await page.keyboard.press("KeyZ");
    if (redo) await page.keyboard.up("Shift");
    await page.keyboard.up("Control");
  };
  const tool = async (name, expected) => {
    await page.select("#ed-tool", name);
    const actual = await page.evaluate(() => ["ed-terrain", "ed-pass", "ed-owner", "ed-side", "ed-class", "ed-hq"].filter((id) => document.getElementById(id)?.getClientRects().length));
    check(`toolbar ${name}: only current fields`, same(actual.sort(), [...expected].sort()));
  };

  const menuURL = new URL(BASE);
  menuURL.search = "menu=1";
  await page.goto(menuURL.href, { waitUntil: "networkidle0", timeout: 60000 });
  await page.waitForSelector("#mm-editor", { visible: true });
  check("menu: Редактор карт", (await text("#mm-editor")).includes("Редактор карт"));
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 60000 }), page.click("#mm-editor")]);
  await ready();
  check("menu opens golan67 editor", new URL(page.url()).searchParams.get("mode") === "edit" && await page.$eval("#ed-tool", (e) => e.value === "select"));
  check("clean: no unsaved marker or session", !(await visible("#ed-dirty")) && (await docs()) === null);
  await tool("terrain", ["ed-terrain", "ed-pass"]);
  await tool("control", ["ed-owner"]);
  await tool("edge", []);
  await tool("erase", []);
  await tool("unit", ["ed-side", "ed-class"]);
  await page.select("#ed-class", "hq");
  check("toolbar: HQ rating only for HQ", await visible("#ed-hq"));
  await page.select("#ed-class", "infantry");
  await tool("select", []);

  const p = await screen(original.hex);
  const clip = { x: Math.floor(p.x - 25), y: Math.floor(p.y - 25), width: 50, height: 50 };
  const unselectedPixels = await page.screenshot({ clip });
  await tap(original.hex);
  const selectedPixels = await page.screenshot({ clip });
  check("select: properties and rendered highlight", await selectedAt(original.hex) && !Buffer.from(unselectedPixels).equals(Buffer.from(selectedPixels)));
  await shot("01-selected");
  await page.click("#ep-strength", { clickCount: 3 });
  await page.keyboard.type("7");
  await page.keyboard.press("Tab");
  await waitDocs((at) => JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.scn.units.some((u) => u.hex[0] === at[0] && u.hex[1] === at[1] && u.strength === 7), original.hex);
  check("strength: 7 in documents", unitAt(await docs(), original.hex)?.strength === 7);
  check("dirty: ● next to Save", await visible("#ed-save #ed-dirty") && (await text("#ed-save")).includes("●"));

  await tap(destination);
  await waitDocs((at) => JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.scn.units.some((u) => u.hex[0] === at[0] && u.hex[1] === at[1] && u.strength === 7), destination);
  check("move: empty hex and selection", await selectedAt(destination) && !unitAt(await docs(), original.hex));
  await keyboardUndo();
  await waitDocs((at) => JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.scn.units.some((u) => u.hex[0] === at[0] && u.hex[1] === at[1]), original.hex);
  check("Ctrl+Z: position restored, strength 7 kept", await selectedAt(original.hex) && unitAt(await docs(), original.hex)?.strength === 7 && !unitAt(await docs(), destination));
  await keyboardUndo(true);
  await waitDocs((at) => JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.scn.units.some((u) => u.hex[0] === at[0] && u.hex[1] === at[1]), destination);
  check("Ctrl+Shift+Z: moved again", await selectedAt(destination) && !unitAt(await docs(), original.hex));

  const movedDocs = await docs();
  await page.click("#ep-dup");
  await tap(duplicateAt);
  await waitDocs((n) => JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.scn.units.length === n, scenario.units.length + 1);
  const copy = unitAt(await docs(), duplicateAt);
  check("duplicate: selected copy with all fields", await selectedAt(duplicateAt) && same(copy, { ...unitAt(movedDocs, destination), hex: duplicateAt }));
  await page.click("#ep-del");
  await waitDocs((n) => JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.scn.units.length === n, scenario.units.length);
  check("delete: copy removed, original kept", same(await docs(), movedDocs) && !(await visible("#ed-props")));

  await tool("unit", ["ed-side", "ed-class"]);
  await page.select("#ed-side", "1");
  await tap(newAt);
  await waitDocs((n) => JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.scn.units.length === n, scenario.units.length + 1);
  const added = unitAt(await docs(), newAt);
  const ownNation = scenario.units.find((u) => u.side === 1 && u.nation)?.nation;
  check("new unit: selected, side's nation", await selectedAt(newAt) && added?.class === "infantry" && added?.side === 1 && added?.nation === ownNation);
  await page.click("#ep-del");
  await waitDocs((n) => JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.scn.units.length === n, scenario.units.length);

  const beforePainting = await docs();
  await tool("terrain", ["ed-terrain", "ed-pass"]);
  const oldTerrain = beforePainting.map.legend[beforePainting.map.terrain[newAt[1]][newAt[0]]].terrain;
  const paint = oldTerrain === "plain" ? "hills" : "plain";
  await page.select("#ed-terrain", paint);
  await tap(newAt);
  await waitDocs((at, terrain) => { const d = JSON.parse(sessionStorage.getItem("cl.editor.golan67")); return d?.map.legend[d.map.terrain[at[1]][at[0]]].terrain === terrain; }, newAt, paint);
  check("terrain: document changed", !same((await docs()).map, beforePainting.map));
  await keyboardUndo();
  await waitDocs((m) => JSON.stringify(JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.map) === JSON.stringify(m), beforePainting.map);
  check("terrain: undo restores documents", same(await docs(), beforePainting));

  await tool("edge", []);
  // The vertical neighbour shares the bottom side; 80% of centre-to-side
  // distance stays inside the first hex and selects that side unambiguously.
  const edgeHex = [newAt[0], newAt[1] < map.height - 1 ? newAt[1] + 1 : newAt[1] - 1];
  const a = await screen(newAt);
  const b = await page.evaluate(([c, r]) => window.__cl.screenOf(c, r), edgeHex);
  const edgePoint = { x: a.x + (b.x - a.x) * 0.4, y: a.y + (b.y - a.y) * 0.4 };
  if (await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, edgePoint) !== "CANVAS") throw new Error("hex side covered by UI");
  await page.mouse.click(edgePoint.x, edgePoint.y);
  await waitDocs((m) => JSON.stringify(JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.map) !== JSON.stringify(m), beforePainting.map);
  const paintedMap = (await docs()).map;
  const onEdge = (lines) => (lines ?? []).some((l) => l.some((h, i) => i + 1 < l.length && ((same(h, newAt) && same(l[i + 1], edgeHex)) || (same(h, edgeHex) && same(l[i + 1], newAt)))));
  check("hex side: chosen edge changed", ["roads", "tracks", "canals", "bridges", "destroyed_bridges"].some((k) => onEdge(paintedMap[k]) !== onEdge(beforePainting.map[k])));
  await keyboardUndo();
  await waitDocs((m) => JSON.stringify(JSON.parse(sessionStorage.getItem("cl.editor.golan67"))?.map) === JSON.stringify(m), beforePainting.map);
  check("hex side: undo restores documents", same(await docs(), beforePainting));
  await shot("02-edited");

  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 60000 }), page.click("#ed-playtest")]);
  await page.waitForSelector("#playtest-bar", { visible: true, timeout: 60000 });
  await page.waitForFunction(() => !!window.__cl?.game);
  const state = await page.evaluate(() => JSON.parse(window.__cl.game.state()));
  const moved = state.units.find((u) => u.col === destination[0] && u.row === destination[1]);
  check("play test: banner and edited unit at strength 7", new URL(page.url()).searchParams.get("playtest") === "1" && moved?.strength === 7 && moved?.side === original.side && !state.units.some((u) => u.col === original.hex[0] && u.row === original.hex[1]));
  check("play test: campaign save untouched", await page.evaluate((v) => localStorage.getItem("cl.save.golan67") === v, sentinel));
  // The new game's war-aims report covers the return button until dismissed.
  if (await visible("#aims")) {
    await page.click("#aims");
    await page.waitForSelector("#aims", { hidden: true });
  }
  await shot("03-playtest");
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 60000 }), page.click("#playtest-back")]);
  await ready();
  check("return: all edits preserved, dirty marker", same(await docs(), beforePainting) && await visible("#ed-dirty"));
  await tap(destination);
  check("return: moved unit selected at strength 7", await selectedAt(destination) && await page.$eval("#ep-strength", (e) => e.value === "7"));
  await page.keyboard.press("Escape");
  check("Esc: deselect first", !(await visible("#ed-props")) && !(await visible("#ed-leave-cancel")));
  await page.keyboard.press("Escape");
  await page.waitForSelector("#ed-leave-cancel", { visible: true });
  check("exit: save/discard/cancel dialog", (await text("#ed-leave-save")).includes("Сохранить и выйти") && (await text("#ed-leave-discard")).includes("Выйти без сохранения") && (await text("#ed-leave-cancel")).includes("Отмена"));
  await shot("04-leave");
  await page.click("#ed-leave-cancel");
  check("cancel: editor and edits kept", !(await visible("#ed-leave-cancel")) && await visible("#ed-tool") && same(await docs(), beforePainting));
  await page.keyboard.press("Escape");
  await page.waitForSelector("#ed-leave-discard", { visible: true });
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 60000 }), page.click("#ed-leave-discard")]);
  await page.waitForSelector("#mm-editor", { visible: true });
  check("discard: main menu, session cleared", new URL(page.url()).searchParams.get("menu") === "1" && (await docs()) === null);
  check("discard: campaign save untouched", await page.evaluate((v) => localStorage.getItem("cl.save.golan67") === v, sentinel));
  await shot("05-menu");
} catch (e) {
  errors.push(String(e.stack ?? e));
  if (shots && page && !page.isClosed()) await page.screenshot({ path: join(shots, "editor-failure.png") }).catch(() => {});
} finally {
  if (browser) await browser.close();
  check("files: all golan67 JSON unchanged", same(files(), beforeFiles));
  check("files: no save requests", saveRequests.length === 0);
  check("page: no errors", errors.length === 0);
  console.log(JSON.stringify({ checks, errors, saveRequests }, null, 2));
  if (errors.length || Object.values(checks).some((ok) => !ok)) process.exitCode = 1;
}
// Failed navigation can leave Puppeteer's protocol timers pending even after
// Chrome closes; return the result immediately once cleanup and output finish.
await new Promise((resolve) => process.stdout.write("", resolve));
process.exit(process.exitCode ?? 0);
