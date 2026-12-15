// Draws the same PDF with papyr and with pdf.js in two columns, page by page,
// with a running clock over each, so the difference in speed can be seen.
// Served by scripts/serve.mjs, like the compare page.

const PDFJS = new URL("../../../spike/ref-js/node_modules/pdfjs-dist/", import.meta.url).href;
const $ = (id) => document.getElementById(id);
const params = new URLSearchParams(location.search);
const TIMEOUT_MS = 20000;

let pdfjs;
let papyr;
try {
  [pdfjs, papyr] = await Promise.all([import(`${PDFJS}build/pdf.mjs`), import("../dist/index.js")]);
} catch (e) {
  $("env").textContent = `Could not load an engine: ${e.message}. Build papyr (npm run build) and run npm ci in spike/ref-js.`;
  throw e;
}
pdfjs.GlobalWorkerOptions.workerSrc = `${PDFJS}build/pdf.worker.mjs`;
const papyrVersion = (await (await fetch("../package.json")).json()).version;
$("env").textContent = `papyr ${papyrVersion} · pdf.js ${pdfjs.version} · ${navigator.hardwareConcurrency} cores · keep this tab in front while it runs: a hidden tab is slowed down.`;
document.querySelector('#lane-papyr [data-role="version"]').textContent = papyrVersion;

// ---------------------------------------------------------------- memory

// Chrome measures the memory of a page and its workers when the page is
// cross-origin isolated, which scripts/serve.mjs arranges. It answers at its
// next garbage collection, which can take a minute; Chrome started with
// --enable-blink-features=ForceEagerMeasureMemory (scripts/race.mjs does
// that) answers at once.
const canMeasure = crossOriginIsolated && typeof performance.measureUserAgentSpecificMemory === "function";
const quickMemory =
  canMeasure &&
  (await Promise.race([
    performance.measureUserAgentSpecificMemory().then(
      () => true,
      () => false,
    ),
    new Promise((r) => setTimeout(() => r(false), 1500)),
  ]));
$("memory").checked = canMeasure;
$("memory").disabled = !canMeasure;
if (!canMeasure) $("memory-label").title = "Needs Chrome, and the page served by scripts/serve.mjs";
$("memory-note").textContent = !canMeasure
  ? "This browser cannot measure memory here: that needs Chrome and the page served by scripts/serve.mjs. papyr's own engine memory still shows."
  : quickMemory
    ? $("memory-note").textContent
    : `${$("memory-note").textContent} Chrome answers each measurement at its next garbage collection, which can take a minute here; node packages/papyr/scripts/race.mjs opens a Chrome that answers at once.`;
document.querySelector('#lane-pdfjs [data-role="version"]').textContent = pdfjs.version;

const MB = (b) => `${(b / 1048576).toFixed(1)} MB`;

/** The memory of the page itself and of each engine's worker, in bytes. */
async function measureMemory() {
  let timer;
  const m = await Promise.race([
    performance.measureUserAgentSpecificMemory(),
    new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error("Chrome did not answer within 90 s")), 90000);
    }),
  ]).finally(() => clearTimeout(timer));
  const out = { page: 0, papyr: 0, "pdf.js": 0 };
  for (const e of m.breakdown) {
    const a = e.attribution[0];
    const url = a?.url ?? "";
    if (a?.scope === "Window") out.page += e.bytes;
    else if (url.endsWith("/dist/worker.js")) out.papyr += e.bytes;
    else if (url.includes("pdf.worker")) out["pdf.js"] += e.bytes;
  }
  return out;
}

// ---------------------------------------------------------------- files

const choices = [];
const samples = await (await fetch("./samples.json")).json();
for (const s of samples) {
  choices.push({ name: s.path.split("/").pop(), label: `${s.path.split("/").pop()} · ${s.kind}`, url: new URL(`../../..${s.path}`, import.meta.url).href });
}
function fillSelect(selected) {
  $("file").replaceChildren(...choices.map((c, i) => new Option(c.label, String(i), false, i === selected)));
}
const wanted = choices.findIndex((c) => c.name === params.get("file"));
fillSelect(wanted >= 0 ? wanted : 0);

$("add").addEventListener("change", async (e) => {
  const f = e.target.files?.[0];
  if (!f) return;
  const bytes = new Uint8Array(await f.arrayBuffer());
  choices.push({ name: f.name, label: `${f.name} · yours`, bytes });
  fillSelect(choices.length - 1);
  e.target.value = "";
});

async function bytesOf(choice) {
  if (choice.bytes) return choice.bytes;
  const res = await fetch(choice.url);
  if (!res.ok) throw new Error(`could not fetch ${choice.name}: HTTP ${res.status}. Run scripts/fetch_corpus.sh.`);
  return new Uint8Array(await res.arrayBuffer());
}

// ---------------------------------------------------------------- lanes

const describe = (e) => `${e?.name ?? "Error"}: ${e?.message ?? e}`;
const ms = (v) => (v < 10 ? `${v.toFixed(1)} ms` : v < 10000 ? `${Math.round(v).toLocaleString("en")} ms` : `${(v / 1000).toFixed(1)} s`);

function withTimeout(promise, timeoutMs, onTimeout) {
  let timer;
  return Promise.race([
    promise.finally(() => clearTimeout(timer)),
    new Promise((_, reject) => {
      timer = setTimeout(() => {
        onTimeout?.();
        const e = new Error(`took longer than ${timeoutMs} ms`);
        e.name = "Timeout";
        reject(e);
      }, timeoutMs);
    }),
  ]);
}

class Lane {
  constructor(el) {
    this.el = el;
    this.engine = el.dataset.engine;
    this.clock = el.querySelector('[data-role="clock"]');
    this.statusEl = el.querySelector('[data-role="status"]');
    this.facts = el.querySelector('[data-role="facts"]');
    this.memory = el.querySelector('[data-role="memory"]');
    this.pages = el.querySelector('[data-role="pages"]');
  }

  reset(waiting) {
    this.el.classList.remove("winner");
    this.memory.replaceChildren();
    this.engineMemory = 0;
    this.openFailed = false;
    this.start = null;
    this.end = null;
    this.clock.textContent = "0 ms";
    this.facts.replaceChildren();
    this.pages.replaceChildren();
    this.pages.scrollTop = 0;
    this.status(waiting ? "Waiting for its turn" : "Starting…");
  }

  /** Shows `parts`, `[label, bytes]` pairs, and their sum; or a message. */
  showMemory(parts, note) {
    this.memory.replaceChildren("memory: ");
    if (typeof parts === "string") {
      const span = document.createElement("span");
      span.textContent = parts;
      if (note === "bad") span.className = "bad";
      this.memory.append(span);
      return;
    }
    for (const [i, [label, bytes]] of parts.entries()) {
      if (i) this.memory.append(" + ");
      const b = document.createElement("b");
      b.textContent = MB(bytes);
      this.memory.append(`${label} `, b);
    }
    if (parts.length > 1) {
      const b = document.createElement("b");
      b.textContent = MB(parts.reduce((a, [, v]) => a + v, 0));
      this.memory.append(" = ", b);
    }
    if (note) this.memory.append(` ${note}`);
  }

  status(text, bad = false) {
    this.statusEl.textContent = text;
    this.statusEl.classList.toggle("bad", bad);
  }

  elapsed() {
    return this.start == null ? 0 : (this.end ?? performance.now()) - this.start;
  }

  setFacts(parts) {
    this.facts.replaceChildren();
    for (const [i, [label, value]] of parts.entries()) {
      if (i) this.facts.append(" · ");
      const b = document.createElement("b");
      b.textContent = value;
      this.facts.append(`${label} `, b);
    }
  }

  makeSlots(count) {
    this.slots = [];
    for (let n = 1; n <= count; n++) {
      const slot = document.createElement("div");
      slot.className = "slot";
      const wait = document.createElement("div");
      wait.className = "wait";
      wait.textContent = `Page ${n}`;
      slot.append(wait);
      this.pages.append(slot);
      this.slots.push(slot);
    }
    if (!count) {
      const p = document.createElement("p");
      p.className = "message";
      p.textContent = "This file has no pages.";
      this.pages.append(p);
    }
  }

  // After the first page, every empty slot takes its shape, so the column
  // does not jump as pages arrive.
  setAspect(width, height) {
    for (const s of this.slots) if (!s.classList.contains("drawn")) s.style.aspectRatio = `${width} / ${height}`;
  }

  pageStarted(n) {
    this.slots[n - 1]?.classList.add("busy");
  }

  pageDrawn(n, canvas, took) {
    const slot = this.slots[n - 1];
    slot.classList.remove("busy");
    slot.classList.add("drawn");
    slot.style.aspectRatio = "";
    const tag = document.createElement("span");
    tag.className = "tag";
    tag.textContent = `${n} · ${ms(took)}`;
    slot.replaceChildren(canvas, tag);
  }

  pageFailed(n, error) {
    const slot = this.slots[n - 1];
    slot.classList.remove("busy");
    slot.classList.add("failed");
    slot.querySelector(".wait").textContent = `Page ${n} failed: ${describe(error)}`;
  }
}

const lanes = { papyr: new Lane($("lane-papyr")), "pdf.js": new Lane($("lane-pdfjs")) };

// One clock loop for both lanes.
function tick() {
  for (const lane of Object.values(lanes)) if (lane.start != null) lane.clock.textContent = ms(lane.elapsed());
  if (racing) requestAnimationFrame(tick);
}

// ---------------------------------------------------------------- engines

// Each runner opens the file, then draws its pages in order into fresh
// canvases. `isCurrent` turns false when a newer race starts.
async function runPapyr(lane, bytes, opts, isCurrent) {
  lane.start = performance.now();
  lane.status("Opening…");
  let doc;
  try {
    doc = await papyr.openDocument(bytes.slice(), { timeoutMs: TIMEOUT_MS });
  } catch (e) {
    return lane.finish({ error: e });
  }
  opts.track(() => doc.destroy());
  const opened = performance.now() - lane.start;
  const count = Math.min(doc.pageCount, opts.maxPages);
  lane.makeSlots(count);
  let firstPage = null;
  let failed = 0;
  for (let n = 1; n <= count && isCurrent(); n++) {
    lane.status(`Drawing page ${n} of ${count}${count < doc.pageCount ? ` (file has ${doc.pageCount})` : ""}`);
    lane.pageStarted(n);
    const t = performance.now();
    const canvas = document.createElement("canvas");
    try {
      await doc.renderToCanvas(n, canvas, { scale: opts.scale });
      if (!isCurrent()) break;
      lane.pageDrawn(n, canvas, performance.now() - t);
      if (n === 1) {
        firstPage = performance.now() - lane.start;
        lane.setAspect(canvas.width, canvas.height);
      }
    } catch (e) {
      failed++;
      lane.pageFailed(n, e);
    }
    // The engine's WebAssembly memory never shrinks, so this is also its peak.
    lane.engineMemory = doc.engineMemoryBytes;
    lane.showMemory([["engine", lane.engineMemory]], "(live)");
    await nextFrame();
  }
  return lane.finish({ opened, firstPage, count, failed, isCurrent });
}

async function runPdfjs(lane, bytes, opts, isCurrent) {
  lane.start = performance.now();
  lane.status("Opening…");
  const task = pdfjs.getDocument({
    data: bytes.slice(),
    cMapUrl: `${PDFJS}cmaps/`,
    cMapPacked: true,
    standardFontDataUrl: `${PDFJS}standard_fonts/`,
    wasmUrl: `${PDFJS}wasm/`,
    iccUrl: `${PDFJS}iccs/`,
    verbosity: 0,
  });
  opts.track(() => task.destroy());
  let doc;
  try {
    doc = await withTimeout(task.promise, TIMEOUT_MS);
  } catch (e) {
    return lane.finish({ error: e });
  }
  const opened = performance.now() - lane.start;
  const count = Math.min(doc.numPages, opts.maxPages);
  lane.makeSlots(count);
  let firstPage = null;
  let failed = 0;
  for (let n = 1; n <= count && isCurrent(); n++) {
    lane.status(`Drawing page ${n} of ${count}${count < doc.numPages ? ` (file has ${doc.numPages})` : ""}`);
    lane.pageStarted(n);
    const t = performance.now();
    const canvas = document.createElement("canvas");
    try {
      const page = await withTimeout(doc.getPage(n), TIMEOUT_MS);
      const viewport = page.getViewport({ scale: opts.scale });
      canvas.width = Math.ceil(viewport.width);
      canvas.height = Math.ceil(viewport.height);
      const rendering = page.render({ canvasContext: canvas.getContext("2d"), viewport });
      await withTimeout(rendering.promise, TIMEOUT_MS, () => rendering.cancel());
      if (!isCurrent()) break;
      lane.pageDrawn(n, canvas, performance.now() - t);
      if (n === 1) {
        firstPage = performance.now() - lane.start;
        lane.setAspect(canvas.width, canvas.height);
      }
    } catch (e) {
      failed++;
      lane.pageFailed(n, e);
    }
    await nextFrame();
  }
  return lane.finish({ opened, firstPage, count, failed, isCurrent });
}

// Gives the browser a turn to paint each page as it lands, for both engines
// alike. A timer, not an animation frame: a page in the background gets
// almost no frames, which would stall both engines alike.
const nextFrame = () => new Promise((r) => setTimeout(r, 0));

Lane.prototype.finish = function ({ error, opened, firstPage, count, failed, isCurrent }) {
  this.end = performance.now();
  this.clock.textContent = ms(this.elapsed());
  if (error) {
    this.openFailed = true;
    this.status(`Could not open the file. ${describe(error)}`, true);
    const p = document.createElement("p");
    p.className = "message";
    p.textContent = "Nothing to show.";
    this.pages.replaceChildren(p);
    return { ok: false, total: this.elapsed() };
  }
  if (isCurrent && !isCurrent()) return { ok: false, total: this.elapsed() };
  this.status(failed ? `Done, but ${failed} of ${count} pages failed` : `Done: ${count} ${count === 1 ? "page" : "pages"}`, failed > 0);
  const facts = [["opened in", ms(opened)]];
  if (firstPage != null) facts.push(["first page on screen at", ms(firstPage)]);
  facts.push(["all pages at", ms(this.elapsed())]);
  this.setFacts(facts);
  return { ok: failed === 0, total: this.elapsed() };
};

// ---------------------------------------------------------------- racing

let racing = false;
let hidden = false;
document.addEventListener("visibilitychange", () => {
  if (racing && document.hidden) hidden = true;
});
let raceId = 0;
let turnsStartWith = "papyr";
let cleanups = [];

async function race() {
  const id = ++raceId;
  const isCurrent = () => id === raceId;
  for (const c of cleanups) {
    try {
      c();
    } catch {}
  }
  cleanups = [];
  const choice = choices[Number($("file").value)];
  const mode = $("mode").value;
  const opts = {
    scale: Number($("scale").value),
    maxPages: Number($("maxPages").value),
    track: (fn) => cleanups.push(fn),
  };
  const order = mode === "turns" ? [turnsStartWith, turnsStartWith === "papyr" ? "pdf.js" : "papyr"] : ["papyr", "pdf.js"];
  if (mode === "turns") turnsStartWith = order[1];
  lanes.papyr.reset(mode === "turns" && order[0] !== "papyr");
  lanes["pdf.js"].reset(mode === "turns" && order[0] !== "pdf.js");

  let bytes;
  try {
    bytes = await bytesOf(choice);
  } catch (e) {
    for (const lane of Object.values(lanes)) lane.status(describe(e), true);
    return;
  }
  if (!isCurrent()) return;
  $("start").textContent = "Start again";
  const run = (engine) => (engine === "papyr" ? runPapyr : runPdfjs)(lanes[engine], bytes, opts, isCurrent);

  racing = true;
  hidden = document.hidden;
  requestAnimationFrame(tick);
  const measuring = canMeasure && $("memory").checked;
  const pageGrowth = {};
  let results;
  let failedMeasuring = null;
  const snap = async (lane) => {
    lane?.status("Measuring memory…");
    // A measurement taken while a worker is shutting down, as papyr's does
    // after a file fails to open, can wait forever in Chrome.
    await new Promise((r) => setTimeout(r, 500));
    try {
      return await measureMemory();
    } catch (e) {
      failedMeasuring = e;
      return null;
    }
  };
  let sharedGrowth = null;
  if (mode === "together") {
    const before = measuring ? await snap() : null;
    if (!isCurrent()) return;
    results = await Promise.all(order.map(run));
    sharedGrowth = before;
  } else {
    results = [];
    for (const engine of order) {
      if (!isCurrent()) return;
      // Measured either side of each engine's turn, the page's growth is
      // what that engine keeps on the page: pdf.js holds its fonts and
      // drawing commands there, papyr only the pages it was handed.
      const before = measuring ? await snap(lanes[engine]) : null;
      if (!isCurrent()) return;
      results.push(await run(engine));
      if (!isCurrent()) return;
      const status = lanes[engine].statusEl.textContent;
      const after = before ? await snap(lanes[engine]) : null;
      lanes[engine].statusEl.textContent = status;
      if (before && after) pageGrowth[engine] = Math.max(0, after.page - before.page);
    }
  }
  if (!isCurrent()) return;
  racing = false;

  if (measuring) {
    for (const lane of Object.values(lanes)) if (lane.start != null) lane.showMemory("measuring… (Chrome answers at its next garbage collection)");
    const m = await snap();
    if (!isCurrent()) return;
    const together = sharedGrowth && m ? Math.max(0, m.page - sharedGrowth.page) : null;
    for (const [engine, lane] of Object.entries(lanes)) {
      if (!m) {
        lane.showMemory(`not measured: ${failedMeasuring?.message ?? "no answer"}`, "bad");
        continue;
      }
      if (lane.openFailed) {
        lane.showMemory("none held: the file did not open");
        continue;
      }
      const parts = [];
      if (engine === "papyr") parts.push(["engine", lane.engineMemory]);
      parts.push(["worker", m[engine]]);
      if (engine in pageGrowth) parts.push(["on the page", pageGrowth[engine]]);
      lane.showMemory(parts, together != null ? `(and the page grew ${MB(together)} for both engines together; “One, then the other” splits it)` : "");
    }
  }

  const done = order.map((engine, i) => ({ engine, ...results[i] })).filter((r) => r.ok);
  if (hidden) {
    // The browser slows a hidden page's timers, and pdf.js draws in many
    // small timed steps, so the times say nothing about the engines.
    for (const lane of Object.values(lanes)) {
      const warn = document.createElement("div");
      warn.className = "bad";
      warn.textContent = "This tab was hidden while drawing, which slows pdf.js far more than papyr. Start again with the tab in front.";
      lane.facts.append(warn);
    }
  } else if (done.length) {
    const best = done.reduce((a, b) => (b.total < a.total ? b : a));
    const other = done.find((r) => r !== best);
    const lane = lanes[best.engine];
    lane.el.classList.add("winner");
    const badge = document.createElement("span");
    badge.className = "badge";
    badge.textContent = other ? `${(other.total / best.total).toFixed(1)}× faster` : "only one to finish";
    lane.facts.append(badge);
  }
}

$("start").addEventListener("click", race);
$("start").disabled = false;

// ---------------------------------------------------------------- scrolling

let mirroring = false;
for (const [a, b] of [
  [lanes.papyr.pages, lanes["pdf.js"].pages],
  [lanes["pdf.js"].pages, lanes.papyr.pages],
]) {
  a.addEventListener("scroll", () => {
    if (!$("sync").checked || mirroring) return;
    mirroring = true;
    const range = a.scrollHeight - a.clientHeight;
    b.scrollTop = range > 0 ? (a.scrollTop / range) * (b.scrollHeight - b.clientHeight) : 0;
    requestAnimationFrame(() => (mirroring = false));
  });
}

if (params.has("auto")) race();
