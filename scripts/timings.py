"""Summarises timings from a run made with --jobs 1.

Only files every engine opened are counted, so each engine is timed on the
same work. "First page" is a cold first page: each file runs in a fresh
process, so it includes font loading and, for JavaScript, warm-up.

usage: python3 -I scripts/timings.py
"""
import json, statistics
from pathlib import Path

RES = Path(__file__).resolve().parent.parent / "results"
ENGINES = ["pdfjs", "pdfium", "hayro", "hayrowasm"]

def load(e):
    return {r["id"]: r for r in map(json.loads, (RES / f"{e}.jsonl").read_text().splitlines())}

def pct(xs, q):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(q * len(xs)))]

runs = {e: load(e) for e in ENGINES}
common = [i for i in runs["pdfjs"] if all(
    runs[e][i]["status"] == "ok" and runs[e][i].get("rendered") and "error" not in runs[e][i]["rendered"][0]
    for e in ENGINES)]
print(f"{len(common)} files opened and rendered by every engine\n")
print(f"{'engine':10} {'open p50':>9} {'open p90':>9} {'page1 p50':>10} {'page1 p90':>10} {'page2-3 p50':>12}")
rows = {}
for e in ENGINES:
    op = [runs[e][i]["open_ms"] for i in common]
    p1 = [runs[e][i]["rendered"][0]["ms"] for i in common]
    rest = [p["ms"] for i in common for p in runs[e][i]["rendered"][1:] if "error" not in p]
    rows[e] = dict(open_p50=statistics.median(op), open_p90=pct(op, .9), page1_p50=statistics.median(p1),
                   page1_p90=pct(p1, .9), later_p50=statistics.median(rest) if rest else None)
    r = rows[e]
    print(f"{e:10} {r['open_p50']:9.1f} {r['open_p90']:9.1f} {r['page1_p50']:10.1f} {r['page1_p90']:10.1f} {r['later_p50'] or 0:12.1f}")
(RES / "timings.json").write_text(json.dumps({"files": len(common), "ms": rows}, indent=1))
