// R-UI-05: opponent replay in AI play, after reload, and in hotseat.
import assert from "node:assert/strict";
import puppeteer from "puppeteer-core";

const browser = await puppeteer.launch({
  executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  headless: true,
  pipe: true,
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
});

const base = process.env.E2E_URL ?? "http://localhost:5173/";
const saveKey = "cl.save.golan67";
const errors = [];

async function newGame(scenario, vs) {
  const ctx = await browser.createBrowserContext();
  const page = await ctx.newPage();
  page.on("pageerror", error => errors.push(String(error)));
  page.setDefaultTimeout(60000);
  await page.setViewport({ width: 1440, height: 900 });
  const url = new URL(base);
  url.search = new URLSearchParams({ scenario, vs, story: "0" }).toString();
  await page.evaluateOnNewDocument(() => {
    localStorage.setItem("cl.settings", JSON.stringify({ aiSpeed: "instant", summary: false, eventWindows: "notices" }));
    const random = crypto.getRandomValues.bind(crypto);
    crypto.getRandomValues = (values) => {
      if (values instanceof Uint32Array && values.length === 1) {
        values[0] = 1967;
        return values;
      }
      return random(values);
    };
  });
  await page.goto(url.href, { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => window.__cl?.game && document.querySelector("#end-phase"));
  return { ctx, page };
}

const live = (page) => page.evaluate(() => [window.__cl.game.state(), window.__cl.game.commands()]);
const frame = (page) => page.evaluate(() => window.__cl.replayState());
const seek = async (page, position) => {
  await page.$eval("#replay-seek", (slider, pos) => {
    slider.value = String(pos);
    slider.dispatchEvent(new Event("change"));
  }, position);
  await page.waitForFunction(pos => Number(document.querySelector("#replay-seek")?.value) === pos &&
    !document.querySelector("#replay-exit")?.disabled, {}, position);
};
const endPhase = async (page) => {
  await page.click("#end-phase");
  await page.evaluate(() => document.getElementById("end-anyway")?.click());
  await page.waitForSelector("#open-replay", { visible: true });
};

try {
  const ai = await newGame("golan67", "isr");
  await endPhase(ai.page);
  const position = await live(ai.page);
  const saved = await ai.page.evaluate(key => JSON.parse(localStorage.getItem(key)), saveKey);
  assert.equal(saved.replay.last.side, 1);
  assert.equal(saved.replay.last.viewer, 0);
  assert.ok(saved.replay.last.end - saved.replay.last.start > 1);
  await ai.page.click("#open-replay");
  await ai.page.waitForSelector("#replay-toggle:enabled");
  const start = await frame(ai.page);
  assert.equal(JSON.parse(start).active_side, 1);
  assert.ok(await ai.page.$eval("#replay-back", el => el.disabled));
  await ai.page.click("#replay-next");
  await ai.page.waitForSelector("#replay-back:enabled");
  assert.notEqual(await frame(ai.page), start);
  await ai.page.click("#replay-back");
  await ai.page.waitForFunction(st => window.__cl.replayState() === st, {}, start);
  await ai.page.waitForSelector("#replay-toggle:enabled");
  await ai.page.select("#replay-speed", "x4");
  await ai.page.click("#replay-toggle");
  assert.match(await ai.page.$eval("#replay-toggle", el => el.textContent), /Пауза/);
  await ai.page.click("#replay-toggle");
  assert.match(await ai.page.$eval("#replay-toggle", el => el.textContent), /Воспроизвести/);
  await seek(ai.page, saved.replay.last.end - saved.replay.last.start);
  assert.equal(await frame(ai.page), position[0]);
  assert.ok(await ai.page.$eval("#replay-next", el => el.disabled));
  await ai.page.keyboard.press("Escape");
  await ai.page.waitForSelector("#replay-controls", { hidden: true });
  assert.deepEqual(await live(ai.page), position);
  assert.deepEqual(await ai.page.evaluate(key => JSON.parse(localStorage.getItem(key)), saveKey), saved);

  const resume = new URL(base);
  resume.search = "scenario=golan67&resume=1&story=0";
  await ai.page.goto(resume.href, { waitUntil: "domcontentloaded" });
  await ai.page.waitForSelector("#open-replay", { visible: true });
  await ai.page.click("#open-replay");
  await ai.page.waitForSelector("#replay-toggle:enabled");
  assert.equal(await frame(ai.page), start);
  await ai.page.click("#replay-exit");
  await ai.page.waitForSelector("#end-phase", { visible: true });
  for (let turn = 0; turn < 4; turn++) {
    const current = JSON.parse((await live(ai.page))[0]);
    if (current.outcome) break;
    await ai.page.click("#end-phase");
    await ai.page.evaluate(() => document.getElementById("end-anyway")?.click());
    await ai.page.waitForFunction(before => {
      const state = JSON.parse(window.__cl.game.state());
      return state.outcome || (state.turn > before && state.active_side === 0 && document.querySelector("#open-replay"));
    }, {}, current.turn);
  }
  await ai.page.waitForSelector("#outcome-replay", { visible: true });
  const result = await live(ai.page);
  await ai.page.click("#outcome-replay");
  await ai.page.waitForSelector("#replay-next:enabled");
  const finalStep = await ai.page.$eval("#replay-seek", el => Number(el.max));
  await seek(ai.page, finalStep);
  assert.equal(await frame(ai.page), result[0]);
  await ai.page.click("#replay-exit");
  await ai.page.waitForSelector("#outcome-replay", { visible: true });
  assert.deepEqual(await live(ai.page), result);
  await ai.ctx.close();

  const hotseat = await newGame("golan67", "hotseat");
  assert.equal(await hotseat.page.$("#open-replay"), null);
  await endPhase(hotseat.page);
  await hotseat.page.click("#open-replay");
  await hotseat.page.waitForSelector("#replay-next:enabled");
  assert.equal(JSON.parse(await frame(hotseat.page)).active_side, 0);
  await seek(hotseat.page, 1);
  assert.equal(JSON.parse(await frame(hotseat.page)).active_side, 1);
  await hotseat.page.click("#replay-exit");
  await hotseat.page.waitForSelector("#open-replay", { visible: true });
  await endPhase(hotseat.page);
  await hotseat.page.click("#open-replay");
  await hotseat.page.waitForSelector("#replay-next:enabled");
  assert.equal(JSON.parse(await frame(hotseat.page)).active_side, 1);
  await hotseat.ctx.close();

  if (process.env.E2E_REPLAY_BENCH) {
    const bench = await newGame("sixday67", "arab");
    await bench.page.waitForSelector("#open-replay", { visible: true });
    const phaseSizes = [];
    let bestSave;
    let total = 0;
    for (let sample = 0; sample < 5; sample++) {
      const text = await bench.page.evaluate(() => localStorage.getItem("cl.save.sixday67"));
      const previous = JSON.parse(text).replay.last;
      const steps = previous.end - previous.start;
      phaseSizes.push(steps);
      if (steps > total) {
        total = steps;
        bestSave = text;
      }
      if (sample === 4) break;
      await bench.page.click("#end-phase");
      await bench.page.evaluate(() => document.getElementById("end-anyway")?.click());
      await bench.page.waitForFunction(end => {
        if (JSON.parse(window.__cl.game.state()).outcome) return true;
        const saved = JSON.parse(localStorage.getItem("cl.save.sixday67") ?? "null");
        return saved?.replay?.last?.end > end && !!document.querySelector("#open-replay");
      }, {}, previous.end);
      if (JSON.parse((await live(bench.page))[0]).outcome) break;
    }
    await bench.page.evaluate(text => localStorage.setItem("cl.save.sixday67", text), bestSave);
    const savedBench = new URL(base);
    savedBench.search = "scenario=sixday67&resume=1&story=0";
    await bench.page.goto(savedBench.href, { waitUntil: "domcontentloaded" });
    await bench.page.waitForSelector("#open-replay", { visible: true });
    console.log(`sixday67 sampled AI phase lengths: ${phaseSizes.join(", ")}`);
    const timings = [];
    for (let trial = 0; trial < 5; trial++) {
      if (trial === 0) {
        const began = performance.now();
        await bench.page.click("#open-replay");
        await bench.page.waitForSelector("#replay-next:enabled");
        console.log(`sixday67 replay opened in ${Math.round(performance.now() - began)} ms`);
      }
      await seek(bench.page, total);
      const began = performance.now();
      await bench.page.click("#replay-back");
      await bench.page.waitForFunction(pos => Number(document.querySelector("#replay-seek")?.value) === pos &&
        !document.querySelector("#replay-exit")?.disabled, {}, total - 1);
      timings.push(Math.round(performance.now() - began));
    }
    console.log(`sixday67 AI actions: ${total}; rewind browser timings in ms: ${timings.join(", ")}`);
    await bench.ctx.close();
  }
  assert.deepEqual(errors, []);
  console.log("replay e2e: AI, reload, hotseat and byte-identical live state OK");
} finally {
  await browser.close();
}
