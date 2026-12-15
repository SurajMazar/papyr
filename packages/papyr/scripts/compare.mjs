// Runs the compare page (compare/) in Chrome with eager memory measurement,
// saves the results as JSON and prints a summary table.
// usage: node scripts/compare.mjs [--headed] [--scale 1.5] [--pages 30] [--only a.pdf,b.pdf] [--out file.json]
//
// --process-memory measures memory another way: each engine renders each file
// alone in a fresh Chrome, and the script samples the resident memory of all
// of Chrome's processes. That counts what the in-page measurement cannot:
// decoded images and canvas pixels, which live in the browser's own memory.
// Needs: npm run build here, npm ci in spike/ref-js, scripts/fetch_corpus.sh at the root.
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { chromium } from "@playwright/test";

const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 ? args[i + 1] : fallback;
};
const root = new URL("../../..", import.meta.url).pathname;
const port = await new Promise((resolve) => {
  const s = createServer().listen(0, "127.0.0.1", () => {
    const { port } = s.address();
    s.close(() => resolve(port));
  });
});
const server = spawn(process.execPath, [new URL("./serve.mjs", import.meta.url).pathname, String(port)], { stdio: "ignore" });
await new Promise((r) => setTimeout(r, 500));

if (args.includes("--process-memory")) {
  try {
    await processMemory();
  } finally {
    server.kill();
  }
  process.exit(0);
}

const query = new URLSearchParams({ auto: "", scale: opt("scale", "1.5"), pages: opt("pages", "Infinity") });
if (opt("only")) query.set("only", opt("only"));
const browser = await chromium.launch({ channel: "chrome", headless: !args.includes("--headed"), args: ["--enable-blink-features=ForceEagerMeasureMemory"] });
try {
  const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
  await page.goto(`http://127.0.0.1:${port}/packages/papyr/compare/?${query}`);
  let last = "";
  for (;;) {
    const done = await page.evaluate(() => window.compareResult ?? null);
    if (done) break;
    const status = await page.locator("#status").innerText();
    if (status !== last) process.stderr.write(`\r${status.slice(0, 110).padEnd(110)}`);
    last = status;
    await page.waitForTimeout(1000);
  }
  process.stderr.write("\n");
  const result = await page.evaluate(() => window.compareResult);
  const out = opt("out", `${root}results/compare-${result.when.slice(0, 10)}.json`);
  mkdirSync(new URL(".", `file://${out}`).pathname, { recursive: true });
  writeFileSync(out, `${JSON.stringify(result, null, 2)}\n`);

  const ms = (v) => (v == null ? "–" : v < 10 ? v.toFixed(1) : String(Math.round(v)));
  const mb = (v) => (v == null ? "–" : (v / 1048576).toFixed(1));
  const med = (xs) => (xs.length ? [...xs].sort((a, b) => a - b)[xs.length >> 1] : null);
  const err = (r) => (!r.ok ? "no open" : r.failedPages ? `${r.failedPages} failed${r.timeouts ? ` (${r.timeouts} timeout)` : ""}` : "");
  console.log(`papyr ${result.papyr} vs pdf.js ${result.pdfjs}, ${result.browser}, scale ${result.settings.scale}`);
  console.log("| File | Pages | Open ms (papyr / pdf.js) | Median page ms | All pages ms | Memory MB | Errors papyr / pdf.js |");
  console.log("|---|---|---|---|---|---|---|");
  for (const f of result.files) {
    if (f.fetchError) {
      console.log(`| ${f.name} | – | – | – | – | – | ${f.fetchError} |`);
      continue;
    }
    const p = f.papyr;
    const j = f.pdfjs;
    console.log(
      `| ${f.name} | ${p.pages || j.pages} | ${ms(p.openMs)} / ${ms(j.openMs)} | ${ms(med(p.pageMs.slice(1)))} / ${ms(med(j.pageMs.slice(1)))} | ${ms(p.rendered ? p.totalMs : null)} / ${ms(j.rendered ? j.totalMs : null)} | ${mb(p.memory?.total)} / ${mb(j.memory?.total)} | ${err(p) || "–"} / ${err(j) || "–"} |`,
    );
  }
  console.log(`saved ${out}`);
} finally {
  await browser.close();
  server.kill();
}

/** Resident memory, in bytes, of every process under `root`. */
function treeRss(root, skip) {
  const rows = execFileSync("ps", ["-A", "-o", "pid=,ppid=,rss="]).toString().trim().split("\n").map((l) => l.trim().split(/\s+/).map(Number));
  const children = new Map();
  for (const [pid, ppid] of rows) children.set(ppid, [...(children.get(ppid) ?? []), pid]);
  const rss = new Map(rows.map(([pid, , kb]) => [pid, kb * 1024]));
  let total = 0;
  const stack = [...(children.get(root) ?? [])].filter((p) => p !== skip);
  while (stack.length) {
    const pid = stack.pop();
    total += rss.get(pid) ?? 0;
    stack.push(...(children.get(pid) ?? []));
  }
  return total;
}

async function processMemory() {
  const samples = JSON.parse(execFileSync("cat", [new URL("../compare/samples.json", import.meta.url).pathname]).toString());
  const only = opt("only")?.split(",");
  const names = samples.map((s) => s.path.split("/").pop()).filter((n) => !only || only.includes(n));
  const rows = [];
  for (const name of names) {
    const row = { name };
    for (const engine of ["papyr", "pdf.js"]) {
      const browser = await chromium.launch({ channel: "chrome", headless: !args.includes("--headed") });
      try {
        const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
        const q = new URLSearchParams({ only: name, engine, warm: "0", scale: opt("scale", "1.5"), pages: opt("pages", "Infinity") });
        await page.goto(`http://127.0.0.1:${port}/packages/papyr/compare/?${q}`);
        await page.waitForFunction(() => /ready/.test(document.getElementById("status").textContent));
        await page.locator("#memory").uncheck({ force: true }).catch(() => {});
        await page.waitForTimeout(500);
        const base = treeRss(process.pid, server.pid);
        let peak = base;
        const timer = setInterval(() => {
          peak = Math.max(peak, treeRss(process.pid, server.pid));
        }, 50);
        await page.click("#run");
        await page.waitForFunction(() => window.compareResult, null, { timeout: 600_000 });
        clearInterval(timer);
        peak = Math.max(peak, treeRss(process.pid, server.pid));
        const r = await page.evaluate(() => window.compareResult.files[0]);
        const er = engine === "papyr" ? r.papyr : r.pdfjs;
        row[engine] = { peakGrowth: peak - base, ok: er.ok, rendered: er.rendered };
      } finally {
        await browser.close();
      }
      process.stderr.write(`\r${name} ${engine} done`.padEnd(80));
    }
    rows.push(row);
  }
  process.stderr.write("\n");
  const mb = (v) => (v / 1048576).toFixed(0);
  console.log("Peak growth in Chrome's resident memory while one engine renders one file (MB)");
  console.log("| File | papyr | pdf.js |");
  console.log("|---|---|---|");
  for (const r of rows) {
    const cell = (e) => (r[e].ok ? mb(r[e].peakGrowth) : `${mb(r[e].peakGrowth)} (did not open)`);
    console.log(`| ${r.name} | ${cell("papyr")} | ${cell("pdf.js")} |`);
  }
  const out = opt("out", `${root}results/compare-process-memory-${new Date().toISOString().slice(0, 10)}.json`);
  writeFileSync(out, `${JSON.stringify(rows, null, 2)}\n`);
  console.log(`saved ${out}`);
}
