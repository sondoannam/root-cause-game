#!/usr/bin/env node
// Headless-browser smoke test of the web build (feature p0-walk-web).
// Opens the built site, clicks New run on the title screen, types a seed code
// in the role picker, picks a role, checks the close-up board is drawn, then
// the whole floor on a window too short for it, switches to the letters look
// (a character a tile), checks the player is drawn, presses `l`, checks the player moved, checks the mouse describes the
// tile under it, and saves screenshots.
//
// Needs playwright-core (no bundled browser) and a Chrome or Chromium binary:
//   CHROME_PATH=/usr/bin/google-chrome node scripts/web-smoke.cjs http://127.0.0.1:8080/ out/
// CI runs it in the `web` job and uploads the screenshots as an artifact.
"use strict";

const { chromium } = require("playwright-core");
const fs = require("fs");
const path = require("path");

async function playerColumn(page) {
  // Ratzilla's DOM backend draws one <pre> per row; find the row with '@'.
  return page.evaluate(() => {
    const rows = Array.from(document.querySelectorAll("pre")).map((p) => p.textContent);
    const y = rows.findIndex((r) => r.includes("@"));
    return y < 0 ? null : { y, x: rows[y].indexOf("@"), rows: rows.length };
  });
}

(async () => {
  const [url = "http://127.0.0.1:8080/", outDir = "web-smoke"] = process.argv.slice(2);
  fs.mkdirSync(outDir, { recursive: true });
  const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, headless: true });
  const page = await browser.newPage({ viewport: { width: 1100, height: 520 } });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => console.log(`[console.${m.type()}] ${m.text()}`));
  await page.goto(url);
  try {
    // The title screen comes first (feature p45-title): a click on New run,
    // which checks the menu works by mouse in a browser.
    await page.waitForFunction(() => document.body.innerText.includes("New run"), null, { timeout: 15000 });
    await page.screenshot({ path: path.join(outDir, "0-title.png") });
    // Cell to pixel the way the game reads it back: through the grid's own
    // box, its rows and its columns.
    const newRun = await page.evaluate(() => {
      const grid = document.getElementById("grid");
      const rows = Array.from(grid.querySelectorAll("pre"));
      const y = rows.findIndex((p) => p.textContent.includes("New run"));
      const cols = rows[y].textContent.length;
      const x = rows[y].textContent.indexOf("New run") + 2;
      const r = grid.getBoundingClientRect();
      return {
        x: r.left + ((x + 0.5) * r.width) / cols,
        y: r.top + ((y + 0.5) * r.height) / rows.length,
        cell: [x, y],
        grid: [cols, rows.length, r.left, r.top, r.width, r.height],
      };
    });
    console.log("clicking New run at", JSON.stringify(newRun));
    await page.mouse.move(newRun.x, newRun.y);
    await page.mouse.down();
    await page.mouse.up();
    // Then the role picker (feature p4-roles); 2 picks Backend.
    await page.waitForFunction(() => document.body.innerText.includes("Who are you"), null, { timeout: 15000 });
    await page.screenshot({ path: path.join(outDir, "0-roles.png") });
    // A seed code typed in the picker (feature p5-seeds), a slip taken back
    // by Backspace.
    await page.keyboard.press("s");
    await page.keyboard.type("kq3m-7xtx");
    await page.keyboard.press("Backspace");
    await page.keyboard.type("a");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.body.innerText.includes("Seed set: KQ3M-7XTA"), null, { timeout: 15000 });
    await page.keyboard.press("2");
    // A first-time player is offered staging (feature p6-staging); s skips
    // it to depth 1.
    await page.waitForFunction(() => document.body.innerText.includes("skips to depth"), null, { timeout: 15000 });
    await page.screenshot({ path: path.join(outDir, "0-staging.png") });
    await page.keyboard.press("s");
    // A tall enough window shows the close-up board: half-block pixels
    // (feature p7-closeup-map).
    await page.waitForFunction(() => document.body.innerText.includes("turn 0") && document.body.innerText.includes("\u2580"), null, { timeout: 15000 });
    await page.screenshot({ path: path.join(outDir, "1-closeup.png") });
    // Below 24 rows (the cells are about 19 px tall) the board shows the
    // whole floor (feature p7-overview).
    await page.setViewportSize({ width: 1100, height: 430 });
    // Wait for the grid to be rebuilt at the new size before reading it.
    await page.waitForFunction(() => document.querySelectorAll("#grid pre").length < 24, null, { timeout: 15000 });
    await page.waitForFunction(() => document.body.innerText.includes("\u2580"), null, { timeout: 15000 });
    await page.screenshot({ path: path.join(outDir, "1-overview.png") });
    // The letters look draws a character a tile, where the player is `@`:
    // o opens the options, Look is the fourth, Right picks the next look.
    await page.keyboard.press("o");
    for (let i = 0; i < 3; i++) await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Escape");
    // The options screen has its own "@ you" sample, so wait for it to close
    // as well as for the player to show.
    await page.waitForFunction(() => {
      const text = document.body.innerText;
      return text.includes("@") && !text.includes("@ you");
    }, null, { timeout: 15000 });
  } catch (e) {
    await page.screenshot({ path: path.join(outDir, "0-failure.png") });
    const text = await page.evaluate(() => document.body.innerText.slice(0, 1500));
    console.error(`no player on the page after 15 s; page errors: ${JSON.stringify(errors)}`);
    console.error(`page text:\n${text}`);
    throw e;
  }
  const before = await playerColumn(page);
  await page.screenshot({ path: path.join(outDir, "1-start.png") });

  await page.keyboard.press("l");
  await page.waitForFunction(
    (x) => {
      const row = Array.from(document.querySelectorAll("pre")).find((p) => p.textContent.includes("@"));
      return row && row.textContent.indexOf("@") !== x;
    },
    before.x,
    { timeout: 5000 },
  );
  const after = await playerColumn(page);
  await page.screenshot({ path: path.join(outDir, "2-after-l.png") });
  const status = await page.evaluate(() => document.body.innerText.includes("turn 1"));

  // Keys must still work after the window is resized (Ratzilla rebuilds its
  // grid on resize).
  await page.setViewportSize({ width: 900, height: 420 });
  await page.waitForTimeout(300);
  await page.waitForFunction(() => document.querySelectorAll("#grid pre").length < 24, null, { timeout: 15000 });
  await page.keyboard.press("h");
  await page.waitForFunction(() => document.body.innerText.includes("turn 2"), null, { timeout: 5000 });
  await page.screenshot({ path: path.join(outDir, "3-after-resize-and-h.png") });

  // The mouse over the player says so in the log (feature p3-inspect-mouse).
  const at = await page.evaluate(() => {
    const rows = Array.from(document.querySelectorAll("pre"));
    const row = rows.find((p) => p.textContent.includes("@"));
    const r = row.getBoundingClientRect();
    const x = row.textContent.indexOf("@");
    return { x: r.left + ((x + 0.5) * r.width) / row.textContent.length, y: r.top + r.height / 2 };
  });
  // Any description shows the hover works; the exact tile depends on where
  // the font puts the cell edges, so a near miss on a neighbour still counts.
  await page.mouse.move(at.x, at.y);
  try {
    await page.waitForFunction(() => document.body.innerText.includes("» "), null, { timeout: 5000 });
  } catch (e) {
    console.error("no hover description; mouse at", at, "page text:\n" + (await page.evaluate(() => document.body.innerText)));
    throw e;
  }
  await page.screenshot({ path: path.join(outDir, "4-mouse-over-player.png") });
  await browser.close();

  console.log(`rows ${before.rows}; @ moved from (${before.x},${before.y}) to (${after.x},${after.y}); turn 1 shown: ${status}; keys still work after a resize; the mouse describes a tile`);
  if (errors.length) {
    console.error("page errors:\n" + errors.join("\n"));
    process.exit(1);
  }
  if (after.x !== before.x + 1 || after.y !== before.y || !status) {
    console.error("expected the player to move one cell east and the turn counter to read 1");
    process.exit(1);
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
