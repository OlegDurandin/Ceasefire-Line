// R-ENG-01 and R-AIR-05 through the HUD, on a dev-only fixture.
import assert from "node:assert/strict";
import puppeteer from "puppeteer-core";

const url = new URL(process.env.E2E_URL ?? "http://localhost:5173/");
url.searchParams.set("scenario", "fortify");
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
  const tap = async (col, row) => {
    const point = await page.evaluate((c, r) => {
      window.__cl.show(c, r);
      return window.__cl.screenOf(c, r);
    }, col, row);
    assert.equal(await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, point), "CANVAS");
    await page.mouse.click(point.x, point.y);
  };

  await tap(1, 1);
  const fortify = '[data-action="fortify"][aria-disabled="false"]';
  await page.waitForSelector(fortify, { visible: true });
  await page.click(fortify);
  await page.waitForFunction(() =>
    JSON.parse(window.__cl.game.state()).fortifications?.some(f => !f.completed));
  assert.equal((await state()).units.find(u => u.class === "engineer").ap_halves, 0);

  await page.click("#next-unit");
  await tap(4, 1);
  await page.waitForSelector("#strike", { visible: true });
  assert.match(await page.$eval("#attack", el => el.textContent), /8 → 5/);
  await page.click("#strike");
  await page.waitForFunction(() =>
    JSON.parse(window.__cl.game.state()).sources?.some(s => s.hex.join() === "4,1" && s.value === 5));

  for (const [turn, side] of [[1, 1], [2, 0]]) {
    await page.$eval("#end-phase", el => el.click());
    await page.evaluate(() => {
      const warning = document.querySelector("#end-anyway");
      if (warning?.getClientRects().length) warning.click();
    });
    await page.waitForFunction((t, s) => {
      const current = JSON.parse(window.__cl.game.state());
      return current.turn === t && current.active_side === s;
    }, {}, turn, side);
  }
  assert.equal((await state()).sources.find(s => s.hex.join() === "4,1").value, 6);
  assert.deepEqual((await state()).fortifications, [{ hex: [1, 1], completed: true, max_entrench: 4 }]);
  await tap(1, 1);
  await page.click("#info-mode");
  await page.waitForFunction(() => document.getElementById("attack")?.textContent.includes("Полевое укрепление"));
  assert.match(await page.$eval("#attack", el => el.textContent), /Готово/);
  assert.deepEqual(errors, []);
  console.log("fortify e2e: engineer order, source forecast and strike, recovery and completed fort OK");
} finally {
  await browser.close();
}
