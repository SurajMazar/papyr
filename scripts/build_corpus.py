"""Builds the spike corpus from the public sources fetched by fetch_corpus.sh.

Samples each set with a fixed seed, makes two broken copies of some files
(a wrong startxref offset, and the last 5% of the file cut off) to test
recovery, and writes corpus/manifest.json. Nothing here is committed: the
PDFs keep their own licences, so only this script and the manifest's
checksums describe the corpus.

usage: python3 -I scripts/build_corpus.py
"""
import hashlib, json, random, re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "corpus"
MAX_BYTES = 10 * 1024 * 1024
SETS = [  # (name, folder, how many; None = all)
    ("pdfjs", ROOT / "pdfjs-src/test/pdfs", 300),
    ("pypdf", ROOT / "pypdf-samples", None),
    ("qpdf", ROOT / "qpdf-src/qpdf/qtest/qpdf", 120),
]
BROKEN_FROM_PDFJS = 40

def files(folder):
    return sorted(p for p in folder.rglob("*.pdf") if 0 < p.stat().st_size <= MAX_BYTES)

def entry(set_name, path):
    data = path.read_bytes()
    return {"id": f"{set_name}/{path.stem}", "set": set_name, "path": str(path.relative_to(ROOT)),
            "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}

def main():
    rng = random.Random(42)
    manifest, pdfjs_pick = [], []
    for name, folder, n in SETS:
        pool = files(folder)
        pick = pool if n is None or n >= len(pool) else rng.sample(pool, n)
        if name == "pdfjs":
            pdfjs_pick = pick
        manifest += [entry(name, p) for p in sorted(pick)]

    broken = ROOT / "broken"
    broken.mkdir(exist_ok=True)
    for src in rng.sample(pdfjs_pick, BROKEN_FROM_PDFJS):
        data = src.read_bytes()
        m = list(re.finditer(rb"startxref\s+(\d+)", data))
        if m:  # point startxref at the wrong place, keeping the file length
            s, e = m[-1].span(1)
            bad = data[:s] + b"9" * (e - s) + data[e:]
            (broken / f"{src.stem}.badxref.pdf").write_bytes(bad)
        (broken / f"{src.stem}.truncated.pdf").write_bytes(data[: int(len(data) * 0.95)])
    manifest += [entry("broken", p) for p in sorted(broken.glob("*.pdf"))]

    (ROOT / "manifest.json").write_text(json.dumps(manifest, indent=1))
    counts = {}
    for m in manifest:
        counts[m["set"]] = counts.get(m["set"], 0) + 1
    print(f"{len(manifest)} files", counts)

if __name__ == "__main__":
    main()
