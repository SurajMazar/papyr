// Renders the same PDFs with papyr and with pdf.js in this browser and
// compares their speed, memory and failures. Served by scripts/serve.mjs,
// which sets the cross-origin isolation headers memory measurement needs.
// pdf.js comes from the spike's reference harness: run `npm ci` in
// spike/ref-js first. The sample files come from scripts/fetch_corpus.sh.

const PDFJS = new URL("../../../spike/ref-js/node_modules/pdfjs-dist/", import.meta.url).href;
const $ = (id) => document.getElementById(id);
const params = new URLSearchParams(location.search);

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

const canMeasure = crossOriginIsolated && typeof performance.measureUserAgentSpecificMemory === "function";
// A browser answers a memory measurement at its next garbage collection,
// which can take 20 s or never come. Chrome started with
// --enable-blink-features=ForceEagerMeasureMemory answers at once; so does a
// run of scripts/compare.mjs. Measure by default only when it is quick here.
const quickMemory = canMeasure && (await Promise.race([performance.measureUserAgentSpecificMemory().then(() => true, () => false), new Promise((r) => setTimeout(() => r(false), 1500))]));
$("memory").checked = quickMemory;
$("memory").disabled = !canMeasure;
let memoryGaveUp = false;
const brands = navigator.userAgentData?.brands?.filter((b) => !/Not/.test(b.brand)).map((b) => `${b.brand} ${b.version}`).join(", ");
$("env").textContent = [
  `papyr ${papyrVersion}`,
  `pdf.js ${pdfjs.version}`,
  brands || navigator.userAgent,
  `${navigator.hardwareConcurrency} cores`,
  !canMeasure
    ? "memory not measurable here (needs Chrome and a cross-origin isolated page)"
    : quickMemory
      ? "memory measurable"
      : "memory measurable, but slowly here: each measurement waits for garbage collection",
].join(" · ");

// ---------------------------------------------------------------- the files

/** @type {{ id: number, name: string, kind: string, note: string, path?: string, bytes?: Uint8Array, size?: number, selected: boolean, result?: any }[]} */
const files = [];
let nextId = 1;

const samples = await (await fetch("./samples.json")).json();
for (const s of samples) {
  files.push({ id: nextId++, name: s.path.split("/").pop(), kind: s.kind, note: s.note, path: new URL(`../../..${s.path}`, import.meta.url).href, selected: true });
}

async function addFiles(list) {
  for (const f of list) {
    if (!/\.pdf$/i.test(f.name) && f.type !== "application/pdf") continue;
    const bytes = new Uint8Array(await f.arrayBuffer());
    files.push({ id: nextId++, name: f.name, kind: "Yours", note: "Added from this computer", bytes, size: bytes.length, selected: true });
  }
  draw();
}
$("files").addEventListener("change", (e) => addFiles(e.target.files));
addEventListener("dragover", (e) => {
  e.preventDefault();
  document.body.classList.add("dragging");
});
addEventListener("dragleave", (e) => {
  if (e.relatedTarget === null) document.body.classList.remove("dragging");
});
addEventListener("drop", (e) => {
  e.preventDefault();
  document.body.classList.remove("dragging");
  addFiles(e.dataTransfer.files);
});

async function bytesOf(file) {
  if (file.bytes) return file.bytes;
  const r = await fetch(file.path);
  if (!r.ok) throw new Error(`HTTP ${r.status}: run scripts/fetch_corpus.sh to download the samples`);
  const bytes = new Uint8Array(await r.arrayBuffer());
  file.size = bytes.length;
  return bytes;
}

// ---------------------------------------------------------------- measuring

/** Memory by where it lives. papyr's WebAssembly memory is not in this
 * breakdown; the papyr run adds it from the document. */
async function memorySnapshot() {
  if (memoryGaveUp) return null;
  let m;
  try {
    m = await withTimeout(performance.measureUserAgentSpecificMemory(), 30_000);
  } catch (e) {
    memoryGaveUp = true;
    console.warn("memory measurement failed", e);
    status(e?.name === "Timeout" ? "This browser did not answer a memory measurement within 30 s, so memory is left out of this run." : `Memory measurement failed (${describe(e)}), so memory is left out of this run.`);
    return null;
  }
  const out = { window: 0, papyrWorker: 0, pdfjsWorker: 0, other: 0 };
  for (const e of m.breakdown) {
    const a = e.attribution[0];
    const url = a?.url ?? "";
    if (a?.scope === "Window") out.window += e.bytes;
    else if (url.endsWith("/dist/worker.js")) out.papyrWorker += e.bytes;
    else if (url.includes("pdf.worker")) out.pdfjsWorker += e.bytes;
    else out.other += e.bytes;
  }
  return out;
}

/** A memory measurement taken while a worker is shutting down can wait
 * forever in Chrome, so give an ended worker a moment to go. */
const settleWorkers = () => new Promise((r) => setTimeout(r, 500));

function withTimeout(promise, ms, onTimeout) {
  let timer;
  return Promise.race([
    promise,
    new Promise((_, reject) => {
      timer = setTimeout(() => {
        onTimeout?.();
        const e = new Error(`took longer than ${ms / 1000} s`);
        e.name = "Timeout";
        reject(e);
      }, ms);
    }),
  ]).finally(() => clearTimeout(timer));
}

function thumbnail(canvas) {
  const width = Math.min(560, canvas.width);
  const t = document.createElement("canvas");
  t.width = width;
  t.height = Math.max(1, Math.round((canvas.height * width) / canvas.width));
  t.getContext("2d").drawImage(canvas, 0, 0, t.width, t.height);
  return t.toDataURL("image/png");
}

function newResult(engine) {
  return { engine, ok: false, pages: 0, rendered: 0, openMs: null, pageMs: [], totalMs: null, failedPages: 0, timeouts: 0, errors: [], thumb: null, memory: null };
}

const describe = (e) => `${e?.name ?? "Error"}: ${e?.message ?? e}`;

async function runPapyr(bytes, opts) {
  const r = newResult("papyr");
  const before = opts.memory ? await memorySnapshot() : null;
  const t0 = performance.now();
  let doc;
  try {
    doc = await papyr.openDocument(bytes.slice(), { timeoutMs: opts.timeoutMs });
  } catch (e) {
    r.errors.push(`open: ${describe(e)}`);
    r.timeouts += e?.name === "Timeout" ? 1 : 0;
    r.totalMs = performance.now() - t0;
    await settleWorkers();
    return r;
  }
  r.ok = true;
  r.openMs = performance.now() - t0;
  r.pages = doc.pageCount;
  const canvas = document.createElement("canvas");
  const last = Math.min(doc.pageCount, opts.maxPages);
  for (let n = 1; n <= last && !opts.stopped(); n++) {
    const t = performance.now();
    try {
      await doc.renderToCanvas(n, canvas, { scale: opts.scale });
      r.pageMs.push(performance.now() - t);
      r.rendered++;
      if (n === 1) r.thumb = thumbnail(canvas);
    } catch (e) {
      r.failedPages++;
      if (e?.name === "Timeout") r.timeouts++;
      r.errors.push(`page ${n}: ${describe(e)}`);
    }
    opts.progress();
  }
  r.totalMs = performance.now() - t0;
  r.workerRestarts = doc.workerRestarts;
  r.workerRecycles = doc.workerRecycles;
  const after = before && (await memorySnapshot());
  if (after) {
    const wasm = doc.engineMemoryBytes;
    const page = Math.max(0, after.window - before.window);
    r.memory = { total: after.papyrWorker + wasm + page, worker: after.papyrWorker, wasm, page };
  }
  doc.destroy();
  await settleWorkers();
  return r;
}

async function runPdfjs(bytes, opts) {
  const r = newResult("pdf.js");
  const before = opts.memory ? await memorySnapshot() : null;
  const t0 = performance.now();
  const task = pdfjs.getDocument({
    data: bytes.slice(),
    cMapUrl: `${PDFJS}cmaps/`,
    cMapPacked: true,
    standardFontDataUrl: `${PDFJS}standard_fonts/`,
    wasmUrl: `${PDFJS}wasm/`,
    iccUrl: `${PDFJS}iccs/`,
    verbosity: 0,
  });
  let doc;
  try {
    doc = await withTimeout(task.promise, opts.timeoutMs);
  } catch (e) {
    r.errors.push(`open: ${describe(e)}`);
    r.timeouts += e?.name === "Timeout" ? 1 : 0;
    r.totalMs = performance.now() - t0;
    await task.destroy();
    await settleWorkers();
    return r;
  }
  r.ok = true;
  r.openMs = performance.now() - t0;
  r.pages = doc.numPages;
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d");
  const last = Math.min(doc.numPages, opts.maxPages);
  for (let n = 1; n <= last && !opts.stopped(); n++) {
    const t = performance.now();
    try {
      const page = await withTimeout(doc.getPage(n), opts.timeoutMs);
      const viewport = page.getViewport({ scale: opts.scale });
      canvas.width = Math.ceil(viewport.width);
      canvas.height = Math.ceil(viewport.height);
      const rendering = page.render({ canvasContext: ctx, viewport });
      await withTimeout(rendering.promise, opts.timeoutMs, () => rendering.cancel());
      r.pageMs.push(performance.now() - t);
      r.rendered++;
      if (n === 1) r.thumb = thumbnail(canvas);
    } catch (e) {
      r.failedPages++;
      if (e?.name === "Timeout") r.timeouts++;
      r.errors.push(`page ${n}: ${describe(e)}`);
    }
    opts.progress();
  }
  r.totalMs = performance.now() - t0;
  const after = before && (await memorySnapshot());
  if (after) {
    const page = Math.max(0, after.window - before.window);
    r.memory = { total: after.pdfjsWorker + page, worker: after.pdfjsWorker, page };
  }
  await task.destroy();
  await settleWorkers();
  return r;
}

// ---------------------------------------------------------------- running

let running = false;
let stopRequested = false;
let hiddenDuringRun = false;
document.addEventListener("visibilitychange", () => {
  if (running && document.hidden) hiddenDuringRun = true;
});

async function warmUp(opts) {
  const tiny = files.find((f) => f.path && f.name === "tracemonkey.pdf") ?? files[0];
  if (!tiny) return;
  const bytes = await bytesOf(tiny);
  const quick = { ...opts, maxPages: 1, memory: false, progress() {} };
  await runPapyr(bytes, quick);
  await runPdfjs(bytes, quick);
}

async function run() {
  const chosen = files.filter((f) => f.selected);
  if (!chosen.length || running) return;
  running = true;
  stopRequested = false;
  $("run").disabled = true;
  $("stop").hidden = false;
  $("export").disabled = true;
  const opts = {
    scale: Number($("scale").value),
    maxPages: Number($("maxPages").value),
    timeoutMs: Number($("timeout").value),
    memory: $("memory").checked,
    stopped: () => stopRequested,
  };
  memoryGaveUp = false;
  hiddenDuringRun = document.hidden;
  for (const f of chosen) f.result = undefined;
  draw();
  if (params.get("warm") !== "0") {
    status("Warming up both engines…");
    await warmUp({ ...opts, stopped: () => false });
  }
  const started = performance.now();
  for (const [i, f] of chosen.entries()) {
    if (stopRequested) break;
    let bytes;
    try {
      bytes = await bytesOf(f);
    } catch (e) {
      f.result = { fetchError: e.message };
      draw();
      continue;
    }
    const pdfjsFirst = i % 2 === 1;
    const row = document.querySelector(`tr[data-id="${f.id}"]`);
    row?.classList.add("running");
    let done = 0;
    const label = (engine) => () => status(`${i + 1} of ${chosen.length}: ${f.name} with ${engine}, page ${++done}…`);
    const one = async (engine) => {
      done = 0;
      const o = { ...opts, progress: label(engine) };
      if (opts.memory) status(`${i + 1} of ${chosen.length}: ${f.name} with ${engine}, measuring memory…`);
      return engine === "papyr" ? runPapyr(bytes, o) : runPdfjs(bytes, o);
    };
    const result = { order: pdfjsFirst ? "pdf.js first" : "papyr first" };
    const only = params.get("engine");
    if (only) {
      const skipped = (engine) => ({ ...newResult(engine), skipped: true });
      result.order = `${only} only`;
      result.papyr = only === "papyr" ? await one("papyr") : skipped("papyr");
      result.pdfjs = only === "pdf.js" ? await one("pdf.js") : skipped("pdf.js");
    } else if (pdfjsFirst) {
      result.pdfjs = await one("pdf.js");
      result.papyr = await one("papyr");
    } else {
      result.papyr = await one("papyr");
      result.pdfjs = await one("pdf.js");
    }
    f.result = result;
    row?.classList.remove("running");
    draw();
  }
  const seconds = ((performance.now() - started) / 1000).toFixed(0);
  const hiddenNote = hiddenDuringRun ? " This tab was hidden for part of the run: browsers slow down hidden tabs, and pdf.js, which pauses for the browser between chunks of drawing, suffers most. Run again with the tab in front." : "";
  status((stopRequested ? `Stopped after ${seconds} s.` : `Done: ${chosen.length} files in ${seconds} s.`) + hiddenNote);
  running = false;
  $("run").disabled = false;
  $("stop").hidden = true;
  $("export").disabled = false;
  window.compareResult = exportData();
}

function status(text) {
  $("status").textContent = text;
}

$("run").addEventListener("click", run);
$("stop").addEventListener("click", () => {
  stopRequested = true;
  status("Stopping after the current page…");
});

// ---------------------------------------------------------------- drawing

const median = (xs) => {
  if (!xs.length) return null;
  const s = [...xs].sort((a, b) => a - b);
  const m = s.length >> 1;
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
};
const ms = (v) => (v == null ? "–" : v < 10 ? `${v.toFixed(1)} ms` : v < 10000 ? `${Math.round(v)} ms` : `${(v / 1000).toFixed(1)} s`);
const mb = (v) => (v == null ? "–" : `${(v / 1048576).toFixed(1)} MB`);
const kb = (v) => (v == null ? "" : v < 1048576 ? `${Math.round(v / 1024)} KB` : `${(v / 1048576).toFixed(1)} MB`);
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

/** A cell with papyr above pdf.js; the lower value is bold. */
function pair(p, j, format) {
  const pw = p != null && j != null && p < j;
  const jw = p != null && j != null && j < p;
  return `<td class="num pair-cell"><div class="p${pw ? " win" : ""}">${format(p)}</div><div class="j${jw ? " win" : ""}">${format(j)}</div></td>`;
}

function errorsCell(r) {
  if (r.fetchError) return `<td><span class="err">${esc(r.fetchError)}</span></td>`;
  const line = (x, who) => {
    if (!x || x.skipped) return "";
    if (!x.errors.length) return `<div class="ok">${who}: no errors</div>`;
    const what = !x.ok ? "could not open" : `${x.failedPages} page${x.failedPages === 1 ? "" : "s"} failed${x.timeouts ? `, ${x.timeouts} timed out` : ""}`;
    return `<div class="err">${who}: ${what}</div>`;
  };
  return `<td>${line(r.papyr, "papyr")}${line(r.pdfjs, "pdf.js")}</td>`;
}

function draw() {
  const body = $("results").querySelector("tbody");
  body.innerHTML = files
    .map((f) => {
      const r = f.result;
      const head = `<td class="sel"><input type="checkbox" data-sel="${f.id}" ${f.selected ? "checked" : ""} aria-label="Include ${esc(f.name)}"></td>
        <td><div class="name">${esc(f.name)}</div><div class="sub"><span class="kind">${esc(f.kind)}</span>${esc(f.note)}${f.size ? ` · ${kb(f.size)}` : ""}</div></td>`;
      if (!r) return `<tr data-id="${f.id}">${head}<td colspan="8" class="sub">${running && f.selected ? "waiting" : ""}</td></tr>`;
      if (r.fetchError) return `<tr data-id="${f.id}">${head}<td colspan="7"></td>${errorsCell(r)}</tr>`;
      const p = r.papyr;
      const j = r.pdfjs;
      const both = p.ok && j.ok && p.rendered && j.rendered;
      const faster = both ? j.totalMs / p.totalMs : null;
      const fasterCell = faster == null ? "–" : faster >= 1 ? `papyr ${faster.toFixed(1)}×` : `pdf.js ${(1 / faster).toFixed(1)}×`;
      return `<tr data-id="${f.id}">${head}
        <td class="num">${p.pages || j.pages || "–"}</td>
        ${pair(p.openMs, j.openMs, ms)}
        ${pair(p.pageMs[0] ?? null, j.pageMs[0] ?? null, ms)}
        ${pair(median(p.pageMs.slice(1)), median(j.pageMs.slice(1)), ms)}
        ${pair(p.rendered ? p.totalMs : null, j.rendered ? j.totalMs : null, ms)}
        <td class="num faster">${fasterCell}</td>
        ${pair(p.memory?.total ?? null, j.memory?.total ?? null, mb)}
        ${errorsCell(r)}</tr>`;
    })
    .join("");
  const ready = files.some((f) => f.selected);
  $("run").disabled = running || !ready;
  $("all").checked = files.every((f) => f.selected);
  drawSummary();
}

$("results").addEventListener("change", (e) => {
  const id = Number(e.target.dataset.sel);
  const f = files.find((x) => x.id === id);
  if (f) f.selected = e.target.checked;
  draw();
});
$("results").addEventListener("click", (e) => {
  if (e.target.closest("input")) return;
  const tr = e.target.closest("tr[data-id]");
  const f = tr && files.find((x) => x.id === Number(tr.dataset.id));
  if (f?.result && !f.result.fetchError) showDetail(f);
});
$("all").addEventListener("change", (e) => {
  for (const f of files) f.selected = e.target.checked;
  draw();
});

function drawSummary() {
  const done = files.filter((f) => f.result && !f.result.fetchError);
  const el = $("summary");
  if (!done.length) {
    el.hidden = true;
    return;
  }
  el.hidden = false;
  const both = done.filter((f) => f.result.papyr.ok && f.result.pdfjs.ok && f.result.papyr.rendered && f.result.pdfjs.rendered);
  const sum = (who, key) => both.reduce((a, f) => a + f.result[who][key], 0);
  const ratios = both.map((f) => f.result.pdfjs.totalMs / f.result.papyr.totalMs);
  const papyrWins = ratios.filter((x) => x > 1).length;
  const mem = (who) => median(done.map((f) => f.result[who].memory?.total).filter((x) => x != null));
  const count = (who, test) => done.filter((f) => !f.result[who].skipped && test(f.result[who])).length;
  const pages = (who, key) => done.reduce((a, f) => a + f.result[who][key], 0);
  const card = (label, big, rows) => `<div class="card"><div class="label">${label}</div><div class="big">${big}</div>${rows.map(([a, b]) => `<div class="row"><span>${a}</span><span>${b}</span></div>`).join("")}</div>`;
  const total = sum("pdfjs", "totalMs") / sum("papyr", "totalMs");
  el.innerHTML = [
    card("Time for every page, files both opened", both.length ? (total >= 1 ? `papyr ${total.toFixed(2)}× faster` : `pdf.js ${(1 / total).toFixed(2)}× faster`) : "–", [
      [`<span class="tag papyr">papyr</span>`, ms(sum("papyr", "totalMs"))],
      [`<span class="tag pdfjs">pdf.js</span>`, ms(sum("pdfjs", "totalMs"))],
    ]),
    card("Files where each was faster", `${papyrWins} of ${both.length}`, [
      ["papyr faster", String(papyrWins)],
      ["pdf.js faster", String(both.length - papyrWins)],
      ["Median speed-up", ratios.length ? `${median(ratios).toFixed(2)}×` : "–"],
    ]),
    card("Open, median", "", [
      [`<span class="tag papyr">papyr</span>`, ms(median(done.map((f) => f.result.papyr.openMs).filter((x) => x != null)))],
      [`<span class="tag pdfjs">pdf.js</span>`, ms(median(done.map((f) => f.result.pdfjs.openMs).filter((x) => x != null)))],
    ]),
    card("Memory held, median per file", mem("papyr") == null ? "not measured" : "", [
      [`<span class="tag papyr">papyr</span>`, mb(mem("papyr"))],
      [`<span class="tag pdfjs">pdf.js</span>`, mb(mem("pdfjs"))],
    ]),
    card("Errors", "", [
      ["", "papyr · pdf.js"],
      ["Files that would not open", `${count("papyr", (r) => !r.ok)} · ${count("pdfjs", (r) => !r.ok)}`],
      ["Pages that failed", `${pages("papyr", "failedPages")} · ${pages("pdfjs", "failedPages")}`],
      ["Of those, timed out", `${pages("papyr", "timeouts")} · ${pages("pdfjs", "timeouts")}`],
    ]),
  ].join("");
}

function showDetail(f) {
  const { papyr: p, pdfjs: j, order } = f.result;
  $("detail-title").textContent = f.name;
  const img = (r) => (r.thumb ? `<img src="${r.thumb}" alt="Page 1 as ${r.engine} drew it">` : `<span>${r.ok ? "page 1 failed" : "did not open"}</span>`);
  $("thumb-papyr").innerHTML = img(p);
  $("thumb-pdfjs").innerHTML = img(j);
  const row = (label, a, b) => `<tr><th>${label}</th><td class="num">${a}</td><td class="num">${b}</td></tr>`;
  const memRow = (r) => (r.memory ? `${mb(r.memory.total)}<div class="sub">worker ${mb(r.memory.worker)}${r.memory.wasm != null ? ` · wasm ${mb(r.memory.wasm)}` : ""} · page ${mb(r.memory.page)}</div>` : "–");
  $("detail-body").innerHTML = `
    <p class="sub">${esc(f.note)} · ran ${order}</p>
    <table><thead><tr><th></th><th class="num"><span class="tag papyr">papyr</span></th><th class="num"><span class="tag pdfjs">pdf.js</span></th></tr></thead><tbody>
    ${row("Pages rendered", `${p.rendered} of ${p.pages}`, `${j.rendered} of ${j.pages}`)}
    ${row("Open", ms(p.openMs), ms(j.openMs))}
    ${row("First page", ms(p.pageMs[0]), ms(j.pageMs[0]))}
    ${row("Median page", ms(median(p.pageMs.slice(1))), ms(median(j.pageMs.slice(1))))}
    ${row("Slowest page", ms(p.pageMs.length ? Math.max(...p.pageMs) : null), ms(j.pageMs.length ? Math.max(...j.pageMs) : null))}
    ${row("All pages", ms(p.totalMs), ms(j.totalMs))}
    ${row("Memory held", memRow(p), memRow(j))}
    ${row("Worker restarts", String(p.workerRestarts ?? 0), "–")}
    </tbody></table>
    ${[p, j].map((r) => (r.errors.length ? `<h3>${r.engine} errors</h3>${r.errors.slice(0, 20).map((e) => `<pre>${esc(e)}</pre>`).join("")}${r.errors.length > 20 ? `<p class="sub">and ${r.errors.length - 20} more</p>` : ""}` : "")).join("")}`;
  $("detail").showModal();
}

// ---------------------------------------------------------------- export

function exportData() {
  return {
    when: new Date().toISOString(),
    papyr: papyrVersion,
    pdfjs: pdfjs.version,
    browser: brands || navigator.userAgent,
    hiddenDuringRun,
    cores: navigator.hardwareConcurrency,
    settings: { scale: Number($("scale").value), maxPages: $("maxPages").value, timeoutMs: Number($("timeout").value), memory: $("memory").checked },
    files: files
      .filter((f) => f.result)
      .map((f) => {
        const strip = (r) => r && { ...r, thumb: undefined };
        return { name: f.name, kind: f.kind, path: f.path ? new URL(f.path).pathname : undefined, size: f.size, ...f.result, papyr: strip(f.result.papyr), pdfjs: strip(f.result.pdfjs) };
      }),
  };
}

$("export").addEventListener("click", () => {
  const blob = new Blob([JSON.stringify(exportData(), null, 2)], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = `papyr-vs-pdfjs-${new Date().toISOString().slice(0, 10)}.json`;
  a.click();
  URL.revokeObjectURL(a.href);
});

// Settings from the address, for scripts/compare.mjs: ?scale=1.5&pages=30&only=a.pdf,b.pdf&auto
if (params.get("scale")) $("scale").value = params.get("scale");
if (params.get("pages")) $("maxPages").value = params.get("pages");
if (params.get("timeout")) $("timeout").value = params.get("timeout");
if (params.get("only")) {
  const only = params.get("only").split(",");
  for (const f of files) f.selected = only.includes(f.name);
}

draw();
status(`${files.length} sample PDFs ready. Pick some, or add your own, then press Run.`);
if (params.has("auto")) run();
