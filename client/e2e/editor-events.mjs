// Stage 6, step 5 «События и подкрепления» (dev server).
// (1) Acceptance: Golan-67 events open in the builder; an edit saved and its
//     reversal saved give the file's bytes back (the file is put back at the end).
// (2) The same on a copy of Sinai-67 (`/__editor/new`; the scenario's own folder
//     is not written) — its decisions tab opens too. The copy is removed at the end.
// (3) Golan-67, unsaved: the unit tool with an arrival turn places a
//     reinforcement into a new event of that turn; the card's arrival turn
//     changes the event's turn; undo; delete removes the editor-made event.
// (4) Builder: a new event, trigger «any of» with a hex picked on the map,
//     an important window with its preview; a decision whose window closes
//     before it opens is reported by the core at the decision, then fixed.
// (5) Acceptance: a new event «turn 3 → reinforcement» (the unit put on the
//     map from the effect) fires in «Проверить в игре (ход 3)»: the game opens
//     one phase before turn 3, «Конец фазы» brings the unit.
//
//   npm run dev                                       # in another terminal
//   npm run e2e:editor-events — E2E_URL, CHROME, E2E_SHOTS (directory)
import puppeteer from "puppeteer-core";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const BASE = process.env.E2E_URL ?? "http://localhost:5173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const repo = fileURLToPath(new URL("../../", import.meta.url));
const ID = `e2e_events_${process.pid}`;
const folder = join(repo, "data/scenarios", ID);
const golanEvents = join(repo, "data/scenarios/golan67/events.json");
const golanBytes = readFileSync(golanEvents);
const checks = {};
const errors = [];
const check = (name, ok) => { checks[name] = !!ok; };
const P = (path) => `[data-ep='${JSON.stringify(path)}']`;

let browser;
try {
  if (shots) mkdirSync(shots, { recursive: true });
  if (existsSync(folder)) throw new Error(`${folder} exists`);
  browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
  const page = await browser.newPage();
  page.setDefaultTimeout(90000);
  page.setDefaultNavigationTimeout(180000);
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error") errors.push(`${m.text()} ${m.location()?.url ?? ""}`); });
  await page.setViewport({ width: 1600, height: 1000 });
  const url = (params) => { const u = new URL(BASE); u.search = new URLSearchParams(params).toString(); return u.href; };
  const settled = () => page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const ready = async () => {
    await page.waitForSelector("#ed-tool", { visible: true, timeout: 180000 });
    await page.waitForFunction(() => !!window.__cl?.screenOf);
    await settled();
  };
  const open = async (id) => {
    await page.goto(url({ mode: "edit", scenario: id }), { waitUntil: "networkidle0", timeout: 180000 });
    await ready();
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
  /** Waits for the editor's session copy of events.json to satisfy `body` (over `ev`). */
  const waitEv = (id, body) => page.waitForFunction(new Function("id", `const d = JSON.parse(sessionStorage.getItem("cl.editor." + id) ?? "null"); const ev = d && d.events; return !!ev && (${body});`), {}, id);
  const session = (id) => page.evaluate((s) => JSON.parse(sessionStorage.getItem(`cl.editor.${s}`) ?? "null"), id);
  const tap = async (at) => {
    await page.evaluate(([c, r]) => window.__cl.show(c, r), at);
    await settled();
    const p = await page.evaluate(([c, r]) => window.__cl.screenOf(c, r), at);
    const hit = await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, p);
    if (hit !== "CANVAS") throw new Error(`hex ${at} covered by ${hit}`);
    await page.mouse.click(p.x, p.y);
    await settled();
  };
  const save = async () => {
    await page.click("#ed-save");
    await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === true);
  };
  const shot = async (name) => { if (shots) await page.screenshot({ path: join(shots, `editor-events-${name}.png`) }); };
  const openTab = async (tab) => {
    if (!(await page.$("#es-tab-events"))) await page.click("#ed-scn-open");
    await page.click(`#es-tab-${tab}`);
    await page.waitForSelector(`#es-tab-${tab}.on`);
    await page.waitForSelector(`#evb-${tab}`);
  };
  const openRecord = async (list, i) => {
    await page.click(`#evb-${list} li[data-ei="${i}"] .evb-pick`);
    await page.waitForSelector(`#evb-${list} li[data-ei="${i}"].on`);
    await page.waitForSelector("#evb-record", { visible: true });
  };
  /** Opens every record of a tab in the builder; true when each shows its id. */
  const openAll = async (list, records) => {
    let ok = true;
    for (let i = 0; i < records.length; i++) {
      await openRecord(list, i);
      ok &&= (await page.$eval(P([list, i, "id"]), (e) => e.value)) === records[i].id;
    }
    return ok;
  };
  const issueKinds = () => page.evaluate(() => [...document.querySelectorAll("#panel li")].map((li) => li.textContent ?? ""));

  // (1) Golan-67: open all, edit + save, revert + save = the file's bytes.
  const golan = JSON.parse(golanBytes.toString("utf8"));
  await open("golan67");
  await openTab("events");
  check("golan67: the list in file order", JSON.stringify(await page.$$eval("#evb-events li b", (b) => b.map((x) => x.textContent))) === JSON.stringify(golan.events.map((e) => e.id)));
  check("golan67: every event opens in the builder", await openAll("events", golan.events));
  await openRecord("events", 0);
  check("golan67: trigger turn 3 in its input", (await page.$eval(P(["events", 0, "trigger", "turn"]), (e) => e.value)) === "3");
  await setInput(P(["events", 0, "trigger", "turn"]), "4");
  await waitEv("golan67", "ev.events[0].trigger.turn === 4");
  await save();
  const edited = readFileSync(golanEvents, "utf8");
  check("golan67: the edit is saved as by hand", edited === golanBytes.toString("utf8").replace('"trigger": { "kind": "turn", "turn": 3 },\n      "effects": [\n        { "kind": "reinforcements"', '"trigger": { "kind": "turn", "turn": 4 },\n      "effects": [\n        { "kind": "reinforcements"'));
  await setInput(P(["events", 0, "trigger", "turn"]), "3");
  await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === false);
  await save();
  check("golan67: edited and reverted — the same bytes", readFileSync(golanEvents).equals(golanBytes));
  writeFileSync(golanEvents, golanBytes);

  // (2) Sinai-67 through a copy.
  const made = await page.evaluate(async (body) => (await fetch("/__editor/new", { method: "POST", body })).status, JSON.stringify({ id: ID, name: { ru: "Проверка событий", en: "Events check" }, from: { kind: "copy", scenario: "sinai67" } }));
  check("sinai67: a copy made", made === 200 && existsSync(join(folder, "events.json")));
  const copyFile = join(folder, "events.json");
  const copyBytes = readFileSync(copyFile);
  const sinai = JSON.parse(copyBytes.toString("utf8"));
  await open(ID);
  await openTab("events");
  check("sinai67: every event opens in the builder", await openAll("events", sinai.events));
  await openRecord("events", 0);
  check("sinai67: nested any_of / all_of shown", (await page.$$(`[data-ek='${JSON.stringify(["events", 0, "trigger", "of", 1, "of", 1])}']`)).length === 1);
  await setInput(P(["events", 0, "effects", 0, "change"]), "-12");
  await waitEv(ID, "ev.events[0].effects[0].change === -12");
  await save();
  check("sinai67: the edit is saved", !readFileSync(copyFile).equals(copyBytes));
  await setInput(P(["events", 0, "effects", 0, "change"]), "-10");
  await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === false);
  await save();
  check("sinai67: edited and reverted — the same bytes", readFileSync(copyFile).equals(copyBytes));
  await openTab("decisions");
  check("sinai67: the decisions tab opens", (await page.$$("#evb-decisions li")).length === (sinai.decisions ?? []).length);
  rmSync(folder, { recursive: true, force: true });

  // (3) Golan-67, unsaved: reinforcements with an arrival turn.
  await open("golan67");
  const scn = JSON.parse(readFileSync(join(repo, "data/scenarios/golan67/scenario.json"), "utf8"));
  const map = JSON.parse(readFileSync(join(repo, "data/scenarios/golan67/map.json"), "utf8"));
  const own0 = Object.entries(map.control_legend).filter(([, s]) => s === 0).map(([c]) => c);
  const taken = new Set([...scn.units, ...golan.events.flatMap((e) => e.effects.flatMap((f) => f.units ?? []))].map((u) => `${u.hex[0]},${u.hex[1]}`));
  const free = [];
  for (let r = 4; r < map.height - 3; r++) {
    for (let c = 1; c < 5; c++) {
      const t = map.legend[map.terrain[r][c]];
      if (!["water", "mountains", "high_mountains", "marsh"].includes(t.terrain) && own0.includes(map.control[r][c]) && !taken.has(`${c},${r}`)) free.push([c, r]);
    }
  }
  check("fixture: free own hexes of side 0", free.length >= 3);
  const [hA, hB, hC] = [free[0], free[Math.floor(free.length / 2)], free[free.length - 1]];
  await page.select("#ed-tool", "unit");
  await page.waitForSelector("#ed-arrive", { visible: true });
  await page.select("#ed-class", "tank");
  await setInput("#ed-arrive", "2");
  await tap(hA);
  await waitEv("golan67", `ev.events.length === 5 && ev.events[4].id === "reinf_isr_t2" && ev.events[4].trigger.turn === 2 && ev.events[4].effects[0].units[0].class === "tank"`);
  check("arrival turn: a new event of turn 2 with the unit", true);
  await page.waitForSelector("#ep-arrival", { visible: true });
  check("arrival turn: the card shows turn 2", (await page.$eval("#ep-arrival", (e) => e.value)) === "2");
  const hover = await page.evaluate(async ([c, r]) => {
    const p = window.__cl.screenOf(c, r);
    document.querySelector("canvas").dispatchEvent(new PointerEvent("pointermove", { clientX: p.x, clientY: p.y, bubbles: true }));
    await new Promise((res) => setTimeout(res, 50));
    return document.getElementById("ed-hover")?.textContent ?? "";
  }, hA);
  check("arrival turn: the cursor line names the reinforcement", hover.includes("reinf_isr_t2"));
  await setInput("#ep-arrival", "4");
  await waitEv("golan67", `ev.events.length === 5 && ev.events[4].trigger.turn === 4`);
  check("arrival turn: the only unit — the event's turn changes", true);
  await shot("01-reinforcement");
  await page.keyboard.down("Control");
  await page.keyboard.press("z");
  await page.keyboard.up("Control");
  await waitEv("golan67", `ev.events[4].trigger.turn === 2`);
  check("arrival turn: undo", true);
  await setInput("#ed-arrive", "3");
  await tap(hB);
  await waitEv("golan67", `ev.events[0].effects[0].units.length === 3`);
  check("arrival turn 3: joins Golan-67 «isr_reserves»", true);
  await page.keyboard.press("Delete");
  await waitEv("golan67", `ev.events[0].effects[0].units.length === 2`);
  await setInput("#ed-arrive", "");
  await page.select("#ed-tool", "select");
  await tap(hA);
  await page.waitForSelector("#ep-arrival", { visible: true });
  await page.keyboard.press("Delete");
  // Back to the file's documents: the editor drops its session copy.
  await page.waitForFunction(() => { const d = JSON.parse(sessionStorage.getItem("cl.editor.golan67") ?? "null"); return !d || d.events.events.length === 4; });
  check("delete: the last unit takes the editor-made event", JSON.stringify((await session("golan67"))?.events ?? golan) === JSON.stringify(golan));

  // (4) Builder: new event, any_of with a picked hex, window and preview; a decision's turns.
  await openTab("events");
  await page.click(`[data-ea="rec-add"]`);
  await waitEv("golan67", `ev.events.length === 5 && ev.events[4].id === "event"`);
  await page.waitForSelector(P(["events", 4, "trigger", "turn"]), { visible: true });
  await page.select(`[data-ek='${JSON.stringify(["events", 4, "trigger"])}']`, "any_of");
  await waitEv("golan67", `ev.events[4].trigger.kind === "any_of" && ev.events[4].trigger.of.length === 1`);
  await page.click(`[data-ea="add-of"][data-ep='${JSON.stringify(["events", 4, "trigger", "of"])}']`);
  await waitEv("golan67", `ev.events[4].trigger.of.length === 2`);
  await page.select(`[data-ek='${JSON.stringify(["events", 4, "trigger", "of", 1])}']`, "hex_control");
  await waitEv("golan67", `ev.events[4].trigger.of[1].kind === "hex_control"`);
  await page.click(`[data-ea="pick"][data-ep='${JSON.stringify(["events", 4, "trigger", "of", 1, "hex"])}']`);
  await tap(hC);
  await waitEv("golan67", `ev.events[4].trigger.of[1].hex[0] === ${hC[0]} && ev.events[4].trigger.of[1].hex[1] === ${hC[1]}`);
  check("builder: any_of with a hex picked on the map", true);
  await page.select(`[data-ek='${JSON.stringify(["events", 4, "trigger", "of", 1])}']`, "all_of");
  await waitEv("golan67", `ev.events[4].trigger.of[1].kind === "all_of" && ev.events[4].trigger.of[1].of[0].kind === "hex_control"`);
  await page.click(`[data-ea="del"][data-ep='${JSON.stringify(["events", 4, "trigger", "of", 1, "of", 0])}']`);
  await waitEv("golan67", `ev.events[4].trigger.of[1].of.length === 0`);
  await page.waitForFunction(() => document.querySelector(".evb-issues")?.textContent?.length > 0);
  check("builder: an empty «all of» is the core's issue at the event", (await issueKinds()).some((t) => t.includes("«все из»") || t.includes("event_empty_group")));
  await page.click(`[data-ea="del"][data-ep='${JSON.stringify(["events", 4, "trigger", "of", 1])}']`);
  await waitEv("golan67", `ev.events[4].trigger.of.length === 1`);
  await setInput(P(["events", 4, "important"]), true);
  await setInput(P(["events", 4, "window", "title"]), "event.golan67.isr_reserves.title");
  await waitEv("golan67", `ev.events[4].important === true && ev.events[4].window.title === "event.golan67.isr_reserves.title" && Object.keys(ev.events[4]).join() === "id,important,window,trigger,effects"`);
  check("window: important and title, keys in the file order", true);
  await page.click(`[data-ea="preview"]`);
  await page.waitForSelector("#story .story-ok", { visible: true });
  const story = await page.$eval("#story .story-title", (e) => e.textContent ?? "");
  check("window: the preview shows the title's text", story.length > 0 && !story.startsWith("event."));
  await shot("02-preview");
  await page.click("#story .story-ok");
  await page.click(`[data-ea="rec-del"][data-ep='${JSON.stringify(["events", 4])}']`);
  await page.waitForFunction(() => { const d = JSON.parse(sessionStorage.getItem("cl.editor.golan67") ?? "null"); return !d || d.events.events.length === 4; });
  await openTab("decisions");
  await page.click(`[data-ea="rec-add"]`);
  await waitEv("golan67", `Array.isArray(ev.decisions) && ev.decisions.length === 1`);
  await setInput(P(["decisions", 0, "from_turn"]), "3");
  await setInput(P(["decisions", 0, "until_turn"]), "2");
  await waitEv("golan67", `ev.decisions[0].until_turn === 2`);
  await page.waitForFunction(() => (document.querySelector(".evb-issues")?.textContent ?? "").length > 0);
  check("decision: until before from — the core's issue at the decision", (await issueKinds()).some((t) => t.includes("decision_turns") || t.includes("Окно решения")));
  await setInput(P(["decisions", 0, "until_turn"]), "4");
  await page.waitForFunction(() => !document.querySelector(".evb-issues"));
  check("decision: fixed, no issue", true);
  await page.click(`[data-ea="rec-del"][data-ep='${JSON.stringify(["decisions", 0])}']`);
  await waitEv("golan67", `ev.decisions.length === 0`);

  // (5) Acceptance: a new event «turn 3 → reinforcement» fires in the play test.
  await openTab("events");
  await page.click(`[data-ea="rec-add"]`);
  await waitEv("golan67", `ev.events.length === 5`);
  await page.waitForSelector(P(["events", 4, "trigger", "turn"]), { visible: true });
  await setInput(P(["events", 4, "id"]), "e2e_reserves");
  await waitEv("golan67", `ev.events[4].id === "e2e_reserves"`);
  await setInput(P(["events", 4, "trigger", "turn"]), "3");
  await page.click(`[data-ea="add-effect"]`);
  await waitEv("golan67", `ev.events[4].effects.length === 1`);
  await page.select(`[data-ek='${JSON.stringify(["events", 4, "effects", 0])}']`, "reinforcements");
  await waitEv("golan67", `ev.events[4].effects[0].kind === "reinforcements"`);
  await page.click(`[data-ea="add-unit"]`);
  await tap(hB);
  await waitEv("golan67", `ev.events[4].effects[0].units.length === 1 && ev.events[4].effects[0].units[0].hex[0] === ${hB[0]} && ev.events[4].effects[0].units[0].hex[1] === ${hB[1]}`);
  const placed = (await session("golan67")).events.events[4].effects[0].units[0];
  check("new event: turn 3 → a tank on the map", placed.class === "tank" && placed.side === 0);
  check("new event: the core finds no issue", (await page.$eval("#panel", (e) => e.textContent ?? "")).length > 0 && !(await page.$("#panel .bad")));
  await shot("03-new-event");
  const testButton = await page.$eval(`[data-ea="playtest"]`, (e) => e.textContent ?? "");
  check("new event: «Проверить в игре (ход 3)»", testButton.includes("3"));
  await Promise.all([page.waitForNavigation({ waitUntil: "networkidle0", timeout: 180000 }), page.click(`[data-ea="playtest"]`)]);
  await page.waitForSelector("#playtest-bar", { visible: true, timeout: 180000 });
  await page.waitForFunction(() => !!window.__cl?.game);
  if (await page.$("#aims")) {
    await page.click("#aims");
    await page.waitForFunction(() => !document.getElementById("aims"));
  }
  const at = await page.evaluate(() => JSON.parse(window.__cl.game.state()));
  check("play test: opens one phase before turn 3 (turn 2, second side)", at.turn === 2 && at.active_side === 1);
  check("play test: no unit at the hex yet", !at.units.some((u) => u.col === hB[0] && u.row === hB[1]));
  await page.click("#end-phase");
  await settled();
  await page.evaluate(() => { const b = document.getElementById("end-anyway"); if (b && b.offsetParent) b.click(); });
  await page.waitForFunction(() => JSON.parse(window.__cl.game.state()).turn === 3);
  const after = await page.evaluate(() => JSON.parse(window.__cl.game.state()));
  check("play test: the event fires — the tank arrives on turn 3", after.units.some((u) => u.col === hB[0] && u.row === hB[1] && u.side === 0 && u.class === "tank"));
  await shot("04-fired");
  check("golan67: files untouched", readFileSync(golanEvents).equals(golanBytes));
} catch (e) {
  errors.push(`error: ${e instanceof Error ? e.stack : String(e)}`);
} finally {
  await browser?.close();
  if (!readFileSync(golanEvents).equals(golanBytes)) writeFileSync(golanEvents, golanBytes);
  rmSync(folder, { recursive: true, force: true });
}

const bad = Object.entries(checks).filter(([, ok]) => !ok);
for (const [name, ok] of Object.entries(checks)) console.log(`${ok ? "ok  " : "FAIL"} ${name}`);
// The dev server's own noise (HMR, favicon) is not the editor's.
const real = errors.filter((e) => !/favicon|\[vite\]/.test(e));
for (const e of real) console.log(`ERR  ${e}`);
console.log(`${Object.keys(checks).length - bad.length}/${Object.keys(checks).length} checks`);
process.exit(bad.length || real.length ? 1 : 0);
