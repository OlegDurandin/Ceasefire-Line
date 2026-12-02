// R-MOVE-02, R-TURN-02, R-EVT-01, R-UI-07.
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
  page.on("console", message => { if (message.type() === "error") errors.push(message.text()); });
  page.setDefaultTimeout(60000);
  await page.setViewport({ width: 1440, height: 900 });
  await page.goto(url, { waitUntil: "domcontentloaded" });
  await page.waitForSelector("#mm-hotseat", { visible: true });
  await page.click("#mm-hotseat");
  const scenario = '[data-scenario="crossing73"]';
  await page.waitForSelector(scenario, { visible: true });
  assert.match(await page.$eval(scenario, el => el.getAttribute("aria-label")), /Война Судного дня/);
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
  assert.equal(start.last_turn, 18);
  assert.equal(start.night, false);
  assert.equal(start.sides.find(side => side.id === 0).tech.air_defense, 2);
  assert.equal(start.sides.find(side => side.id === 1).tech.ew, 1);
  assert.deepEqual(start.bridges, []);
  const infantry = start.units.find(unit => unit.name === "formation.crossing73_egy_div18");
  const engineer = start.units.find(unit => unit.name === "formation.crossing73_egy_eng18");

  await page.click("#to-menu");
  await page.click("#m-briefing");
  await page.waitForSelector("#story .story-ok", { visible: true });
  await page.waitForFunction(() => {
    const image = document.querySelector("#story .story-img");
    return image?.complete && image.naturalWidth > 0;
  });
  const briefing = await page.$eval("#story", el => el.innerText);
  assert.match(briefing, /удержит ли Египет плацдармы/i);
  assert.match(briefing, /Линия Бар-Лева/);
  await page.click("#story .story-ok");

  const tapHex = async (col, row) => {
    const point = await page.evaluate((c, r) => {
      window.__cl.show(c, r);
      return window.__cl.screenOf(c, r);
    }, col, row);
    assert.equal(await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, point), "CANVAS");
    await page.mouse.click(point.x, point.y);
  };
  await tapHex(infantry.col, infantry.row);
  await tapHex(3, 6);
  await page.waitForFunction(id => {
    const unit = JSON.parse(window.__cl.game.state()).units.find(unit => unit.id === id);
    return unit?.col === 3 && unit.row === 6;
  }, {}, infantry.id);
  const landed = (await state()).units.find(unit => unit.id === infantry.id);
  assert.equal(landed.ap_halves, 0);
  assert.equal(landed.crossing_penalty_pct, 30);
  await page.keyboard.press("Escape");
  await tapHex(engineer.col, engineer.row);
  const buildBridge = '[data-action="bridge"][aria-disabled="false"]';
  await page.waitForSelector(buildBridge, { visible: true });
  await page.click(buildBridge);
  await page.waitForFunction(id => JSON.parse(window.__cl.game.state()).pending_bridges.some(bridge => bridge.engineer === id), {}, engineer.id);
  assert.deepEqual((await state()).bridges, []);

  await page.evaluate(() => {
    window.__crossingStories = [];
    window.setInterval(() => {
      for (const selector of ["#aims", "#story .story-ok", "#end-anyway"]) {
        const element = document.querySelector(selector);
        if (!element?.getClientRects().length) continue;
        if (selector === "#story .story-ok") {
          window.__crossingStories.push(document.querySelector("#story .story-title").textContent);
        }
        element.click();
      }
    }, 100);
  });
  const mobilization = new Map([[4, "isr_217"], [5, "isr_500"], [7, "isr_162a"]]);
  for (let phase = 1; phase <= 13; phase++) {
    await page.waitForFunction(() =>
      !["#aims", "#story .story-ok"].some(selector => document.querySelector(selector)?.getClientRects().length));
    await page.click("#end-phase");
    const turn = 1 + Math.floor(phase / 2);
    const side = phase % 2;
    await page.waitForFunction((t, s) => {
      const current = JSON.parse(window.__cl.game.state());
      return current.turn === t && current.active_side === s;
    }, {}, turn, side);
    const current = await state();
    assert.equal(current.night, turn % 2 === 0);
    if (turn === 2 && side === 0) {
      assert.deepEqual(current.pending_bridges, []);
      assert.deepEqual(current.bridges, [{ a: [2, 6], b: [3, 6], state: "built" }]);
      assert.equal(current.units.find(unit => unit.id === infantry.id).crossing_penalty_pct, 0);
    }
    if (turn === 3 && side === 1) {
      const strike = current.air.find(unit => unit.side === 1 && unit.class === "strike");
      const targets = await page.evaluate(id => JSON.parse(window.__cl.game.airTargets(id)), strike.id);
      assert(targets.some(target => target.kind === "bridge" &&
        target.a.join() === "2,6" && target.b.join() === "3,6"));
    }
    if (side === 1 && mobilization.has(turn)) {
      assert(current.units.some(unit => unit.name === `formation.crossing73_${mobilization.get(turn)}`), `missing reserve turn ${turn}`);
    }
  }
  await page.waitForFunction(() => window.__crossingStories.length >= 3);
  assert.deepEqual(await page.evaluate(() => window.__crossingStories), [
    "Мобилизация в Синае",
    "Контрудар 8 октября",
    "Подход тылов и артиллерии",
  ]);
  assert.deepEqual(errors, []);
  console.log("crossing73 e2e: menu, illustrated briefing, boats, pontoon, day/night and three mobilisation waves OK");
} finally {
  await browser.close();
}
