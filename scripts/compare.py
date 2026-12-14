"""Compares every engine's renders with pdf.js's and writes the spike summary.

A page "matches" when, after both renders are box-filtered down 4x (to drown
out anti-aliasing differences), fewer than 1% of pixels differ by more than
40 in any channel. PDFium against pdf.js is reported too, as a baseline for
how far two mature engines disagree under the same metric.

usage: python3 -I scripts/compare.py
"""
import json
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "results"
ENGINES = ["hayro", "pdfium"]
SETS = ["pdfjs", "pypdf", "qpdf", "broken"]

def load(path):
    im = Image.open(path)
    if im.mode in ("RGBA", "LA", "P"):
        im = im.convert("RGBA")
        bg = Image.new("RGBA", im.size, (255, 255, 255, 255))
        im = Image.alpha_composite(bg, im)
    return np.asarray(im.convert("RGB"), dtype=np.int16)

def shrink(a, k=4):
    h, w = (a.shape[0] // k) * k, (a.shape[1] // k) * k
    return a[:h, :w].reshape(h // k, k, w // k, k, 3).mean(axis=(1, 3))

def score(pair):
    ref, other = pair
    try:
        a, b = load(ref), load(other)
    except Exception:
        return None
    if abs(a.shape[0] - b.shape[0]) > 3 or abs(a.shape[1] - b.shape[1]) > 3:
        return "size"
    h, w = min(a.shape[0], b.shape[0]), min(a.shape[1], b.shape[1])
    d = np.abs(shrink(a[:h, :w]) - shrink(b[:h, :w])).max(axis=2)
    return float((d > 40).mean() * 100)

def jsonl(name):
    return {r["id"]: r for r in map(json.loads, (RES / f"{name}.jsonl").read_text().splitlines())}

def safe(id_):
    import re
    return re.sub(r"[^A-Za-z0-9._-]", "_", id_)

def main():
    runs = {e: jsonl(e) for e in ["pdfjs", "pdfium", "hayro", "parse"]}
    ref = runs["pdfjs"]
    out = {"sets": {}, "pages": {}}
    jobs, keys = [], []
    for id_, r in ref.items():
        for p in r.get("rendered", []) if r["status"] == "ok" else []:
            if "error" in p:
                continue
            refpng = RES / "renders/pdfjs" / safe(id_) / f"p{p['page']}.png"
            for e in ENGINES:
                other = RES / "renders" / e / safe(id_) / f"p{p['page']}.png"
                if other.exists():
                    jobs.append((str(refpng), str(other)))
                    keys.append((e, r["set"], id_, p["page"]))
                else:
                    out["pages"].setdefault(e, []).append((r["set"], id_, p["page"], "missing"))
    with ProcessPoolExecutor() as pool:
        for k, s in zip(keys, pool.map(score, jobs, chunksize=8)):
            out["pages"].setdefault(k[0], []).append((k[1], k[2], k[3], s))

    table = {}
    for s in SETS + ["all"]:
        ids = [i for i, r in ref.items() if s == "all" or r["set"] == s]
        row = {"files": len(ids)}
        for e in ["pdfjs", "pdfium", "hayro"]:
            rs = [runs[e][i] for i in ids]
            row[f"{e}_open"] = sum(r["status"] == "ok" and r.get("pages", 0) > 0 for r in rs)
            row[f"{e}_fail"] = sum(r["status"] in ("crash", "timeout") for r in rs)
        for key in ["lopdf", "pdfrs"]:
            row[f"{key}_open"] = sum(isinstance(runs["parse"][i].get(key), int) and runs["parse"][i][key] > 0 for i in ids)
        both = [i for i in ids if ref[i]["status"] == "ok"]
        for e in ["pdfium", "hayro"]:
            row[f"{e}_samecount"] = sum(runs[e][i].get("pages") == ref[i]["pages"] for i in both)
        for key in ["lopdf", "pdfrs"]:
            row[f"{key}_samecount"] = sum(runs["parse"][i].get(key) == ref[i]["pages"] for i in both)
        row["ref_opened"] = len(both)
        for e in ENGINES:
            pages = [x for x in out["pages"].get(e, []) if s == "all" or x[0] == s]
            nums = [x[3] for x in pages if isinstance(x[3], float)]
            row[f"{e}_pages"] = len(pages)
            row[f"{e}_match"] = sum(n < 1 for n in nums)
            row[f"{e}_close"] = sum(1 <= n < 5 for n in nums)
            row[f"{e}_diff"] = sum(n >= 5 for n in nums)
            row[f"{e}_size"] = sum(x[3] == "size" for x in pages)
            row[f"{e}_missing"] = sum(x[3] in ("missing", None) for x in pages)
        table[s] = row
    # Broken copies that pdf.js could not open: compare each engine's first
    # page with pdf.js's render of the intact original.
    vs_orig = {}
    for id_, r in ref.items():
        if r["set"] != "broken" or r["status"] == "ok":
            continue
        orig = "pdfjs/" + id_.split("/", 1)[1].rsplit(".", 1)[0]
        refpng = RES / "renders/pdfjs" / safe(orig) / "p1.png"
        if not refpng.exists():
            continue
        for e in ENGINES:
            other = RES / "renders" / e / safe(id_) / "p1.png"
            s = score((str(refpng), str(other))) if other.exists() else "missing"
            vs_orig.setdefault(e, []).append((id_, s))
    out["broken_vs_original"] = {
        e: {"files": len(v), "match": sum(isinstance(s, float) and s < 1 for _, s in v),
            "close": sum(isinstance(s, float) and 1 <= s < 5 for _, s in v),
            "diff": sum(isinstance(s, float) and s >= 5 for _, s in v),
            "none": sum(not isinstance(s, float) for _, s in v)}
        for e, v in vs_orig.items()}
    out["table"] = table
    (RES / "summary.json").write_text(json.dumps(out, indent=1))
    for s, row in table.items():
        print(s, json.dumps(row))
    print("broken_vs_original", json.dumps(out["broken_vs_original"]))

if __name__ == "__main__":
    main()
