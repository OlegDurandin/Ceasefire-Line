// R-NAV-01, R-NAV-02, R-NAV-04: play the development-only naval fixture through the HUD.
import assert from "node:assert/strict";
import puppeteer from "puppeteer-core";

const url = new URL(process.env.E2E_URL ?? "http://localhost:5173/");
url.searchParams.set("scenario", "naval");
const browser = await puppeteer.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  headless: true,
  pipe: true,
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
});

try {
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(String(error)));
  page.setDefaultTimeout(60000);
  await page.setViewport({ width: 1440, height: 900 });
  await page.goto(url.href, { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => window.__cl && document.querySelector("#next-unit"));

  const state = () => page.evaluate(() => JSON.parse(window.__cl.game.state()));
  const start = await state();
  const boat = start.naval.find(u => u.side === 0);
  const infantry = start.units.find(u => u.side === 0);
  const port = [5, 1];
  assert.equal(boat.ap_halves, 16);
  assert.equal(start.ports.find(p => p.hex.join() === port.join()).supply, 10);

  const tap = async (col, row) => {
    const point = await page.evaluate((c, r) => {
      window.__cl.show(c, r);
      return window.__cl.screenOf(c, r);
    }, col, row);
    assert.equal(await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, point), "CANVAS");
    await page.mouse.click(point.x, point.y);
  };

  // Both layers occupy the first port. Next Unit selects the boat in ID order.
  await page.click("#next-unit");
  await tap(4, 1);
  await page.waitForFunction(id => {
    const boat = JSON.parse(window.__cl.game.state()).naval.find(u => u.id === id);
    return boat.col === 4 && boat.row === 1;
  }, {}, boat.id);
  await page.waitForSelector('[data-action="bombard"][aria-disabled="false"]', { visible: true });
  await tap(...port);
  await page.waitForSelector("#strike", { visible: true });
  assert.match(await page.$eval("#strike", el => el.textContent), /Обстрел/);
  await page.click("#strike");
  await page.waitForFunction(id =>
    JSON.parse(window.__cl.game.state()).naval.find(u => u.id === id).strikes_left === 0, {}, boat.id);

  await tap(infantry.col, infantry.row);
  const embark = '[data-action="embark"][aria-disabled="false"]';
  await page.waitForSelector(embark, { visible: true });
  await page.click(embark);
  assert.equal(await page.$eval(embark, el => el.getAttribute("aria-pressed")), "true");
  await tap(2, 1);
  await page.waitForFunction(id =>
    JSON.parse(window.__cl.game.state()).naval.find(u => u.id === id)?.naval === "transport", {}, infantry.id);
  await page.waitForSelector('[data-action="land"][aria-disabled="true"]', { visible: true });

  const phase = async (turn, side) => {
    await page.$eval("#end-phase", el => el.click());
    await page.evaluate(() => {
      const warning = document.querySelector("#end-anyway");
      if (warning?.getClientRects().length) warning.click();
    });
    await page.waitForFunction((t, s) => {
      const current = JSON.parse(window.__cl.game.state());
      return current.turn === t && current.active_side === s;
    }, {}, turn, side);
    await page.evaluate(() => {
      const aims = document.querySelector("#aims");
      if (aims?.getClientRects().length) aims.click();
    });
  };
  await phase(1, 1);
  const blocked = await state();
  assert.equal(blocked.ports.find(p => p.hex.join() === port.join()).supply, 8);
  assert.equal(blocked.ports.find(p => p.hex.join() === port.join()).blockaded, true);
  assert.equal(blocked.sides.find(s => s.id === 1).mpp, 46);
  assert.equal(blocked.sides.find(s => s.id === 0).mpp, start.sides.find(s => s.id === 0).mpp);

  await phase(2, 0);
  await tap(2, 1);
  await tap(4, 3);
  await page.waitForFunction(id => {
    const transport = JSON.parse(window.__cl.game.state()).naval.find(u => u.id === id);
    return transport?.col === 4 && transport.row === 3 && transport.ap_halves > 0 && transport.ap_halves < 16;
  }, {}, infantry.id);
  const land = '[data-action="land"][aria-disabled="false"]';
  await page.waitForSelector(land, { visible: true });
  await page.click(land);
  await tap(5, 3);
  await page.waitForFunction(id => {
    const unit = JSON.parse(window.__cl.game.state()).units.find(u => u.id === id);
    return unit?.col === 5 && unit.row === 3 && unit.naval_landing_penalty_pct === 30 && unit.ap_halves === 0;
  }, {}, infantry.id);
  assert.deepEqual(errors, []);
  console.log("naval e2e: ship movement, shore forecast and bombardment, blockade, loading and landing OK");
} finally {
  await browser.close();
}
