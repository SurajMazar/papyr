// Portions ported from PDF.js (https://github.com/mozilla/pdf.js),
// Copyright Mozilla Foundation, licensed under the Apache License 2.0. This
// file is distributed under the Apache License 2.0 only; see NOTICE.

/** A 2D affine transform, `[a, b, c, d, e, f]`, as in PDF and canvas. */
export type Matrix = [number, number, number, number, number, number];

export interface ViewportOptions {
  /** The page's visible area in user space, `[x0, y0, x1, y1]`. */
  view: [number, number, number, number];
  /** CSS pixels per PDF point. */
  scale: number;
  /** Clockwise rotation in degrees, a multiple of 90. */
  rotation: number;
  offsetX?: number;
  offsetY?: number;
  /** Keep PDF's y-up axis instead of flipping to the screen's y-down. */
  dontFlip?: boolean;
}

/** Maps PDF user space to the pixels of a rendered page: PDF.js's
 * `PageViewport`. */
export class Viewport {
  readonly view: [number, number, number, number];
  readonly scale: number;
  readonly rotation: number;
  readonly offsetX: number;
  readonly offsetY: number;
  readonly transform: Matrix;
  readonly width: number;
  readonly height: number;

  constructor({ view, scale, rotation, offsetX = 0, offsetY = 0, dontFlip = false }: ViewportOptions) {
    this.view = view;
    this.scale = scale;
    this.rotation = rotation;
    this.offsetX = offsetX;
    this.offsetY = offsetY;
    const centerX = (view[2] + view[0]) / 2;
    const centerY = (view[3] + view[1]) / 2;
    let r = rotation % 360;
    if (r < 0) r += 360;
    let a: number, b: number, c: number, d: number;
    switch (r) {
      case 180: [a, b, c, d] = [-1, 0, 0, 1]; break;
      case 90: [a, b, c, d] = [0, 1, 1, 0]; break;
      case 270: [a, b, c, d] = [0, -1, -1, 0]; break;
      case 0: [a, b, c, d] = [1, 0, 0, -1]; break;
      default: throw new RangeError("rotation must be a multiple of 90 degrees");
    }
    if (dontFlip) {
      c = -c;
      d = -d;
    }
    let canvasX: number, canvasY: number, width: number, height: number;
    if (a === 0) {
      canvasX = Math.abs(centerY - view[1]) * scale + offsetX;
      canvasY = Math.abs(centerX - view[0]) * scale + offsetY;
      width = (view[3] - view[1]) * scale;
      height = (view[2] - view[0]) * scale;
    } else {
      canvasX = Math.abs(centerX - view[0]) * scale + offsetX;
      canvasY = Math.abs(centerY - view[1]) * scale + offsetY;
      width = (view[2] - view[0]) * scale;
      height = (view[3] - view[1]) * scale;
    }
    this.transform = [
      a * scale,
      b * scale,
      c * scale,
      d * scale,
      canvasX - a * scale * centerX - c * scale * centerY,
      canvasY - b * scale * centerX - d * scale * centerY,
    ];
    this.width = width;
    this.height = height;
  }

  /** The same view with some options changed. */
  clone(options: Partial<ViewportOptions> = {}): Viewport {
    return new Viewport({
      view: this.view,
      scale: this.scale,
      rotation: this.rotation,
      offsetX: this.offsetX,
      offsetY: this.offsetY,
      ...options,
    });
  }

  /** User-space point to viewport pixels. */
  convertToViewportPoint(x: number, y: number): [number, number] {
    return applyTransform([x, y], this.transform);
  }

  /** Viewport pixels to a user-space point. */
  convertToPdfPoint(x: number, y: number): [number, number] {
    return applyInverseTransform([x, y], this.transform);
  }
}

export function multiply(m1: Matrix, m2: Matrix): Matrix {
  return [
    m1[0] * m2[0] + m1[2] * m2[1],
    m1[1] * m2[0] + m1[3] * m2[1],
    m1[0] * m2[2] + m1[2] * m2[3],
    m1[1] * m2[2] + m1[3] * m2[3],
    m1[0] * m2[4] + m1[2] * m2[5] + m1[4],
    m1[1] * m2[4] + m1[3] * m2[5] + m1[5],
  ];
}

export function applyTransform([x, y]: [number, number], m: Matrix): [number, number] {
  return [x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5]];
}

export function applyInverseTransform([x, y]: [number, number], m: Matrix): [number, number] {
  const det = m[0] * m[3] - m[1] * m[2];
  return [
    (x * m[3] - y * m[2] + m[2] * m[5] - m[4] * m[3]) / det,
    (-x * m[1] + y * m[0] + m[4] * m[1] - m[5] * m[0]) / det,
  ];
}
