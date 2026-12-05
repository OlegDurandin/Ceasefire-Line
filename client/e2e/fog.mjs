// R-MODE-01: scoped WASM JSON, ground contact, handoff and opponent replay.
import assert from "node:assert/strict";
import puppeteer from "puppeteer-core";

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
  page.setDefaultTimeout(20000);
  await page.setViewport({ width: 1440, height: 900 });
  const url = new URL(process.env.E2E_URL ?? "http://localhost:5173/");
  url.search = "scenario=fog&vs=hotseat&story=0";
  await page.evaluateOnNewDocument(() => {
    localStorage.setItem("cl.settings", JSON.stringify({ fog: true, summary: false, warnUnused: false }));
    const random = crypto.getRandomValues.bind(crypto);
    crypto.getRandomValues = values => {
      if (values instanceof Uint32Array && values.length === 1) {
        values[0] = 93;
        return values;
      }
      return random(values);
    };
  });
  await page.goto(url.href, { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => window.__cl?.game && document.querySelector("#end-phase"));
  const state = () => page.evaluate(() => JSON.parse(window.__cl.game.state()));
  const waitUnit = (id, col) => page.waitForFunction((id, col) =>
    JSON.parse(window.__cl.game.state()).units.some(u => u.id === id && u.col === col), {}, id, col);
  const tap = async (col, row) => {
    const point = await page.evaluate((col, row) => {
      window.__cl.show(col, row);
      return window.__cl.screenOf(col, row);
    }, col, row);
    await page.mouse.click(point.x, point.y);
  };

  let current = await state();
  assert.equal(current.fog.viewer, 0);
  assert.deepEqual(current.units.map(u => u.id), [1, 3]);

  await tap(0, 3);
  await tap(1, 3);
  await waitUnit(3, 1);
  await page.keyboard.press("Escape");
  await tap(0, 1);
  await tap(1, 1);
  await waitUnit(1, 1);
  current = await state();
  const visible = current.units.find(u => u.id === 2);
  assert.equal(visible.class, "infantry");
  assert.equal(visible.strength, null);
  assert.equal(visible.exp, null);
  for (const hidden of ["supply", "entrenchment", "readiness_pct", "morale_pct", "ap_left"]) {
    assert.equal(Object.hasOwn(visible, hidden), false, hidden);
  }
  assert.equal(current.units.some(u => u.id === 4), false);

  await tap(2, 1);
  await waitUnit(1, 2);
  await tap(3, 1);
  await tap(3, 1);
  await page.waitForFunction(() => JSON.parse(window.__cl.game.state()).units
    .some(u => u.id === 2 && Number.isInteger(u.strength) && Number.isInteger(u.exp)));

  await page.click("#end-phase");
  await page.evaluate(() => document.getElementById("end-anyway")?.click());
  await page.waitForSelector("#fog-handoff button:enabled", { visible: true });
  assert.equal(await page.$eval("#end-phase", el => getComputedStyle(el).visibility), "hidden");
  await page.click("#fog-handoff button");
  await page.waitForSelector("#open-replay", { visible: true });
  const live = await page.evaluate(() => window.__cl.game.state());
  assert.equal(JSON.parse(live).fog.viewer, 1);

  await page.click("#open-replay");
  await page.waitForSelector("#replay-next:enabled");
  const frame = () => page.evaluate(() => JSON.parse(window.__cl.replayState()));
  current = await frame();
  assert.equal(current.fog.viewer, 1);
  assert.equal(current.active_side, 0);
  assert.equal(current.units.some(u => u.id === 3), false);
  assert.ok(await page.$eval("#replay-seek", slider => Number(slider.max) < JSON.parse(window.__cl.game.commands()).length));
  const last = await page.$eval("#replay-seek", slider => {
    slider.value = slider.max;
    slider.dispatchEvent(new Event("change"));
    return slider.max;
  });
  await page.waitForFunction(last => document.querySelector("#replay-seek")?.value === last &&
    !document.querySelector("#replay-exit")?.disabled, {}, last);
  assert.deepEqual(await frame(), JSON.parse(live));
  await page.click("#replay-exit");
  assert.equal(await page.evaluate(() => window.__cl.game.state()), live);

  url.search = "scenario=fog&resume=1&story=0";
  await page.goto(url.href, { waitUntil: "domcontentloaded" });
  await page.waitForSelector("#open-replay", { visible: true });
  assert.equal(await page.evaluate(() => window.__cl.game.state()), live);
  await page.click("#open-replay");
  await page.waitForSelector("#replay-next:enabled");
  assert.equal((await frame()).fog.viewer, 1);
  assert.equal((await frame()).units.some(u => u.id === 3), false);

  assert.deepEqual(errors, []);
  console.log("fog e2e: contacts, handoff and scoped replay OK");
} finally {
  await browser.close();
}
