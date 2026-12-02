#!/usr/bin/env python3
"""Render every ```bob and ```text block of the given docs to svg and png.

```bob blocks must render without a warning; ```text blocks show mistakes and are only
rendered, for looking at. Look at the PNGs: many defects do not warn.

usage: check_docs.py OUTDIR DOC... (binary: $SVGMARK, else this repo's target/release
       build, else svgmark or svgbob_cli on PATH)
"""
import os, re, shutil, subprocess, sys, pathlib

ROOT = pathlib.Path(__file__).resolve().parents[3]


def binary():
    # this repo's build first: a globally installed binary may predate the docs
    for candidate in (os.environ.get("SVGMARK"), ROOT / "target/release/svgmark",
                      ROOT / "target/release/svgbob_cli", shutil.which("svgmark"), shutil.which("svgbob_cli")):
        if candidate and pathlib.Path(candidate).exists():
            return str(candidate)
    sys.exit("no svgmark binary found; set SVGMARK")


def main():
    cli = binary()
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    failed = 0
    for doc in map(pathlib.Path, sys.argv[2:]):
        blocks = re.findall(r"^```(bob|text)\n(.*?)^```", doc.read_text(), re.S | re.M)
        for n, (lang, body) in enumerate(blocks):
            name = f"{doc.stem}-{n:02d}-{lang}"
            bob, svg, png = (out / f"{name}.{ext}" for ext in ("bob", "svg", "png"))
            bob.write_text(body)
            r = subprocess.run([cli, str(bob), "-o", str(svg)], capture_output=True, text=True)
            if shutil.which("rsvg-convert") and svg.exists():
                subprocess.run(["rsvg-convert", "-z", "1.5", "-b", "white", str(svg), "-o", str(png)], check=True)
            warning = r.stderr.strip()
            bad = lang == "bob" and bool(warning or r.returncode)
            failed += bad
            print(f"{'FAIL' if bad else 'ok  '} {name} {warning}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
