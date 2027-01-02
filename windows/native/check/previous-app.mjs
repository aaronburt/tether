import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";

const [action, picture] = process.argv.slice(2);

async function open() {
  let last = "no window was listed";
  for (let attempt = 0; attempt < 60; attempt++) {
    try {
      const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
      const page = browser.contexts()[0]?.pages()[0];
      if (page) return page;
    } catch (error) {
      last = error.message;
    }
    await sleep(1000);
  }
  throw new Error(`could not reach the window of the previous app: ${last}`);
}

const page = await open();
await page.waitForFunction(() => document.getElementById("detail")?.textContent === "Connected · Encrypted", null, { timeout: 60000 });
if (!(await page.isChecked("#mute-popups"))) throw new Error("the previous app lost the setting that mutes pop-ups");
if (!(await page.isChecked("#autostart"))) throw new Error("the previous app no longer starts with Windows");
await page.screenshot({ path: picture });
if (action === "update") {
  await page.waitForSelector("#update:not([hidden])", { timeout: 60000 });
  await page.click("#update-install").catch(() => {});
}
process.exit(0);
