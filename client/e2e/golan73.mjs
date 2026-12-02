// R-TURN-02, R-EVT-01, R-UI-07: menu selection, day/night and mobilization.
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
  page.on("pageerror", e => errors.push(String(e)));
  page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
  page.setDefaultTimeout(60000);
  await page.setViewport({ width: 1440, height: 900 });
  await page.goto(url, { waitUntil: "domcontentloaded" });
  await page.waitForSelector("#mm-hotseat", { visible: true });
  await page.click("#mm-hotseat");
  await page.waitForSelector('[data-scenario="golan73"]', { visible: true });
  assert.match(await page.$eval('[data-scenario="golan73"]', e => e.getAttribute("aria-label")), /Война Судного дня/);
  await page.click('[data-scenario="golan73"]');
  await page.click("#ss-play");
  await page.waitForSelector("#op-ok", { visible: true });
  await page.click("#op-ok");
  await page.waitForSelector("#aims .wa-box", { visible: true });
  await page.click("#aims");
  await page.waitForFunction(() => !document.getElementById("aims"));
  const state = () => page.evaluate(() => JSON.parse(window.__cl.game.state()));
  const start = await state();
  assert.equal(start.active_side, 0);
  assert.equal(start.time.hour, 6);
  assert.equal(start.last_turn, 10);
  assert.equal(start.sides.find(side => side.id === 0).tech.air_defense, 2);
  assert.equal(start.sides.find(side => side.id === 1).tech.ew, 1);
  const sams = start.units.filter(unit => unit.sam_radius_hexes !== null);
  assert.deepEqual(sams.map(unit => unit.sam_radius_hexes).sort(), [4, 4, 6, 6]);
  assert(sams.every(unit => unit.side === 0 && unit.nation === "syria" && unit.strength === 10));
  await page.click("#to-menu");
  await page.click("#m-briefing");
  await page.waitForSelector("#story .story-ok", { visible: true });
  await page.waitForFunction(() => {
    const image = document.querySelector("#story .story-img");
    return image?.complete && image.naturalWidth > 0;
  });
  assert.match(await page.$eval("#story", e => e.innerText), /В 14:00/);
  assert.match(await page.$eval("#story", e => e.innerText), /Тэплайн/);
  await page.click("#story .story-ok");
  await page.evaluate(() => {
    window.__golan73Stories = [];
    window.setInterval(() => {
      for (const selector of ["#aims", "#story .story-ok", "#end-anyway"]) {
        const element = document.querySelector(selector);
        if (!element?.getClientRects().length) continue;
        if (selector === "#story .story-ok") {
          window.__golan73Stories.push(document.querySelector("#story .story-title").textContent);
        }
        element.click();
      }
    }, 100);
  });
  const mobilization = new Map([[3, "179"], [5, "205"], [7, "9"]]);
  for (let phase = 1; phase <= 13; phase++) {
    await page.waitForFunction(() => {
      return !["#aims", "#story .story-ok"].some(selector => document.querySelector(selector)?.getClientRects().length);
    });
    await page.waitForSelector("#end-phase", { visible: true });
    await page.click("#end-phase");
    const turn = 1 + Math.floor(phase / 2);
    const side = phase % 2;
    await page.waitForFunction((t, s) => {
      const current = JSON.parse(window.__cl.game.state());
      return current.turn === t && current.active_side === s;
    }, {}, turn, side);
    const current = await state();
    assert.equal(current.night, turn % 2 === 0);
    if (side === 1 && mobilization.has(turn)) {
      assert(current.units.some(u => u.name === `formation.golan73_${mobilization.get(turn)}`), `missing reserve turn ${turn}`);
    }
  }
  await page.waitForFunction(() => window.__golan73Stories.length >= 3);
  assert.deepEqual(await page.evaluate(() => window.__golan73Stories), [
    "Первые резервы",
    "Южный резерв",
    "Подкрепление южного сектора",
  ]);
  assert.deepEqual(errors, []);
  console.log("golan73 e2e: menu, briefing, day/night and three mobilization waves OK");
} finally {
  await browser.close();
}
