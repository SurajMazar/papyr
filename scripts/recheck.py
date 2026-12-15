"""Re-renders a set of corpus pages with one papyr build and scores them
against pdf.js's renders, with the spike's metric (scripts/compare.py).

Used to measure a hayro change: build papyr against it into its own target
directory, then run this with that binary.

usage: python3 -I scripts/recheck.py <papyr binary> <name> [--ids file] [--all-mismatches]
  --all-mismatches  the pages where hayro did not match pdf.js in the spike
  Writes results/recheck-<name>.json and renders to results/renders/<name>/.
"""
import argparse, json, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare import ROOT, RES, safe, score  # noqa: E402

MAX_PAGES = "5"


def mismatches():
    pages = json.loads((RES / "summary.json").read_text())["pages"]["hayro"]
    return sorted({r[1] for r in pages if isinstance(r[3], str) or r[3] >= 1})


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("binary")
    ap.add_argument("name")
    ap.add_argument("--ids")
    ap.add_argument("--all-mismatches", action="store_true")
    a = ap.parse_args()
    ids = mismatches() if a.all_mismatches else Path(a.ids).read_text().split()
    manifest = {r["id"]: r for r in json.loads((ROOT / "corpus/manifest.json").read_text())}
    out_root = RES / "renders" / a.name

    def run(id_):
        out = out_root / safe(id_)
        out.mkdir(parents=True, exist_ok=True)
        pdf = ROOT / "corpus" / manifest[id_]["path"]
        try:
            subprocess.run([a.binary, "bench", str(pdf), str(out), MAX_PAGES],
                           capture_output=True, timeout=120)
        except subprocess.TimeoutExpired:
            return id_, "timeout"
        ref_dir = RES / "renders" / "pdfjs" / safe(id_)
        scores = {}
        for ref in sorted(ref_dir.glob("p*.png")):
            mine = out / ref.name
            scores[ref.stem] = score((ref, mine)) if mine.exists() else "missing"
        return id_, scores

    with ThreadPoolExecutor(4) as pool:
        results = dict(pool.map(run, ids))
    (RES / f"recheck-{a.name}.json").write_text(json.dumps(results, indent=1))
    for id_, s in results.items():
        print(f"{id_:58} {s}")


if __name__ == "__main__":
    main()
