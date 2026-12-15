// Messages between the main thread and the worker. Each request carries an
// id; the worker answers it once, with a result or an error.

/** Limits that protect against hostile or accidentally huge files. */
export interface Limits {
  /** Largest file accepted, in bytes. Default 256 MB. */
  maxFileBytes?: number;
  /** Largest bitmap produced, in pixels (width × height). Default 64 million. */
  maxRenderPixels?: number;
  /** Largest scale accepted. Default 16. */
  maxScale?: number;
}

export type Request =
  | {
      op: "open";
      data: Uint8Array;
      password?: string;
      limits?: Limits;
      assetsUrl: string;
      /** The engine, compiled once by the page and shared by its workers. */
      module?: WebAssembly.Module;
    }
  | { op: "page"; index: number }
  | { op: "render"; index: number; scale: number; background: [number, number, number, number] }
  | { op: "text"; index: number };

export interface RawPageInfo {
  width: number;
  height: number;
  rotation: number;
  view: [number, number, number, number];
}

export interface RawRendered {
  width: number;
  height: number;
  data: ArrayBuffer;
}

export type Envelope = { id: number } & Request;

export type Reply =
  | {
      id: number;
      ok: true;
      result: unknown;
      /** Bytes of WebAssembly memory the worker holds; it never shrinks. */
      memory: number;
      /** Bytes of that memory the engine is using; the rest a new worker would give back. */
      heap: number;
    }
  | {
      id: number;
      ok: false;
      error: { name: string; message: string };
      /** The engine trapped: this worker cannot be used again. */
      fatal?: boolean;
    };
