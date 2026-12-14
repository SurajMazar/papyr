"""Checks that papyr-core gives the same results as hayro, which it wraps.

Run after `run_spike.py --engines papyr --jobs 1`. It compares, file by file,
whether each opened and how many pages it found, then every rendered page
pixel for pixel, then the timings. Any difference is a bug in papyr-core's
wrapping, not in hayro, so the expected result is zero differences.

usage: python3 -I scripts/check_papyr.py
"""
import json
import re
from pathlib import Path
import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "results"

def jsonl(name):
    return {r["id"]: r for r in map(json.loads, (RES / f"{name}.jsonl").read_text().splitlines())}

def safe(id_):
    return re.sub(r"[^A-Za-z0-9._-]", "_", id_)

def rgba(path):
    return np.asarray(Image.open(path).convert("RGBA"), dtype=np.int16)

def median(xs):
    return round(float(np.median(xs)), 2) if xs else None

def main():
    hayro, papyr = jsonl("hayro"), jsonl("papyr")
    out = {"files": len(hayro), "status_differs": [], "pages_differ": [],
           "pixels_compared": 0, "pages_compared": 0, "pixel_differs": []}
    for id_, h in hayro.items():
        p = papyr[id_]
        hs = (h["status"], h.get("pages"))
        ps = (p["status"], p.get("pages"))
        if hs[0] != ps[0]:
            out["status_differs"].append((id_, hs, ps))
            continue
        if hs[1] != ps[1]:
            out["pages_differ"].append((id_, hs[1], ps[1]))
        for page in h.get("rendered", []):
            if "error" in page:
                continue
            a = RES / "renders/hayro" / safe(id_) / f"p{page['page']}.png"
            b = RES / "renders/papyr" / safe(id_) / f"p{page['page']}.png"
            if not b.exists():
                out["pixel_differs"].append((id_, page["page"], "missing"))
                continue
            x, y = rgba(a), rgba(b)
            out["pages_compared"] += 1
            if x.shape != y.shape:
                out["pixel_differs"].append((id_, page["page"], f"size {x.shape} vs {y.shape}"))
                continue
            out["pixels_compared"] += x.shape[0] * x.shape[1]
            d = int(np.abs(x - y).max())
            if d:
                out["pixel_differs"].append((id_, page["page"], f"max channel diff {d}"))
    for name, runs in [("hayro", hayro), ("papyr", papyr)]:
        ok = [r for r in runs.values() if r["status"] == "ok" and r.get("rendered")]
        first = [r["rendered"][0]["ms"] for r in ok]
        later = [p["ms"] for r in ok for p in r["rendered"][1:]]
        out[f"{name}_timing_ms"] = {
            "open_p50": median([r["open_ms"] for r in ok]),
            "first_page_p50": median(first),
            "first_page_p90": round(float(np.percentile(first, 90)), 2) if first else None,
            "later_pages_p50": median(later),
            "opened": sum(r["status"] == "ok" and r.get("pages", 0) > 0 for r in runs.values()),
            "crash_or_timeout": sum(r["status"] in ("crash", "timeout") for r in runs.values()),
        }
    (RES / "papyr_check.json").write_text(json.dumps(out, indent=1))
    for k in ["files", "pages_compared", "pixels_compared"]:
        print(k, out[k])
    for k in ["status_differs", "pages_differ", "pixel_differs"]:
        print(k, len(out[k]), out[k][:8])
    print("hayro", out["hayro_timing_ms"])
    print("papyr", out["papyr_timing_ms"])

if __name__ == "__main__":
    main()
