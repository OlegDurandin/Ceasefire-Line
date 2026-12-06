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

  // R-MODE-01 (designer, 2026-12-05): by day aircraft ready to fly add the
  // reconnaissance depth (20 km = 2 hexes) to ground sight, but reveal only
  // position and class. Strength comes from contact (an own ground unit
  // adjacent, day or night) or a fight, and is dated «по данным хода N» later.
  url.search = "scenario=fog_air&vs=hotseat&story=0";
  await page.goto(url.href, { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => window.__cl?.game && document.querySelector("#end-phase"));
  current = await state();
  assert.equal(current.fog.viewer, 0);
  const enemyAt = col => current.units.find(u => u.side === 1 && u.col === col);
  // (6, 1) is 4 hexes from the artillery: seen only thanks to air recon.
  assert.deepEqual([enemyAt(6)?.class, enemyAt(6)?.strength, enemyAt(6)?.exp, enemyAt(6)?.intel_turn],
    ["infantry", null, null, null], "air recon: class only");
  assert.deepEqual([enemyAt(4)?.class, enemyAt(4)?.strength], ["infantry", null], "ground sight at 2 hexes");
  const tank = current.units.find(u => u.side === 0 && u.class === "tank");
  await tap(tank.col, tank.row);
  await tap(3, 1);
  await waitUnit(tank.id, 3);
  await page.keyboard.press("Escape");
  current = await state();
  assert.deepEqual([enemyAt(4)?.strength, enemyAt(4)?.intel_turn], [7, null], "contact confirms");
  assert.equal(enemyAt(6)?.strength, null, "air recon at 3 hexes");
  const handOver = async viewer => {
    await page.click("#end-phase");
    await page.evaluate(() => document.getElementById("end-anyway")?.click());
    await page.waitForSelector("#fog-handoff button:enabled", { visible: true });
    await page.click("#fog-handoff button");
    await page.waitForFunction(viewer => JSON.parse(window.__cl.game.state()).fog.viewer === viewer
      && !document.querySelector("#fog-handoff button"), {}, viewer);
  };
  await handOver(1);
  await handOver(0);
  current = await state();
  assert.equal(current.turn, 2);
  assert.deepEqual([enemyAt(4)?.strength, enemyAt(4)?.intel_turn], [7, null], "contact at night");
  assert.equal(enemyAt(6), undefined, "no reconnaissance at night");
  assert.deepEqual(current.fog.last_known.map(c => [c.hex, c.strength, c.intel_turn]), [[[6, 1], null, null]]);
  await tap(3, 1);
  await tap(1, 1);
  await waitUnit(tank.id, 1);
  await page.keyboard.press("Escape");
  await handOver(1);
  await handOver(0);
  current = await state();
  assert.equal(current.turn, 3);
  assert.deepEqual([enemyAt(4)?.strength, enemyAt(4)?.intel_turn], [7, 2], "seen without contact");
  await tap(2, 1);
  const enemy = await page.evaluate(() => window.__cl.screenOf(4, 1));
  await page.mouse.move(enemy.x, enemy.y);
  await page.waitForFunction(() => /7 · (по данным хода|as of turn) 2/.test(document.querySelector(".aw-card.right")?.textContent ?? ""));

  // R-MODE-01 (SC adaptation, designer 2026-12-06): a move into a hidden
  // enemy's ZOC enters the first ZOC hex and stops there, with a message;
  // the reveal cannot be undone.
  await page.evaluate(() => Object.keys(localStorage).filter(k => k !== "cl.settings").forEach(k => localStorage.removeItem(k)));
  url.search = "scenario=fog&vs=hotseat&story=0";
  await page.goto(url.href, { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => window.__cl?.game && document.querySelector("#end-phase"));
  assert.equal((await state()).units.some(u => u.id === 4), false);
  await tap(0, 3);
  await tap(4, 3);
  await page.waitForFunction(() => /Движение остановлено|Move stopped/.test(document.getElementById("toast")?.textContent ?? ""));
  current = await state();
  const stopped = current.units.find(u => u.id === 3);
  // The tank stands in the first hidden ZOC hex of its path (the infantry at
  // (5,3) or, by the other route, the one at (3,1)): next to a detected enemy.
  const axial = ({ col, row }) => [col, row - (col - (col & 1)) / 2];
  const adjacent = (a, b) => {
    const [[q1, r1], [q2, r2]] = [axial(a), axial(b)];
    return Math.max(Math.abs(q1 - q2), Math.abs(r1 - r2), Math.abs(q1 + r1 - q2 - r2)) === 1;
  };
  assert.ok(stopped.col > 0, "the tank moved");
  assert.ok(current.units.some(u => u.side === 1 && adjacent(u, stopped)), `stopped next to the enemy: ${stopped.col},${stopped.row}`);  assert.equal(await page.evaluate(() => window.__cl.game.canUndo()), false);

  assert.deepEqual(errors, []);
  console.log("fog e2e: contacts, handoff, scoped replay, air recon class only, contact and intel age, move stop OK");
} finally {
  await browser.close();
}
