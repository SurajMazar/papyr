"""Scores papyr's text against pdf.js's getTextContent on the corpus.

Run after `run_spike.py --engines pdfjstext,papyrtext`. For each page where
pdf.js found text it reports:

- chars: similarity of the characters with all whitespace removed (what was
  extracted, ignoring spacing);
- words: similarity of the whitespace-separated words (spacing decisions);
- lines: similarity of the lines (where line ends fall);
- exact: the text is equal after collapsing each run of whitespace.

"all" counts every page pdf.js found text on; "opened" leaves out files papyr
could not open at all (a decoding gap, such as BrotliDecode, not a text one).

Similarities are difflib ratios (2 * matches / total length). Overall figures
weight each page by its pdf.js character count.

usage: python3 -I scripts/compare_text.py [--worst 15]
"""
import argparse
import json
import re
from difflib import SequenceMatcher
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RES = ROOT / "results"

def safe(id_):
    return re.sub(r"[^A-Za-z0-9._-]", "_", id_)

def plain(items):
    return "".join(i["str"] + ("\n" if i["eol"] else "") for i in items)

def ratio(a, b):
    if a == b:
        return 1.0
    return SequenceMatcher(None, a, b, autojunk=False).ratio()

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--worst", type=int, default=15)
    a = ap.parse_args()
    manifest = json.loads((ROOT / "corpus/manifest.json").read_text())
    rows = []
    missing = 0
    for it in manifest:
        ref = RES / "renders/pdfjstext" / safe(it["id"]) / "text.json"
        got = RES / "renders/papyrtext" / safe(it["id"]) / "text.json"
        if not ref.exists():
            continue
        ref_pages = {p["page"]: p["items"] for p in json.loads(ref.read_text())["pages"]}
        got_pages = {p["page"]: p["items"] for p in json.loads(got.read_text())["pages"]} if got.exists() else {}
        for n, items in ref_pages.items():
            r = plain(items)
            if not r.strip():
                continue
            g = plain(got_pages[n]) if n in got_pages else ""
            if n not in got_pages:
                missing += 1
            rc, gc = re.sub(r"\s+", "", r), re.sub(r"\s+", "", g)
            rw, gw = r.split(), g.split()
            rl = [l.strip() for l in r.split("\n") if l.strip()]
            gl = [l.strip() for l in g.split("\n") if l.strip()]
            rows.append({
                "id": it["id"], "set": it["set"], "page": n, "n": len(rc), "opened": got.exists(),
                "chars": ratio(rc, gc), "words": ratio(rw, gw), "lines": ratio(rl, gl),
                "exact": " ".join(rw) == " ".join(gw),
            })
    def score(rs):
        t = sum(r["n"] for r in rs)
        return {"pages": len(rs), "chars_total": t, "exact": sum(r["exact"] for r in rs),
                **{k: round(sum(r[k] * r["n"] for r in rs) / t, 4) for k in ["chars", "words", "lines"]}}
    out = {"pages_missing": missing, "all": score(rows),
           "opened": score([r for r in rows if r["opened"]])}
    out["by_set"] = {s: score([r for r in rows if r["set"] == s]) for s in sorted({r["set"] for r in rows})}
    worst = sorted(rows, key=lambda r: (r["chars"], r["words"]))[: a.worst]
    out["worst"] = [{k: (round(v, 3) if isinstance(v, float) else v) for k, v in r.items()} for r in worst]
    (RES / "text_summary.json").write_text(json.dumps(out, indent=1))
    print(json.dumps({k: v for k, v in out.items() if k != "worst"}, indent=1))
    for r in out["worst"]:
        print(r)

if __name__ == "__main__":
    main()
