import { existsSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";

const FIXTURES = "/crates/papyr-core/tests/fixtures";
const TRACEMONKEY = "/corpus/pdfjs-src/test/pdfs/tracemonkey.pdf";
const haveCorpus = existsSync(new URL("../../../corpus/pdfjs-src/test/pdfs/tracemonkey.pdf", import.meta.url));

async function harness(page: Page) {
  await page.goto("/packages/papyr/test/harness.html");
  await page.waitForFunction(() => (window as any).harnessReady === true);
}

test.beforeEach(async ({ page }) => harness(page));

test("opens a file, reports its pages, and renders one", async ({ page }) => {
  const result = await page.evaluate(async (url) => {
    const { openDocument } = (window as any).papyr;
    const doc = await openDocument(url);
    const info = await doc.getPage(1);
    const image: ImageData = await doc.render(1, { scale: 2 });
    let ink = 0;
    for (let i = 0; i < image.data.length; i += 4) if (image.data[i]! < 128) ink++;
    doc.destroy();
    return { pageCount: doc.pageCount, info, width: image.width, height: image.height, ink };
  }, `${FIXTURES}/fonts-and-cmap.pdf`);
  expect(result.pageCount).toBe(1);
  expect(result.info).toMatchObject({ pageNumber: 1, width: 200, height: 100, rotation: 0, view: [0, 0, 200, 100] });
  expect([result.width, result.height]).toEqual([400, 200]);
  expect(result.ink).toBeGreaterThan(500);
});

test("fetches standard fonts and CMaps only when a page needs them", async ({ page }) => {
  const assets: string[] = [];
  page.on("request", (r) => {
    const path = new URL(r.url()).pathname;
    if (/\/(fonts|cmaps)\//.test(path)) assets.push(path.replace(/^.*\/dist\//, ""));
  });
  const text = await page.evaluate(async (url) => {
    const { openDocument } = (window as any).papyr;
    const doc = await openDocument(url);
    const before = performance.getEntriesByType("resource").filter((e) => /\/(fonts|cmaps)\//.test(e.name)).length;
    const content = await doc.getTextContent(1);
    doc.destroy();
    return { before, strs: content.items.map((i: { str: string }) => i.str).join("|") };
  }, `${FIXTURES}/fonts-and-cmap.pdf`);
  expect(text.before).toBe(0);
  expect(text.strs).toContain("Hello papyr");
  expect(text.strs).toContain("Times text");
  expect(text.strs).toContain("你好");
  expect(assets).toEqual(expect.arrayContaining(["fonts/Helvetica.pfb", "fonts/Times-Roman.pfb", "cmaps/GBK-EUC-H.cmap"]));
  // Nothing else: no other fonts, no other CMaps.
  expect(new Set(assets).size).toBeLessThanOrEqual(4);
});

test("a file that needs no assets fetches none", async ({ page }) => {
  const assets: string[] = [];
  page.on("request", (r) => {
    if (/\/(fonts|cmaps)\//.test(r.url())) assets.push(r.url());
  });
  await page.evaluate(async (url) => {
    const doc = await (window as any).papyr.openDocument(url);
    await doc.render(1);
    await doc.getTextContent(1);
    doc.destroy();
  }, `${FIXTURES}/plain.pdf`);
  expect(assets).toEqual([]);
});

test("asks for a password, rejects a wrong one, opens with the right one", async ({ page }) => {
  const names = await page.evaluate(async (url) => {
    const { openDocument } = (window as any).papyr;
    const attempt = async (password?: string) => {
      try {
        const doc = await openDocument(url, { password });
        doc.destroy();
        return `opened ${doc.pageCount}`;
      } catch (e) {
        return (e as Error).name;
      }
    };
    return [await attempt(), await attempt("nope"), await attempt("papyr")];
  }, `${FIXTURES}/aes256-user-papyr.pdf`);
  expect(names).toEqual(["PasswordRequired", "WrongPassword", "opened 1"]);
});

test("a page that runs too long times out, and the document keeps working", async ({ page }) => {
  const result = await page.evaluate(async (url) => {
    const doc = await (window as any).papyr.openDocument(url, { timeoutMs: 1500 });
    const t0 = performance.now();
    let error = "";
    try {
      await doc.render(1);
    } catch (e) {
      error = (e as Error).name;
    }
    const elapsed = performance.now() - t0;
    // Text extraction does not run Type 3 glyph programs, so it finishes.
    const text = await doc.getTextContent(1);
    const info = await doc.getPage(1);
    const restarts = doc.workerRestarts;
    doc.destroy();
    return { error, elapsed, items: text.items.length, width: info.width, restarts };
  }, `${FIXTURES}/type3-recursive-via-page-resources.pdf`);
  expect(result.error).toBe("Timeout");
  expect(result.elapsed).toBeLessThan(5000);
  expect(result.restarts).toBe(1);
  expect(result.width).toBeGreaterThan(0);
});

test("a cancelled render rejects with AbortError and later renders still work", async ({ page }) => {
  const result = await page.evaluate(async (url) => {
    const doc = await (window as any).papyr.openDocument(url);
    const controller = new AbortController();
    const pending = doc.render(1, { signal: controller.signal });
    controller.abort();
    let error = "";
    try {
      await pending;
    } catch (e) {
      error = (e as Error).name;
    }
    const image = await doc.render(1);
    doc.destroy();
    return { error, width: image.width };
  }, `${FIXTURES}/fonts-and-cmap.pdf`);
  expect(result).toEqual({ error: "AbortError", width: 200 });
});

test("rejects a file that is not a PDF, and a page out of range", async ({ page }) => {
  const result = await page.evaluate(async (url) => {
    const { openDocument } = (window as any).papyr;
    let invalid = "";
    try {
      await openDocument(new TextEncoder().encode("not a pdf at all"));
    } catch (e) {
      invalid = (e as Error).name;
    }
    const doc = await openDocument(url);
    let range = "";
    try {
      await doc.render(2);
    } catch (e) {
      range = (e as Error).name;
    }
    doc.destroy();
    return { invalid, range };
  }, `${FIXTURES}/plain.pdf`);
  expect(result).toEqual({ invalid: "InvalidPdf", range: "PageOutOfRange" });
});

test("compat: PDF.js-style calls render the same pixels as the API", async ({ page }) => {
  const result = await page.evaluate(async (url) => {
    const { getDocument } = (window as any).compat;
    const pdf = await getDocument({ url }).promise;
    const pageProxy = await pdf.getPage(1);
    const viewport = pageProxy.getViewport({ scale: 1.5 });
    const canvas = document.createElement("canvas");
    canvas.width = Math.floor(viewport.width);
    canvas.height = Math.floor(viewport.height);
    const ctx = canvas.getContext("2d")!;
    await pageProxy.render({ canvasContext: ctx, viewport }).promise;
    const drawn = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    const direct: ImageData = await pdf.papyr.render(1, { scale: 1.5 });
    let differ = 0;
    for (let i = 0; i < direct.data.length; i++) if (Math.abs(direct.data[i]! - drawn[i]!) > 2) differ++;
    const text = await pageProxy.getTextContent();
    let wrong = "";
    try {
      await getDocument({ url: url.replace("fonts-and-cmap", "aes256-user-papyr") }).promise;
    } catch (e) {
      wrong = `${(e as Error).name} ${(e as { code?: number }).code}`;
    }
    await pdf.destroy();
    return { numPages: pdf.numPages, size: [canvas.width, canvas.height], differ, items: text.items.length, wrong };
  }, `${FIXTURES}/fonts-and-cmap.pdf`);
  expect(result.numPages).toBe(1);
  expect(result.size).toEqual([300, 150]);
  expect(result.differ).toBe(0);
  expect(result.items).toBeGreaterThanOrEqual(3);
  expect(result.wrong).toBe("PasswordException 1");
});

test("compat: render honours a rotated viewport", async ({ page }) => {
  const result = await page.evaluate(async (url) => {
    const { getDocument } = (window as any).compat;
    const pdf = await getDocument(url).promise;
    const p = await pdf.getPage(1);
    const out: Record<number, number[]> = {};
    for (const rotation of [90, 180, 270]) {
      const viewport = p.getViewport({ scale: 1, rotation });
      const canvas = document.createElement("canvas");
      canvas.width = viewport.width;
      canvas.height = viewport.height;
      const ctx = canvas.getContext("2d")!;
      await p.render({ canvasContext: ctx, viewport }).promise;
      // Where does the ink of "Hello papyr" (top left of the unrotated page) land?
      const d = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let sx = 0, sy = 0, n = 0;
      for (let y = 0; y < canvas.height; y++)
        for (let x = 0; x < canvas.width; x++)
          if (d[(y * canvas.width + x) * 4]! < 100) { sx += x; sy += y; n++; }
      out[rotation] = [canvas.width, canvas.height, sx / n / canvas.width, sy / n / canvas.height];
    }
    await pdf.destroy();
    return out;
  }, `${FIXTURES}/fonts-and-cmap.pdf`);
  // The text sits in the left part of the 200×100 page; follow it round.
  expect(result[90]!.slice(0, 2)).toEqual([100, 200]);
  expect(result[90]![3]!).toBeLessThan(0.5); // left of the page → top after 90°
  expect(result[180]!.slice(0, 2)).toEqual([200, 100]);
  expect(result[180]![2]!).toBeGreaterThan(0.5); // left → right after 180°
  expect(result[270]!.slice(0, 2)).toEqual([100, 200]);
  expect(result[270]![3]!).toBeGreaterThan(0.5); // left → bottom after 270°
});

test("text layer spans sit on the ink they describe", async ({ page }) => {
  test.skip(!haveCorpus, "needs the corpus: scripts/fetch_corpus.sh");
  const result = await page.evaluate(async (url) => {
    const { openDocument, renderTextLayer } = (window as any).papyr;
    const doc = await openDocument(url);
    const scale = 1.5;
    const image: ImageData = await doc.render(1, { scale });
    const viewport = await doc.getViewport(1, scale);
    const content = await doc.getTextContent(1);
    const container = document.createElement("div");
    container.style.position = "absolute";
    container.style.left = "0";
    container.style.top = "0";
    document.body.style.margin = "0";
    document.body.append(container);
    const spans: HTMLSpanElement[] = renderTextLayer({ container, textContent: content, viewport });
    const origin = container.getBoundingClientRect();
    let onInk = 0;
    let measured = 0;
    for (const span of spans) {
      if (!span.textContent!.trim()) continue;
      const r = span.getBoundingClientRect();
      const x0 = Math.max(0, Math.floor(r.left - origin.left)), x1 = Math.min(image.width, Math.ceil(r.right - origin.left));
      const y0 = Math.max(0, Math.floor(r.top - origin.top)), y1 = Math.min(image.height, Math.ceil(r.bottom - origin.top));
      if (x1 <= x0 || y1 <= y0) continue;
      let ink = 0;
      for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) if (image.data[(y * image.width + x) * 4]! < 128) ink++;
      measured++;
      if (ink / ((x1 - x0) * (y1 - y0)) > 0.04) onInk++;
    }
    container.remove();
    doc.destroy();
    return { spans: spans.length, measured, onInk };
  }, TRACEMONKEY);
  expect(result.spans).toBeGreaterThan(100);
  expect(result.onInk / result.measured).toBeGreaterThan(0.95);
});

test("the demo viewer opens a file and renders its pages", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(`/packages/papyr/demo/?file=${FIXTURES}/fonts-and-cmap.pdf`);
  await expect(page.locator("#status")).toContainText(": 1 page,");
  await expect(page.locator('.page[data-page="1"]')).toHaveAttribute("data-rendered", "true", { timeout: 30_000 });
  await expect(page.locator('.page[data-page="1"] .text span')).toHaveText(["Hello papyr", "Times text", "你好"]);
  expect(errors).toEqual([]);
});

test("the demo viewer renders a long real-world paper", async ({ page }) => {
  test.skip(!haveCorpus, "needs the corpus: scripts/fetch_corpus.sh");
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(`/packages/papyr/demo/?file=${TRACEMONKEY}`);
  await expect(page.locator("#status")).toContainText("14 pages");
  await expect(page.locator('.page[data-page="1"]')).toHaveAttribute("data-rendered", "true", { timeout: 30_000 });
  await expect(page.locator('.page[data-page="1"] .text span').first()).toBeAttached();
  expect(errors).toEqual([]);
});
