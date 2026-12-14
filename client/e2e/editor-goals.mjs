// Stage 6, step 4 «Цели, победа, выходы» (dev server).
// (1) Acceptance: Golan-67 thresholds changed on the «Победа» tab and saved give
//     the same scenario.json bytes as the same change by hand (the file is put
//     back at the end).
// (2) A fixture — a copy of Golan-67 made by the dev server (`/__editor/new`) —
//     gets an objective, a city, a key hex, an exit and a neutral hex with the
//     «Цели» tool; numbers, sudden death, VP per step on the «Победа» tab; a
//     decisive threshold below the ordinary one is reported by the core and
//     undone; saved; the threshold hint runs `sim` v2–v2 through the dev
//     server and its thresholds are written. The fixture is removed at the end.
//
//   npm run dev                                         # in another terminal
//   npm run e2e:editor-goals — E2E_URL, CHROME, E2E_SHOTS (directory), E2E_HINT_RUNS (default 6)
import puppeteer from "puppeteer-core";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const BASE = process.env.E2E_URL ?? "http://localhost:5173/";
const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const shots = process.env.E2E_SHOTS;
const HINT_RUNS = Number(process.env.E2E_HINT_RUNS ?? 6);
const repo = fileURLToPath(new URL("../../", import.meta.url));
const ID = `e2e_goals_${process.pid}`;
const folder = join(repo, "data/scenarios", ID);
const golanFile = join(repo, "data/scenarios/golan67/scenario.json");
const golanBytes = readFileSync(golanFile);
const checks = {};
const errors = [];
const check = (name, ok) => { checks[name] = !!ok; };
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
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
  const session = (id) => page.evaluate((s) => JSON.parse(sessionStorage.getItem(`cl.editor.${s}`) ?? "null"), id);
  /** Sets an input of a panel and fires its change. */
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
  /** Waits for the editor's session copy of scenario.json to satisfy `pred` (a function source over `scn`). */
  const waitScn = (id, body) => page.waitForFunction(new Function("id", `const d = JSON.parse(sessionStorage.getItem("cl.editor." + id) ?? "null"); const scn = d && d.scn; return !!scn && (${body});`), {}, id);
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
  const shot = async (name) => { if (shots) await page.screenshot({ path: join(shots, `editor-goals-${name}.png`) }); };

  // (1) Golan-67: thresholds on the «Победа» tab = the same change by hand.
  await open("golan67");
  await page.click("#ed-scn-open");
  await page.click("#es-tab-victory");
  await page.waitForSelector('[data-vic="0:victory"]', { visible: true });
  check("golan67: the tab shows the file's thresholds", (await page.$eval('[data-vic="0:victory"]', (e) => e.value)) === "40" && (await page.$eval('[data-vic="1:decisive"]', (e) => e.value)) === "17");
  await setInput('[data-vic="0:victory"]', "45");
  await waitScn("golan67", "scn.victory[0].victory === 45");
  await setInput('[data-vic="1:decisive"]', "12");
  await waitScn("golan67", "scn.victory[1].decisive === 12");
  await shot("01-golan-victory");
  await save();
  const byHand = golanBytes.toString("utf8").replace('"decisive": 81,\n      "victory": 40', '"decisive": 81,\n      "victory": 45').replace('"decisive": 17,', '"decisive": 12,');
  check("golan67: the hand edit changes the file", byHand !== golanBytes.toString("utf8"));
  check("golan67: the editor's save = the same edit by hand, byte for byte", readFileSync(golanFile).equals(Buffer.from(byHand, "utf8")));
  writeFileSync(golanFile, golanBytes);

  // (2) The fixture: a copy of Golan-67.
  const made = await page.evaluate(async (body) => (await fetch("/__editor/new", { method: "POST", body })).status, JSON.stringify({ id: ID, name: { ru: "Проверка целей", en: "Objectives check" }, from: { kind: "copy", scenario: "golan67" } }));
  check("fixture: a copy of golan67 made", made === 200 && existsSync(join(folder, "scenario.json")));
  await open(ID);
  const base = read("scenario.json");
  const map = read("map.json");
  const taken = new Set([...base.cities, ...base.objectives, ...base.units].map((x) => `${x.hex[0]},${x.hex[1]}`));
  for (const z of base.neutral ?? []) for (const h of z.hexes) taken.add(`${h[0]},${h[1]}`);
  const passable = (c, r) => !["water", "sea", "mountains", "high_mountains", "lake"].includes(map.legend[map.terrain[r][c]].terrain);
  const free = [];
  for (let r = 3; r < map.height - 3; r++) for (let c = 3; c < map.width - 3; c++) if (passable(c, r) && !taken.has(`${c},${r}`)) free.push([c, r]);
  const pick = (k) => free[Math.floor(((k + 1) * free.length) / 7)];
  const [hObj, hCity, hKey, hExit, hNeutral] = [0, 1, 2, 3, 4].map(pick);

  // «Цели» tool.
  await page.select("#ed-tool", "goals");
  await page.waitForSelector("#ed-goal", { visible: true });
  check("tool: the goal kinds and the side, zone controls", same(await page.$$eval("#ed-goal option", (o) => o.map((x) => x.value)), ["objective", "city", "key_hex", "exit", "neutral", "border"]));
  await tap(hObj);
  await waitScn(ID, `scn.objectives.some((o) => o.hex[0] === ${hObj[0]} && o.hex[1] === ${hObj[1]} && o.vp === 10 && o.nm_value === 5)`);
  check("tool: an objective placed with 10 VP and NM 5", true);
  await page.select("#ed-goal", "city");
  await tap(hCity);
  await waitScn(ID, `scn.cities.length === ${base.cities.length + 1}`);
  await page.select("#ed-goal", "key_hex");
  await page.select("#ed-goal-side", "1");
  await tap(hKey);
  await waitScn(ID, `scn.key_hexes.length === 1 && scn.key_hexes[0].side === 1 && scn.key_hexes[0].nm_per_turn === 1`);
  check("tool: a key hex of the chosen side", true);
  await page.select("#ed-goal", "exit");
  await page.select("#ed-goal-side", "0");
  await tap(hExit);
  await waitScn(ID, `Array.isArray(scn.exits) && scn.exits.length === 1 && scn.exits[0].side === 0 && scn.exits[0].open === false`);
  const order = Object.keys((await session(ID)).scn);
  check("tool: the new exits list sits after the victory records", order.indexOf("exits") === order.indexOf("victory") + 1);
  await page.select("#ed-goal", "neutral");
  await setInput("#ed-goal-zone", "Bad Zone");
  await tap(hNeutral);
  await page.waitForFunction(() => (document.getElementById("ed-status")?.textContent ?? "").includes("a–z"));
  check("tool: a bad zone id is refused", !(await session(ID)).scn.neutral.some((z) => z.id === "Bad Zone"));
  await setInput("#ed-goal-zone", "lebanon");
  await tap(hNeutral);
  await waitScn(ID, `scn.neutral.find((z) => z.id === "lebanon").hexes.some((h) => h[0] === ${hNeutral[0]} && h[1] === ${hNeutral[1]})`);
  const ctl = (await session(ID)).map.control[hNeutral[1]][hNeutral[0]];
  check("tool: a neutral hex joins the zone and loses its owner", ctl === ".");
  await page.select("#ed-goal", "border");
  await tap(hCity);
  await page.waitForFunction(() => (document.getElementById("ed-status")?.textContent ?? "").includes("nations"));
  check("tool: a closed border needs a map nation (none on this map)", !(await session(ID)).scn.closed_borders);
  // A second click removes: the city again.
  await page.select("#ed-goal", "city");
  await tap(hCity);
  await waitScn(ID, `scn.cities.length === ${base.cities.length}`);
  await tap(hCity);
  await waitScn(ID, `scn.cities.length === ${base.cities.length + 1}`);
  check("tool: a second click removes the marker, a third puts it back", true);
  await shot("02-markers");

  // «Победа» tab.
  await page.click("#ed-scn-open");
  await page.click("#es-tab-victory");
  await page.waitForSelector('[data-vic="0:victory"]', { visible: true });
  const objIndex = (await session(ID)).scn.objectives.length - 1;
  await setInput(`[data-rec="objectives:${objIndex}:vp"]`, "25");
  await waitScn(ID, `scn.objectives[${objIndex}].vp === 25`);
  await setInput(`[data-rec="objectives:${objIndex}:income"]`, "3");
  await waitScn(ID, `scn.objectives[${objIndex}].income === 3`);
  await setInput(`[data-rec="exits:0:vp_per_step"]`, "2");
  await setInput(`[data-rec-bool="exits:0:open"]`, true);
  await waitScn(ID, `scn.exits[0].vp_per_step === 2 && scn.exits[0].open === true`);
  await page.select('[data-sd="1"]', "never");
  await waitScn(ID, `scn.sudden_death.length === 1 && scn.sudden_death[0].side === 1 && scn.sudden_death[0].threshold === null`);
  await page.select('[data-sd="0"]', "value");
  await page.waitForSelector('[data-sd-num="0"]', { visible: true });
  await setInput('[data-sd-num="0"]', "15");
  await waitScn(ID, `scn.sudden_death.some((x) => x.side === 0 && x.threshold === 15)`);
  await setInput('[data-svp="1:vp"]', "1");
  await waitScn(ID, `scn.vp_per_enemy_step.length === 1`);
  await setInput('[data-svp="1:per_steps"]', "2");
  await waitScn(ID, `scn.vp_per_enemy_step[0].per_steps === 2`);
  check("tab: objective VP and MPP, exit VP and open, sudden death never / 15, 1 VP per 2 enemy steps", true);
  // The core reports a decisive threshold below the ordinary one; undo takes it back.
  await setInput('[data-vic="0:decisive"]', "10");
  await page.waitForFunction(() => (document.getElementById("panel")?.innerText ?? "").includes("Решительный порог ниже обычного"));
  check("core: a decisive threshold below the ordinary one is a problem on the fly", true);
  await shot("03-issue");
  await page.click("#ed-undo");
  await page.waitForFunction(() => !(document.getElementById("panel")?.innerText ?? "").includes("Решительный порог"));
  check("undo: the threshold back, no problem", (await session(ID)).scn.victory[0].decisive === 81);
  await save();
  const saved = read("scenario.json");
  check("save: the markers and victory fields in scenario.json", saved.objectives[objIndex].vp === 25 && saved.key_hexes.length === 1 && saved.exits[0].hexes.length === 1 && saved.sudden_death.length === 2 && same(saved.vp_per_enemy_step, [{ side: 1, vp: 1, per_steps: 2 }]));
  check("save: the core sees no problems", (await page.$eval("#panel", (e) => e.innerText)).includes("Проблем нет") || !(await page.$eval("#panel", (e) => e.innerText)).includes("Проблемы"));

  // The threshold hint: sim v2–v2 through the dev server.
  await setInput("#ev-hint-runs", String(HINT_RUNS));
  await page.click("#ev-hint-run");
  await page.waitForFunction(() => !!document.querySelector("#ev-hint-apply, #ev-hint-out.bad"), { timeout: 900000 });
  const out = await page.$eval("#ev-hint-out", (e) => e.innerText);
  check("hint: sim answered with thresholds", !!(await page.$("#ev-hint-apply")));
  await shot("04-hint");
  const suggested = await page.$$eval("[data-hint-victory], [data-hint-decisive]", (els) => els.map((e) => [e.dataset.hintVictory ?? e.dataset.hintDecisive, e.dataset.hintVictory ? "victory" : "decisive", parseInt(e.textContent, 10)]));
  await page.click("#ev-hint-apply");
  await page.waitForFunction(() => document.getElementById("ed-dirty")?.hidden === false);
  const after = (await session(ID)).scn.victory;
  check("hint: «Записать» writes the suggested thresholds", suggested.length === 4 && suggested.every(([side, field, v]) => after.find((t) => String(t.side) === side)?.[field] === v));
  if (!checks["hint: sim answered with thresholds"]) errors.push(`hint: ${out}`);
} catch (e) {
  errors.push(String(e?.stack ?? e));
} finally {
  await browser?.close();
  if (!readFileSync(golanFile).equals(golanBytes)) writeFileSync(golanFile, golanBytes);
  rmSync(folder, { recursive: true, force: true });
}

const failed = Object.entries(checks).filter(([, ok]) => !ok);
for (const [name, ok] of Object.entries(checks)) console.log(`${ok ? "ok  " : "FAIL"} ${name}`);
for (const e of errors) console.log(`error: ${e}`);
console.log(`${Object.keys(checks).length - failed.length}/${Object.keys(checks).length} checks`);
process.exit(failed.length || errors.length ? 1 : 0);
