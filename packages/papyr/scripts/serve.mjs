// A static file server for the demo and the browser tests, with the MIME
// types wasm streaming needs. Serves the repository root, so the demo can open
// test fixtures. usage: node scripts/serve.mjs [port] [path to print]
import { createServer } from "node:http";
import { createReadStream, statSync } from "node:fs";
import { extname, join, normalize } from "node:path";

const root = new URL("../../..", import.meta.url).pathname;
const port = Number(process.argv[2] ?? 8737);
const types = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".wasm": "application/wasm",
  ".pdf": "application/pdf", ".map": "application/json", ".json": "application/json", ".pfb": "application/octet-stream",
  ".cmap": "text/plain", ".css": "text/css" };
createServer((req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname));
  if (path === "/" && process.argv[3]) return res.writeHead(302, { location: process.argv[3] }).end();
  const file = join(root, path.endsWith("/") ? `${path}index.html` : path);
  if (!file.startsWith(root)) return res.writeHead(403).end();
  try {
    if (!statSync(file).isFile()) throw new Error();
  } catch {
    return res.writeHead(404).end("not found");
  }
  res.writeHead(200, {
    "content-type": types[extname(file)] ?? "application/octet-stream",
    "cache-control": "no-store",
    // Cross-origin isolation, so the compare page can measure the memory of
    // both engines' workers (performance.measureUserAgentSpecificMemory).
    "cross-origin-opener-policy": "same-origin",
    "cross-origin-embedder-policy": "require-corp",
  });
  createReadStream(file).pipe(res);
}).listen(port, "127.0.0.1", () => console.log(`http://127.0.0.1:${port}${process.argv[3] ?? "/packages/papyr/demo/"}`));
