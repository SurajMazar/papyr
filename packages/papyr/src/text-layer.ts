// Portions ported from PDF.js (https://github.com/mozilla/pdf.js),
// Copyright Mozilla Foundation, licensed under the Apache License 2.0. This
// file is distributed under the Apache License 2.0 only; see NOTICE.

import type { TextContent } from "./index.js";
import { multiply, type Viewport } from "./viewport.js";

export interface TextLayerOptions {
  /** The element to fill: place it over the rendered page, the same size. */
  container: HTMLElement;
  textContent: TextContent;
  viewport: Viewport;
  /** Font for measuring and drawing the invisible text. Default sans-serif. */
  fontFamily?: string;
}

/** Fraction of the font size above the baseline, where PDF.js puts a span's
 * top when the font's own ascent is unknown. */
const ASCENT = 0.8;

let measure: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null | undefined;
function measureContext() {
  if (measure === undefined) {
    measure =
      typeof OffscreenCanvas !== "undefined"
        ? new OffscreenCanvas(1, 1).getContext("2d")
        : document.createElement("canvas").getContext("2d");
  }
  return measure;
}

/** Fills `container` with transparent, selectable text over a rendered page,
 * the way PDF.js's text layer does: one span per item, stretched to the
 * item's width, and a line break after each item that ends a line. Returns
 * the spans, in order. */
export function renderTextLayer({ container, textContent, viewport, fontFamily = "sans-serif" }: TextLayerOptions): HTMLSpanElement[] {
  container.replaceChildren();
  Object.assign(container.style, {
    position: container.style.position || "absolute",
    width: `${viewport.width}px`,
    height: `${viewport.height}px`,
    overflow: "hidden",
    lineHeight: "1",
    whiteSpace: "pre",
  });
  const ctx = measureContext();
  const spans: HTMLSpanElement[] = [];
  const fragment = document.createDocumentFragment();
  for (const item of textContent.items) {
    if (item.str !== "") {
      const tx = multiply(viewport.transform, item.transform);
      let angle = Math.atan2(tx[1], tx[0]);
      const fontHeight = Math.hypot(tx[2], tx[3]);
      const vertical = item.dir === "ttb";
      if (vertical) angle += Math.PI / 2;
      const ascent = fontHeight * ASCENT;
      const left = angle === 0 ? tx[4] : tx[4] + ascent * Math.sin(angle);
      const top = angle === 0 ? tx[5] - ascent : tx[5] - ascent * Math.cos(angle);

      const span = document.createElement("span");
      span.textContent = item.str;
      span.dir = item.dir === "rtl" ? "rtl" : "ltr";
      const style = span.style;
      style.position = "absolute";
      style.left = `${left}px`;
      style.top = `${top}px`;
      style.fontSize = `${fontHeight}px`;
      style.fontFamily = fontFamily;
      style.color = "transparent";
      style.transformOrigin = "0% 0%";
      style.cursor = "text";

      let scaleX = 1;
      const target = (vertical ? item.height : item.width) * viewport.scale;
      if (ctx && target > 0) {
        ctx.font = `${fontHeight}px ${fontFamily}`;
        const measured = ctx.measureText(item.str).width;
        if (measured > 0) scaleX = target / measured;
      }
      const transforms: string[] = [];
      if (angle !== 0) transforms.push(`rotate(${angle}rad)`);
      if (scaleX !== 1) transforms.push(`scaleX(${scaleX})`);
      if (transforms.length) style.transform = transforms.join(" ");
      fragment.append(span);
      spans.push(span);
    }
    if (item.hasEOL) {
      const br = document.createElement("br");
      br.setAttribute("role", "presentation");
      fragment.append(br);
    }
  }
  container.append(fragment);
  return spans;
}
