#!/usr/bin/env python3
"""Render examples/**/*.bob to SVG with the workspace's svgmark binary.

    render_examples.py BINARY           rewrite the committed SVGs
    render_examples.py BINARY --check   fail if any committed SVG differs from a fresh render

Every NAME.bob renders to NAME.svg. A committed variant NAME-OPTION[-OPTION].svg is re-rendered
with its options: a style name (sketch, comic) for --style, flow, draw, pulse or reveal for --animate. Adding a
variant is a matter of committing its file once.
"""

import argparse
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
STYLES = ("precise", "sketch", "comic")


def options(token):
    if token in STYLES:
        return ["--style", token]
    if token in ("flow", "draw", "pulse", "reveal"):
        return ["--animate", token]
    return None


def targets(bob):
    yield bob.with_suffix(".svg"), []
    for svg in sorted(bob.parent.glob(f"{bob.stem}-*.svg")):
        parsed = [options(t) for t in svg.stem[len(bob.stem) + 1:].split("-")]
        # another example whose name starts with this one's, such as a-b.bob next to a.bob
        if all(parsed):
            yield svg, [flag for p in parsed for flag in p]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("binary")
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    stale, count = [], 0
    tmp = pathlib.Path(tempfile.mkdtemp())
    for bob in sorted((ROOT / "examples").rglob("*.bob")):
        for svg, extra in targets(bob):
            # -o rather than stdout: stdout adds a trailing newline the file output lacks.
            # Not --strict: p1-placements.bob demonstrates the case that warns.
            subprocess.run([args.binary, str(bob), *extra, "-o", str(tmp / "out.svg")],
                           check=True, capture_output=True)
            out = (tmp / "out.svg").read_bytes()
            count += 1
            if args.check:
                if not svg.exists() or svg.read_bytes() != out:
                    stale.append(svg.relative_to(ROOT))
            else:
                svg.write_bytes(out)
    if stale:
        print("stale, run `task examples`:", *stale, sep="\n  ", file=sys.stderr)
        sys.exit(1)
    print(f"{'checked' if args.check else 'rendered'} {count} SVGs")


if __name__ == "__main__":
    main()
