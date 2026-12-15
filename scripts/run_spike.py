"""Runs every spike engine on every corpus file and records the results.

Each file runs in its own process with a timeout, so a crash or a hang counts
against that engine on that file and nothing else. Output: one JSON line per
file in results/<engine>.jsonl, and page renders in results/renders/.

usage: python3 -I scripts/run_spike.py [--engines pdfjs,pdfium,hayro,hayrowasm,parse,papyr,pdfjstext,papyrtext] [--jobs 8]
"""
import argparse, json, re, subprocess, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CORPUS, RESULTS = ROOT / "corpus", ROOT / "results"
MAX_PAGES, TIMEOUT = "3", 60
REF = ROOT / "spike/ref-js"
ENGINES = {
    "pdfjs": lambda f, o: ["node", str(REF / "pdfjs.mjs"), f, o, MAX_PAGES],
    "pdfium": lambda f, o: ["node", str(REF / "pdfium.mjs"), f, o, MAX_PAGES],
    "hayro": lambda f, o: [str(ROOT / "target/release/hayro-bench"), f, o, MAX_PAGES],
    "hayrowasm": lambda f, o: ["node", str(REF / "hayro-wasm.mjs"), f, o, MAX_PAGES],
    "parse": lambda f, o: [str(ROOT / "target/release/parse-bench"), f],
    "pdfjstext": lambda f, o: ["node", str(REF / "pdfjs-text.mjs"), f, o, MAX_PAGES],
    "papyrtext": lambda f, o: [str(ROOT / "target/release/papyr-pdf"), "text-bench", f, o, MAX_PAGES],
    "papyr": lambda f, o: [str(ROOT / "target/release/papyr-pdf"), "bench", f, o, MAX_PAGES],
}

def safe(id_):
    return re.sub(r"[^A-Za-z0-9._-]", "_", id_)

def run_one(engine, item):
    out = RESULTS / "renders" / engine / safe(item["id"])
    out.mkdir(parents=True, exist_ok=True)
    cmd = ENGINES[engine](str(CORPUS / item["path"]), str(out))
    t = time.perf_counter()
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=TIMEOUT)
        wall = (time.perf_counter() - t) * 1e3
        lines = [l for l in p.stdout.splitlines() if l.startswith("{")]
        if p.returncode != 0 or not lines:
            rec = {"status": "crash", "code": p.returncode, "stderr": p.stderr[-300:]}
        else:
            rec = json.loads(lines[-1])
            rec["status"] = "ok" if rec.get("ok", True) else "error"
    except subprocess.TimeoutExpired:
        wall, rec = TIMEOUT * 1e3, {"status": "timeout"}
    rec.update(id=item["id"], set=item["set"], wall_ms=round(wall, 1))
    return rec

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--engines", default="pdfjs,pdfium,hayro,parse")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--limit", type=int, default=0)
    a = ap.parse_args()
    items = json.loads((CORPUS / "manifest.json").read_text())
    if a.limit:
        items = items[: a.limit]
    for engine in a.engines.split(","):
        t = time.time()
        with ThreadPoolExecutor(a.jobs) as pool:
            recs = list(pool.map(lambda it: run_one(engine, it), items))
        (RESULTS / f"{engine}.jsonl").write_text("".join(json.dumps(r) + "\n" for r in recs))
        by = {}
        for r in recs:
            by[r["status"]] = by.get(r["status"], 0) + 1
        print(f"{engine}: {by} in {time.time() - t:.0f}s", flush=True)

if __name__ == "__main__":
    main()
