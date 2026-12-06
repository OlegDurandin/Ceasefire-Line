// Shared by the tactical e2e checks (tactical-historical.mjs, tactical-list.mjs):
// play the battle on the page to its result through ordinary UI orders, the
// way a beginner would — select a ready unit, fire at the first target, else
// move towards the nearest key point not yet held, else wait; «Конец фазы»
// when nobody is ready.

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const dist = (a, b) => {
  const aq = a.col, ar = a.row - (aq - (aq & 1)) / 2, bq = b.col, br = b.row - (bq - (bq & 1)) / 2;
  return (Math.abs(aq - bq) + Math.abs(ar - br) + Math.abs(aq + ar - bq - br)) / 2;
};

export function player(page, { shot = async () => {} } = {}) {
  const visible = (sel) => page.evaluate((sel) => !!document.querySelector(sel)?.getClientRects().length, sel);
  const view = () => page.evaluate(() => window.__tac.view());
  const ready = () => page.waitForFunction(() => window.__tac && !window.__tac.busy() && (window.__tac.playerToAct() || window.__tac.view().result), { timeout: 180000 });
  const settle = () => page.waitForFunction(() => !window.__tac.moving());
  // The audit of 2026-12-06: page.mouse.click sends the press and the release
  // as separate round trips; on a loaded machine more than 450 ms (LONG_PRESS_MS)
  // passed between them and the tap became a long press — the card, no order.
  // The pair goes out together, as `shortTap` in tactical-telegram.mjs.
  let cdp = null;
  async function shortClick(x, y) {
    cdp ??= await page.createCDPSession();
    await page.mouse.move(x, y);
    await Promise.all([
      cdp.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount: 1 }),
      cdp.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", buttons: 0, clickCount: 1 }),
    ]);
  }
  async function click(c, r) {
    for (let i = 0; i < 10; i++) {
      // A drag that the browser delivers slowly (a loaded machine) turns into a
      // long press and opens a card instead of panning: then «Вся карта».
      if (i === 5 && !(await page.evaluate(() => document.getElementById("btn-whole").textContent.includes("К войскам")))) {
        await page.keyboard.press("Escape");
        await page.click("#btn-whole");
        await wait(60);
      }
      await settle();
      const p = await page.evaluate((c, r) => window.__tac.at(c, r), c, r);
      const v = await page.evaluate(() => window.__tac.viewRect());
      if (p.x > v.left + 8 && p.x < v.right - 8 && p.y > v.top + 46 && p.y < v.bottom - 12) {
        await shortClick(p.x, p.y);
        await wait(35);
        await settle();
        // A press the loaded machine stretched past 450 ms opens the card (T-UI-02) instead of an order: close it and tap again.
        if (await visible("#sh-card")) {
          await page.keyboard.press("Escape");
          await settle();
          continue;
        }
        return;
      }
      const cx = (v.left + v.right) / 2, cy = (v.top + v.bottom) / 2;
      const clamp = (n, s) => Math.max(-s, Math.min(s, n));
      await page.mouse.move(cx, cy);
      await page.mouse.down();
      await page.mouse.move(cx + clamp(cx - p.x, (v.right - v.left) / 2 - 10), cy + clamp(cy - p.y, (v.bottom - v.top) / 2 - 10), { steps: 6 });
      await page.mouse.up();
    }
    const p = await page.evaluate((c, r) => window.__tac.at(c, r), c, r);
    const v = await page.evaluate(() => window.__tac.viewRect());
    await shot(`stuck-${c}-${r}`);
    throw new Error(`cannot reveal ${c},${r}: ${JSON.stringify({ p, v, hex: await page.evaluate(() => window.__tac.hexPx()) })}`);
  }
  /** Plays to the result; returns the UI steps taken. */
  async function playToResult(label) {
    let n = 0, lastTurn = 0, lastOrders = -1, stalled = 0;
    for (; n < 400; n++) {
      await ready();
      const v = await view();
      if (v.result) break;
      const orders = await page.evaluate(() => JSON.parse(window.__tac.log()).length);
      if (v.turn !== lastTurn) {
        console.log(`${label}: turn ${v.turn}, ${orders} orders`);
        lastTurn = v.turn;
      }
      stalled = orders === lastOrders ? stalled + 1 : 0;
      lastOrders = orders;
      if (stalled >= 3) {
        await shot(`${label}-stalled`);
        throw new Error(JSON.stringify({ battle: label, turn: v.turn, orders, sheet: await page.$eval("#sheet-body", (e) => e.innerText) }));
      }
      const u = v.units.find((x) => x.role === "attacker" && x.on_map && !x.activated);
      if (!u) {
        if (await visible("#act-end-phase")) await page.click("#act-end-phase");
        continue;
      }
      await click(u.col, u.row);
      await page.waitForSelector("#sh-unit", { visible: true });
      const targets = await page.evaluate((id) => window.__tac.targets(id), u.id);
      const moves = await page.evaluate((id) => window.__tac.moves(id), u.id);
      if (targets.length) {
        const e = v.units.find((x) => x.id === targets[0].id);
        await click(e.col, e.row);
        await page.waitForSelector("#act-confirm", { visible: true });
        await page.click("#act-confirm");
        continue;
      }
      // Suppressed units may only retreat, not move towards the objective.
      if (u.suppressed) {
        await page.click("#act-wait");
        continue;
      }
      const goals = v.cells.filter((c) => c.key_point && c.control !== "attacker");
      const score = (m) => Math.min(...goals.map((g) => dist(m, g)));
      if (moves.length && goals.length) {
        const best = moves.reduce((a, b) => (score(b) < score(a) ? b : a));
        if (score(best) < score(u)) {
          await click(best.col, best.row);
          await page.waitForSelector("#act-confirm", { visible: true });
          await page.click("#act-confirm");
          continue;
        }
      }
      await page.click("#act-wait");
    }
    return n;
  }
  return { visible, view, ready, settle, click, playToResult };
}
