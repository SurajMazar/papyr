// Runs bench/index.html in a browser for each file given, and prints a table.
// usage: node bench/run.mjs [--browser chromium|firefox|webkit] [--channel chrome] <pdf path from repo root>...
import { chromium, firefox, webkit } from "@playwright/test";

const args = process.argv.slice(2);
const take = (flag) => { const i = args.indexOf(flag); return i < 0 ? undefined : args.splice(i, 2)[1]; };
const engine = { chromium, firefox, webkit }[take("--browser") ?? "chromium"];
const channel = take("--channel");
const base = take("--base") ?? "http://127.0.0.1:8737";
const dist = take("--dist") ?? "dist";
const browser = await engine.launch({ channel });
const ms = (x) => (Number.isFinite(x) ? x.toFixed(0) : "-").padStart(6);
console.log("file                              engine   open  first  later(median)  total  pages");
for (const file of args) {
  const page = await browser.newPage();
  page.on("pageerror", (e) => console.error(`${file}: ${e.message}`));
  await page.goto(`${base}/packages/papyr/bench/?dist=${dist}&file=/${file}`);
  const r = await page.waitForFunction(() => window.benchResult, null, { timeout: 300_000 }).then((h) => h.jsonValue());
  for (const [name, x] of [["papyr", r.papyrWarm], ["pdf.js", r.pdfjsWarm]]) {
    console.log(`${file.split("/").pop().padEnd(32)} ${name.padEnd(7)} ${ms(x.open)} ${ms(x.first)} ${ms(x.rest)}        ${ms(x.total)} ${String(x.pages).padStart(5)}`);
  }
  await page.close();
}
await browser.close();
