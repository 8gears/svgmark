#!/usr/bin/env python3
"""Render the examples the site shows to SVG; Hugo assembles the pages from them.

    python3 site/build.py      # then: hugo --source site

Hugo cannot run svgmark, so the renders are committed under static/examples. An example
in a bob-figure or bob-render shortcode is rendered once per view in VIEWS, as NAME.svg,
NAME-sketch.svg and NAME-comic.svg, and one in bob-animations once per view in ANIMATIONS.
data/views.toml lists the same views for the templates. Which flags a view uses depends on
what `svgmark --help` lists, so the site builds with older and newer CLIs alike. Any
warning the CLI prints fails the build.
"""

import argparse
import re
import shutil
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

SITE = Path(__file__).resolve().parent
ROOT = SITE.parent
STATIC = SITE / "static"
EXAMPLES = STATIC / "examples"
CONTENT = SITE / "content"

LOGO = SITE / "logo.bob"
# the logo on a light and on a dark page, without a backdrop so it sits on either
LOGOS = {
    "logo.svg": ("--background", "transparent", "--stroke-color", "#0f172a", "--fill-color", "#0f172a", "--stroke-width", "4"),
    "logo-dark.svg": ("--background", "transparent", "--stroke-color", "#e2e8f0", "--fill-color", "#e2e8f0", "--stroke-width", "4"),
}


@dataclass(frozen=True)
class View:
    key: str
    label: str
    suffix: str
    # Each candidate is used only when the CLI lists all of its --flags; the first that fits
    # wins, and a view with no fitting candidate is left off the page.
    candidates: tuple


VIEWS = (
    View("precise", "Precise", "", ((),)),
    View("sketch", "Sketch", "-sketch", (("--style", "sketch"),)),
    View("comic", "Comic", "-comic", (("--style", "comic"),)),
)

# Looping animations of one diagram, switched like the styles.
ANIMATIONS = (
    View("flow", "Flow", "-flow", (("--animate", "flow"),)),
    View("draw", "Draw", "-draw", (("--animate", "draw"),)),
    View("pulse", "Pulse", "-pulse", (("--animate", "pulse"),)),
)

ALL_VIEWS = VIEWS + ANIMATIONS

DEFAULT_VIEW = "precise"


def find_cli(explicit):
    if explicit:
        return Path(explicit)
    candidate = ROOT / "target" / "release" / "svgmark"
    if candidate.exists():
        return candidate
    found = shutil.which("svgmark")
    if found:
        return Path(found)
    sys.exit("no svgmark binary; run: cargo build --release")


def resolve_views(cli):
    """Map each view the CLI can render to its arguments."""
    help_text = subprocess.run([str(cli), "--help"], capture_output=True, text=True, check=True).stdout
    supported = set(re.findall(r"--[a-z][a-z-]*", help_text))
    resolved = {}
    for view in ALL_VIEWS:
        for args in view.candidates:
            if all(a in supported for a in args if a.startswith("--")):
                resolved[view.key] = list(args)
                break
        else:
            print(f"view {view.key}: the CLI supports none of its flags, left out")
    return resolved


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


def svg_path(name, view):
    return EXAMPLES / f"{name}{view.suffix}.svg"


def render_all(cli, views, wanted):
    """Render every (example, view) pair in wanted and delete renders nothing uses anymore."""
    failures = []
    keep = set()
    for name, keys in sorted(wanted.items()):
        bob = EXAMPLES / f"{name}.bob"
        for view in ALL_VIEWS:
            if view.key not in keys or view.key not in views:
                continue
            svg = svg_path(name, view)
            keep.add(svg)
            problems = render(cli, bob, svg, views[view.key])
            if problems:
                failures.append(f"{bob.name} {view.key}: {problems}")
    for stale in set(EXAMPLES.glob("*.svg")) - keep:
        stale.unlink()
        print(f"removed unused {stale.name}")
    print(f"rendered {len(keep)} SVGs of {len(wanted)} examples with {cli.name}")
    return failures

SHORTCODE = re.compile(r"\{\{<\s*bob-(figure|render|animations|img|source)\s+\"?([\w-]+)")


def wanted_views():
    """The views of each example that a shortcode in the content shows."""
    wanted = {}
    for page in sorted(CONTENT.rglob("*")):
        if page.suffix not in (".md", ".html"):
            continue
        for kind, name in SHORTCODE.findall(page.read_text()):
            if not (EXAMPLES / f"{name}.bob").exists():
                sys.exit(f"{page.relative_to(SITE)} refers to missing example {name}.bob")
            keys = {
                "figure": VIEWS, "render": VIEWS, "animations": ANIMATIONS,
                "img": [v for v in VIEWS if v.key == DEFAULT_VIEW], "source": [],
            }[kind]
            wanted.setdefault(name, set()).update(v.key for v in keys)
    return wanted


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", help="path to the svgmark binary")
    args = parser.parse_args()

    cli = find_cli(args.cli)
    views = resolve_views(cli)
    failures = render_all(cli, views, wanted_views())
    for name, extra in LOGOS.items():
        problems = render(cli, LOGO, STATIC / name, extra)
        if problems:
            failures.append(f"{LOGO.name} {name}: {problems}")
    if failures:
        print("warnings from the CLI:", *failures, sep="\n  ", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
