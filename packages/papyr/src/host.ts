// Runs requests on the document's worker one at a time. A request that runs
// past its time limit, or that makes the engine trap, fails on its own: the
// host ends the worker, starts a new one, reopens the document from its copy
// of the bytes, and carries on with the requests behind it.

import type { Envelope, Limits, Reply, Request } from "./protocol.js";

export class PapyrError extends Error {
  constructor(name: string, message: string) {
    super(message);
    this.name = name;
  }
}

export interface HostOptions {
  data: Uint8Array;
  password?: string;
  limits?: Limits;
  assetsUrl: string;
  workerUrl: string | URL;
  timeoutMs: number;
  /** The engine, compiled once; without it each worker fetches and compiles its own. */
  module?: WebAssembly.Module;
  /** Replace the worker once its memory has grown this much since the document opened. */
  recycleAfterGrowthBytes: number;
  /** After this long with nothing to do, replace the worker if that gives back
   * more than `compactSlackBytes`. 0 turns it off. */
  compactAfterIdleMs: number;
  compactSlackBytes: number;
}

interface Job {
  req: Request;
  timeoutMs: number;
  signal?: AbortSignal;
  resolve: (v: unknown) => void;
  reject: (e: unknown) => void;
  settled: boolean;
  id?: number;
  timer?: ReturnType<typeof setTimeout>;
}

export class Host {
  private worker: Worker | undefined;
  private queue: Job[] = [];
  private active: Job | undefined;
  private nextId = 1;
  private opened: Promise<{ pageCount: number }> | undefined;
  private destroyed = false;
  /** How many times the worker was restarted after a failure. */
  restarts = 0;
  /** How many times the worker was replaced to give back memory. */
  recycles = 0;
  /** How many of those were after the document went idle. */
  compactions = 0;
  private idleTimer: ReturnType<typeof setTimeout> | undefined;
  /** The worker's memory right after the document opened. */
  private baseline = 0;
  /** The worker's WebAssembly memory after the last request that succeeded. */
  memory = 0;
  /** How much of `memory` the engine was using then. */
  heap = 0;

  constructor(private readonly options: HostOptions) {}

  /** Opens the document on a fresh worker. */
  open(): Promise<{ pageCount: number }> {
    this.opened = this.run(this.openRequest(), this.options.timeoutMs) as Promise<{ pageCount: number }>;
    return this.opened;
  }

  run(req: Request, timeoutMs = this.options.timeoutMs, signal?: AbortSignal): Promise<unknown> {
    if (this.destroyed) return Promise.reject(new PapyrError("Destroyed", "the document was destroyed"));
    if (signal?.aborted) return Promise.reject(abortError());
    return new Promise((resolve, reject) => {
      const job: Job = { req, timeoutMs, signal, resolve, reject, settled: false };
      clearTimeout(this.idleTimer);
      signal?.addEventListener(
        "abort",
        () => {
          // Queued: drop it. Running: answer now and throw the result away
          // when it comes; only a time-out is worth ending the worker for.
          this.queue = this.queue.filter((j) => j !== job);
          settle(job, () => reject(abortError()));
        },
        { once: true },
      );
      this.queue.push(job);
      this.pump();
    });
  }

  destroy(): void {
    this.destroyed = true;
    clearTimeout(this.idleTimer);
    this.worker?.terminate();
    this.worker = undefined;
    const err = new PapyrError("Destroyed", "the document was destroyed");
    for (const job of [this.active, ...this.queue]) if (job) settle(job, () => job.reject(err));
    this.queue = [];
    this.active = undefined;
  }

  private openRequest(): Request {
    // Send a copy: the host keeps the bytes to reopen after a restart.
    const { data, password, limits, assetsUrl, module } = this.options;
    return { op: "open", data: data.slice(), password, limits, assetsUrl, module };
  }

  private ensureWorker(): Worker {
    if (!this.worker) {
      const w = new Worker(this.options.workerUrl, { type: "module", name: "papyr" });
      w.onmessage = (e: MessageEvent<Reply>) => this.onReply(e.data);
      w.onerror = (e) => {
        e.preventDefault();
        this.fail(new PapyrError("WorkerError", e.message || "the worker failed"), true);
      };
      this.worker = w;
    }
    return this.worker;
  }

  private pump(): void {
    if (this.active || this.destroyed) return;
    const job = this.queue.shift();
    if (!job) return;
    if (job.settled) return this.pump();
    this.active = job;
    job.id = this.nextId++;
    this.ensureWorker().postMessage({ id: job.id, ...job.req } as Envelope);
    job.timer = setTimeout(() => {
      if (this.active === job) {
        this.fail(new PapyrError("Timeout", `${job.req.op} took longer than ${job.timeoutMs} ms`), true);
      }
    }, job.timeoutMs);
  }

  private onReply(reply: Reply): void {
    const job = this.active;
    if (!job || job.id !== reply.id) return;
    clearTimeout(job.timer);
    this.active = undefined;
    if (reply.ok) {
      settle(job, () => job.resolve(reply.result));
      this.memory = reply.memory;
      this.heap = reply.heap;
      if (job.req.op === "open") {
        this.baseline = reply.memory;
      } else if (reply.memory - this.baseline > this.options.recycleAfterGrowthBytes) {
        // WebAssembly memory never shrinks: a fresh worker gives it back.
        this.recycles++;
        this.replaceWorker();
      }
      this.pump();
      this.scheduleCompaction();
    } else if (reply.fatal) {
      this.active = job;
      this.fail(new PapyrError(reply.error.name, reply.error.message), true);
    } else {
      settle(job, () => job.reject(new PapyrError(reply.error.name, reply.error.message)));
      this.pump();
    }
  }

  /** Fails the running request; with `restart`, replaces the worker and
   * reopens the document before the next request runs. */
  private fail(error: PapyrError, restart: boolean): void {
    const job = this.active;
    if (job?.timer) clearTimeout(job.timer);
    this.active = undefined;
    if (job) settle(job, () => job.reject(error));
    if (restart && !this.destroyed) {
      this.restarts++;
      // The open itself failing (or hanging) is not worth retrying forever.
      if (job?.req.op === "open" || !this.opened) {
        this.worker?.terminate();
        this.worker = undefined;
      } else {
        this.replaceWorker();
      }
    }
    this.pump();
  }

  /** Once nothing has run for a while, gives back the memory the engine
   * grew to and no longer uses: a fresh worker with the document reopened. */
  private scheduleCompaction(): void {
    const { compactAfterIdleMs, compactSlackBytes } = this.options;
    clearTimeout(this.idleTimer);
    if (!compactAfterIdleMs || this.active || this.queue.length || this.destroyed) return;
    if (this.memory - this.heap <= compactSlackBytes) return;
    this.idleTimer = setTimeout(() => {
      if (this.active || this.queue.length || this.destroyed || !this.worker) return;
      this.recycles++;
      this.compactions++;
      this.replaceWorker();
      this.pump();
    }, compactAfterIdleMs);
  }

  /** Ends the worker and reopens the document on a new one before the next request. */
  private replaceWorker(): void {
    this.worker?.terminate();
    this.worker = undefined;
    this.queue.unshift({
      req: this.openRequest(),
      timeoutMs: this.options.timeoutMs,
      resolve: () => {},
      reject: () => {},
      settled: false,
    });
  }
}

function settle(job: Job, f: () => void): void {
  if (job.settled) return;
  job.settled = true;
  f();
}

function abortError(): Error {
  return new PapyrError("AbortError", "the request was cancelled");
}
