import { execFileSync, spawn } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright-core";

const [installer, work, port] = process.argv.slice(2);
const folder = (name) => join(work, name, installer);
const packageIn = (name) => join(folder(name), readdirSync(folder(name)).find((file) => /\.(exe|msi)$/.test(file)));

const genuine = readFileSync(packageIn("new"));
const signature = readFileSync(`${packageIn("new")}.sig`, "utf8");
const altered = Buffer.concat([genuine, Buffer.from([0])]);
let offer = { version: "0.2.0", body: altered };

createServer((request, response) => {
  if (request.url === "/latest.json") {
    const platform = { url: `http://127.0.0.1:${port}/package`, signature };
    response.end(JSON.stringify({ version: offer.version, platforms: { [`windows-x86_64-${installer}`]: platform } }));
  } else {
    response.end(offer.body);
  }
}).listen(Number(port), "127.0.0.1");

const powershell = (script) => execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim();

if (installer === "nsis") {
  execFileSync(packageIn("old"), ["/S"]);
} else {
  execFileSync("msiexec", ["/i", packageIn("old"), "/qn", "/norestart"]);
}

const exe = [
  join(process.env.LOCALAPPDATA, "Tether", "tether-desktop.exe"),
  join(process.env.ProgramFiles, "Tether", "tether-desktop.exe"),
].find(existsSync);
if (!exe) throw new Error("the old version was not installed");

const installed = () => powershell(`(Get-Item '${exe}').VersionInfo.ProductVersion`);
const running = () => powershell("@(Get-Process tether-desktop -ErrorAction SilentlyContinue).Count") !== "0";

function expect(condition, message) {
  if (!condition) throw new Error(message);
}

spawn(exe, [], { detached: true, stdio: "ignore" }).unref();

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
  throw new Error(`could not reach the app window (app running: ${running()}): ${last}`);
}

async function refused(page, reason) {
  await page.click("#update-install");
  await page.waitForSelector("#problem:not([hidden])", { timeout: 120000 });
  const problem = await page.textContent("#problem");
  console.log(problem);
  expect(problem.startsWith("The update was not installed"), `unexpected message: ${problem}`);
  expect(reason.test(problem), `refused for another reason: ${problem}`);
  expect(installed().startsWith("0.1.0"), "a refused update changed the app");
  expect(running(), "the app stopped after refusing an update");
}

const page = await open();
await page.waitForSelector("#update:not([hidden])", { timeout: 60000 });

await refused(page, /signature/i);

offer = { version: "0.3.0", body: genuine };
await refused(page, /version/i);

offer = { version: "0.2.0", body: genuine };
await page.click("#update-install").catch(() => {});

for (let attempt = 0; attempt < 180; attempt++) {
  if (installed().startsWith("0.2.0") && running()) {
    console.log("updated from 0.1.0 to 0.2.0 and started again");
    powershell("Stop-Process -Name tether-desktop -Force");
    process.exit(0);
  }
  await sleep(1000);
}
throw new Error(`the app was not updated and restarted; installed version is ${installed()}`);
