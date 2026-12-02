#!/usr/bin/env python3
"""Render site/examples/*.bob to SVG and assemble the static site.

    python3 site/build.py                 # render SVGs, regenerate site/index.html
    python3 site/build.py --out _site     # also assemble a deployable directory

Every example is rendered twice: crisp (<name>.svg) and with --sloppiness 1
(<name>-sketch.svg). Any warning the CLI prints fails the build.
"""

import argparse
import html
import re
import shutil
import subprocess
import sys
from pathlib import Path

SITE = Path(__file__).resolve().parent
ROOT = SITE.parent
EXAMPLES = SITE / "examples"
TEMPLATE = SITE / "template.html"
INDEX = SITE / "index.html"

# Files written by another branch; copied when present, never required.
EXTRA_FILES = {
    "llms.txt": "llms.txt",
    "llms-full.txt": "llms-full.txt",
    "skills/svgmark/SKILL.md": "skill/SKILL.md",
}

STATIC = ["index.html", "style.css", "favicon.svg"]

STACK_ABOVE_PX = 600


def find_cli(explicit):
    if explicit:
        return Path(explicit)
    # The CLI is being renamed from svgbob_cli to svgmark; accept either.
    for name in ("svgmark", "svgbob_cli"):
        candidate = ROOT / "target" / "release" / name
        if candidate.exists():
            return candidate
    for name in ("svgmark", "svgbob_cli"):
        found = shutil.which(name)
        if found:
            return Path(found)
    sys.exit("no svgmark or svgbob_cli binary; run: cargo build --release")


def render(cli, bob, svg, extra):
    result = subprocess.run(
        [str(cli), str(bob), "-o", str(svg), *extra],
        capture_output=True,
        text=True,
    )
    problems = result.stderr.strip()
    if result.returncode != 0 and not problems:
        problems = f"exit code {result.returncode}"
    return problems


def render_all(cli):
    failures = []
    bobs = sorted(EXAMPLES.glob("*.bob"))
    for bob in bobs:
        for suffix, extra in (("", []), ("-sketch", ["--sloppiness", "1"])):
            svg = bob.with_name(f"{bob.stem}{suffix}.svg")
            problems = render(cli, bob, svg, extra)
            if problems:
                failures.append(f"{bob.name}{suffix}: {problems}")
    print(f"rendered {len(bobs)} examples with {cli.name}")
    return failures


def figure(name, sketch_only=False):
    bob = EXAMPLES / f"{name}.bob"
    if not bob.exists():
        sys.exit(f"template refers to missing example {bob.name}")
    alt = f"{name} diagram"
    crisp = (
        f'<figure><a href="examples/{name}.svg"><img src="examples/{name}.svg" alt="{alt}, crisp" loading="lazy"></a>'
        f"<figcaption>crisp</figcaption></figure>"
    )
    sketch = (
        f'<figure><a href="examples/{name}-sketch.svg"><img src="examples/{name}-sketch.svg" alt="{alt}, hand-drawn" loading="lazy"></a>'
        f"<figcaption>--sloppiness 1</figcaption></figure>"
    )
    source = html.escape(bob.read_text())
    # Side by side would shrink wide diagrams below readable size, so stack those.
    width = re.search(r'<svg[^>]*\swidth="([\d.]+)"', (EXAMPLES / f"{name}.svg").read_text())
    layout = "pair stack" if width and float(width.group(1)) > STACK_ABOVE_PX else "pair"
    return (
        f'<div class="{layout}">{crisp}{sketch}</div>'
        f'<details><summary>source: {bob.name}</summary><pre class="src">{source}</pre></details>'
    )


def expand(match):
    kind, name = match.group(1), match.group(2)
    if kind == "figure":
        return figure(name)
    if kind == "source":
        return html.escape((EXAMPLES / f"{name}.bob").read_text().rstrip("\n"))
    if kind == "img":
        return f'<img src="examples/{name}.svg" alt="{name} rendered" loading="lazy">'
    if kind == "sketch":
        return f'<img src="examples/{name}-sketch.svg" alt="{name} hand-drawn" loading="lazy">'
    sys.exit(f"unknown template marker {match.group(0)}")


def build_index():
    text = TEMPLATE.read_text()
    out = re.sub(r"\{\{(\w+):([\w-]+)\}\}", expand, text)
    INDEX.write_text(out)


def assemble(out):
    if out.exists():
        shutil.rmtree(out)
    (out / "examples").mkdir(parents=True)
    for name in STATIC:
        shutil.copy2(SITE / name, out / name)
    for f in EXAMPLES.iterdir():
        if f.suffix in (".svg", ".bob"):
            shutil.copy2(f, out / "examples" / f.name)
    for src, dest in EXTRA_FILES.items():
        if (ROOT / src).exists():
            (out / dest).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / src, out / dest)
            print(f"copied {src} -> {dest}")
        else:
            print(f"skipped {src}: not in this checkout")
    (out / ".nojekyll").touch()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", help="path to the svgmark or svgbob_cli binary")
    parser.add_argument("--out", type=Path, help="assemble the deployable site here")
    args = parser.parse_args()

    failures = render_all(find_cli(args.cli))
    if failures:
        print("warnings from the CLI:", *failures, sep="\n  ", file=sys.stderr)
        sys.exit(1)
    build_index()
    if args.out:
        assemble(args.out.resolve())


if __name__ == "__main__":
    main()
