// R-MOVE-01/02 and R-UI-01: terrain layers on the dev-only fixture.
import assert from "node:assert/strict";
import puppeteer from "puppeteer-core";

const url = new URL(process.env.E2E_URL ?? "http://localhost:5173/");
url.searchParams.set("scenario", "terrain");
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
  await page.setViewport({ width: 1440, height: 900 });
  await page.goto(url.href, { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => window.__cl && document.querySelector("#next-unit"));
  await page.click('[data-tab="map"]');
  const legend = await page.$eval("#warmap-legend", el => el.textContent);
  for (const label of ["Вади", "Плато", "Высокие горы", "Джунгли", "Кустарник", "Впадина", "Ручей", "Река", "Крупная река", "Железная дорога"]) {
    assert.ok(legend.includes(label), label);
  }
  await page.keyboard.press("Escape");

  const costs = await page.evaluate(() => {
    const { game } = window.__cl;
    const { units } = JSON.parse(game.state());
    const cost = (source, target) => {
      const unit = units.find(u => u.col === source[0] && u.row === source[1]);
      return JSON.parse(game.reachable(unit.id)).find(h => h.col === target[0] && h.row === target[1])?.cost_halves ?? null;
    };
    return [cost([0, 0], [1, 0]), cost([2, 0], [3, 0]), cost([0, 2], [1, 2]), cost([0, 4], [1, 4]), cost([3, 4], [4, 4])];
  });
  assert.deepEqual(costs, [1, 3, 4, null, 6], "rail, stream, river, major (tank), major (boat)");
  for (const col of [0, 1]) {
    const point = await page.evaluate(c => {
      window.__cl.show(c, 0);
      return window.__cl.screenOf(c, 0);
    }, col);
    assert.equal(await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, point), "CANVAS");
    await page.mouse.click(point.x, point.y);
  }
  await page.waitForFunction(() => JSON.parse(window.__cl.game.state()).units.some(u => u.col === 1 && u.row === 0 && u.ap_halves === 9));
  url.searchParams.set("mode", "edit");
  await page.goto(url.href, { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => window.__cl && document.querySelector("#ed-edge"));
  await page.select("#ed-tool", "edge");
  const side = await page.evaluate(() => {
    window.__cl.show(4, 0);
    const a = window.__cl.screenOf(4, 0);
    const b = window.__cl.screenOf(5, 0);
    return { x: 0.54 * a.x + 0.46 * b.x, y: 0.54 * a.y + 0.46 * b.y };
  });
  assert.equal(await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, side), "CANVAS");
  await page.select("#ed-edge", "stream");
  await page.mouse.click(side.x, side.y);
  await page.waitForFunction(() => JSON.parse(sessionStorage.getItem("cl.editor.terrain") ?? "null")?.map.rivers.length === 5);
  await page.select("#ed-edge", "rail");
  await page.mouse.click(side.x, side.y);
  await page.waitForFunction(() => {
    const { map } = JSON.parse(sessionStorage.getItem("cl.editor.terrain") ?? "null");
    return map.rails.length === 2 && map.rivers.length === 5;
  });
  await page.click("#ed-undo");
  await page.waitForFunction(() => JSON.parse(sessionStorage.getItem("cl.editor.terrain") ?? "null")?.map.rails.length === 1);
  assert.deepEqual(errors, []);
  console.log("terrain e2e: legend, rail movement and ranked crossings OK");
} finally {
  await browser.close();
}
