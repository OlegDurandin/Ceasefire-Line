// R-MOVE-02, R-TURN-02, R-EVT-01, R-UI-07, R-NM-02.
import assert from "node:assert/strict";
import puppeteer from "puppeteer-core";

const url = process.env.E2E_URL ?? "http://localhost:5173/";
const browser = await puppeteer.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  headless: true,
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
});

try {
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(String(error)));
  page.on("console", message => {
    if (message.type() === "error") errors.push(`${message.text()} ${message.location().url}`);
  });
  page.setDefaultTimeout(60000);
  await page.setViewport({ width: 1440, height: 900 });
  await page.goto(url, { waitUntil: "domcontentloaded" });
  await page.waitForSelector("#mm-hotseat", { visible: true });
  await page.click("#mm-hotseat");
  const scenario = '[data-scenario="canal73"]';
  await page.waitForSelector(scenario, { visible: true });
  assert.match(await page.$eval(scenario, element => element.getAttribute("aria-label")), /Война Судного дня/);
  await page.click(scenario);
  await page.click("#ss-play");
  await page.waitForSelector("#op-ok", { visible: true });
  await page.click("#op-ok");
  await page.waitForSelector("#aims .wa-box", { visible: true });
  await page.click("#aims");
  await page.waitForFunction(() => !document.getElementById("aims"));

  const state = () => page.evaluate(() => JSON.parse(window.__cl.game.state()));
  const start = await state();
  assert.equal(start.active_side, 0);
  assert.equal(start.last_turn, 20);
  assert.equal(start.sides.find(side => side.id === 0).tech.ew, 2);
  assert.equal(start.sides.find(side => side.id === 1).tech.air_defense, 2);
  assert.equal(start.bridges.length, 5);
  assert(start.bridges.every(bridge => bridge.state === "built"));
  const infantry = start.units.find(unit => unit.name === "formation.canal73_247");
  const engineer = start.units.find(unit => unit.name === "formation.canal73_eng");

  await page.click("#to-menu");
  await page.click("#m-briefing");
  await page.waitForSelector("#story .story-ok", { visible: true });
  await page.waitForFunction(() => {
    const image = document.querySelector("#story .story-img");
    return image?.complete && image.naturalWidth > 0;
  });
  const briefing = await page.$eval("#story", element => element.innerText);
  assert.match(briefing, /15–24 октября 1973/);
  assert.match(briefing, /окружить 3-ю армию/);
  await page.click("#story .story-ok");

  // Open the approach with the artillery and armour already on the board.
  await page.evaluate(() => {
    const game = window.__cl.game;
    const unit = key => JSON.parse(game.state()).units.find(u => u.name === `formation.canal73_${key}`).id;
    const defender = unit("div16");
    game.bombard(unit("143a"), defender);
    game.attack(unit("14"), defender);
  });
  const path = await page.evaluate(id => JSON.parse(window.__cl.game.pathTo(id, 3, 11)), infantry.id);
  assert.deepEqual(path.at(-1), [3, 11]);
  const tapHex = async (col, row) => {
    const point = await page.evaluate((c, r) => {
      window.__cl.show(c, r);
      return window.__cl.screenOf(c, r);
    }, col, row);
    assert.equal(await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, point), "CANVAS");
    await page.mouse.click(point.x, point.y);
  };
  await tapHex(infantry.col, infantry.row);
  await tapHex(3, 11);
  await page.waitForFunction(id => {
    const unit = JSON.parse(window.__cl.game.state()).units.find(unit => unit.id === id);
    return unit?.col === 3 && unit.row === 11;
  }, {}, infantry.id);
  const landed = (await state()).units.find(unit => unit.id === infantry.id);
  assert.equal(landed.ap_halves, 0);
  assert.equal(landed.crossing_penalty_pct, 30);
  await page.keyboard.press("Escape");
  await tapHex(engineer.col, engineer.row);
  const buildBridge = '[data-action="bridge"][aria-disabled="false"]';
  await page.waitForSelector(buildBridge, { visible: true });
  await page.click(buildBridge);
  await page.waitForFunction(id =>
    JSON.parse(window.__cl.game.state()).pending_bridges.some(bridge => bridge.engineer === id), {}, engineer.id);
  assert.deepEqual((await state()).bridges, start.bridges);

  await page.evaluate(() => {
    window.__canalStories = [];
    setInterval(() => {
      for (const selector of ["#aims", "#story .story-ok", "#end-anyway"]) {
        const element = document.querySelector(selector);
        if (!element?.getClientRects().length) continue;
        if (selector === "#story .story-ok") {
          window.__canalStories.push({
            title: document.querySelector("#story .story-title").textContent,
            turn: JSON.parse(window.__cl.game.state()).turn,
          });
        }
        element.click();
      }
    }, 100);
  });
  for (let phase = 1; phase <= 40; phase++) {
    await page.waitForFunction(() =>
      !["#aims", "#story .story-ok"].some(selector => document.querySelector(selector)?.getClientRects().length));
    await page.$eval("#end-phase", button => button.click());
    if (phase === 40) {
      await page.waitForFunction(() => JSON.parse(window.__cl.game.state()).outcome?.reason === "date");
      break;
    }
    const turn = 1 + Math.floor(phase / 2);
    const side = phase % 2;
    await page.waitForFunction((t, s) => {
      const current = JSON.parse(window.__cl.game.state());
      return current.turn === t && current.active_side === s;
    }, {}, turn, side);
    const current = await state();
    assert.equal(current.night, turn % 2 === 0);
    assert.equal(current.last_turn, 20);
    assert.equal(current.outcome, null);
    if (turn === 2 && side === 0) {
      assert.deepEqual(current.pending_bridges, []);
      assert(current.bridges.some(bridge =>
        bridge.a.join() === "3,11" && bridge.b.join() === "4,12" && bridge.state === "built"));
      await page.evaluate(() => {
        const game = window.__cl.game;
        const unit = key => JSON.parse(game.state()).units.find(u => u.name === `formation.canal73_${key}`);
        const defender = unit("div16").id;
        game.bombard(unit("143a").id, defender);
        if (unit("div16")) game.attack(unit("14").id, defender);
      });
    }
    if (turn === 3 && side === 0) {
      await page.evaluate(() => {
        const game = window.__cl.game;
        const armour = JSON.parse(game.state()).units.find(u => u.name === "formation.canal73_14");
        game.moveTo(armour.id, 5, 12);
      });
    }
    if ((turn === 7 || turn === 8) && side === 0) {
      const roller = current.units.find(unit => unit.class === "roller_bridge");
      assert(roller);
      assert.equal(roller.ap_halves, 2);
      await page.waitForFunction(() =>
        !["#aims", "#story .story-ok"].some(selector => document.querySelector(selector)?.getClientRects().length));
      const [col, row] = turn === 7 ? [5, 11] : [4, 11];
      await tapHex(roller.col, roller.row);
      await tapHex(col, row);
      await page.waitForFunction((id, c, r) =>
        JSON.parse(window.__cl.game.state()).units.some(u => u.id === id && u.col === c && u.row === r && u.ap_halves === 0),
        {}, roller.id, col, row);
      if (turn === 8) {
        await page.waitForSelector(buildBridge, { visible: true });
        await page.click(buildBridge);
        await page.waitForFunction(id => {
          const current = JSON.parse(window.__cl.game.state());
          return !current.units.some(unit => unit.id === id)
            && current.bridges.some(bridge => bridge.a.join() === "3,11" && bridge.b.join() === "4,11" && bridge.state === "built");
        }, {}, roller.id);
      }
    }
  }
  assert.equal((await state()).turn, 20);
  assert.deepEqual(await page.evaluate(() => window.__canalStories), [
    { title: "Переправа у Дефруара", turn: 1 },
    { title: "Подход переправочных средств", turn: 7 },
    { title: "Призыв к прекращению огня", turn: 16 },
    { title: "Последний день боёв", turn: 19 },
  ]);
  assert.deepEqual(errors, []);
  console.log("canal73 e2e: briefing, boats, pontoon, roller bridge, UN windows and date ending OK");
} catch (error) {
  console.error(error);
  throw error;
} finally {
  await browser.close();
}
