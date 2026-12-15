// Opens the side-by-side page (compare/race.html) in a Chrome window that
// answers memory measurements at once, instead of at its next garbage
// collection. Close the window to stop.
// usage: node scripts/race.mjs [--file tracemonkey.pdf]
import { chromium } from "@playwright/test";
import { spawn } from "node:child_process";
import { createServer } from "node:net";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
const file = args.includes("--file") ? args[args.indexOf("--file") + 1] : null;

const port = await new Promise((resolve) => {
  const s = createServer().listen(0, "127.0.0.1", () => {
    const { port } = s.address();
    s.close(() => resolve(port));
  });
});
const server = spawn(process.execPath, [fileURLToPath(new URL("./serve.mjs", import.meta.url)), String(port), "/"], { stdio: "ignore" });
await new Promise((r) => setTimeout(r, 500));

const browser = await chromium.launch({
  channel: "chrome",
  headless: false,
  args: ["--enable-blink-features=ForceEagerMeasureMemory"],
});
const page = await browser.newPage({ viewport: null });
const url = `http://127.0.0.1:${port}/packages/papyr/compare/race.html${file ? `?file=${encodeURIComponent(file)}` : ""}`;
await page.goto(url);
console.log(`${url}\nClose the Chrome window to stop.`);
await new Promise((r) => browser.on("disconnected", r));
server.kill();
