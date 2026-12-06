#!/usr/bin/env python3
"""Render site/examples/*.bob to SVG and assemble the static site.

    python3 site/build.py                 # render SVGs, regenerate site/index.html
    python3 site/build.py --out _site     # also assemble a deployable directory

Each example is rendered once per view in VIEWS, as NAME.svg, NAME-sketch.svg and
NAME-comic.svg, and an {{animations:NAME}} marker once per view in ANIMATIONS. Which flags a view uses depends on what `svgmark --help` lists, so the
site builds with older and newer CLIs alike. Any warning the CLI prints fails the build.
"""

import argparse
import html
import re
import shutil
import subprocess
import sys
from dataclasses import dataclass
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

LOGO = SITE / "logo.bob"
# the logo on a light and on a dark page, without a backdrop so it sits on either
LOGOS = {
    "logo.svg": ("--background", "transparent", "--stroke-color", "#0f172a", "--fill-color", "#0f172a", "--stroke-width", "4"),
    "logo-dark.svg": ("--background", "transparent", "--stroke-color", "#e2e8f0", "--fill-color", "#e2e8f0", "--stroke-width", "4"),
}

STATIC = ["index.html", "style.css", "site.js", "favicon.svg", *LOGOS]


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
SOURCE = "source"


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


def svg_size(path):
    head = path.read_text()[:400]
    width = re.search(r'<svg[^>]*\swidth="([\d.]+)"', head)
    height = re.search(r'<svg[^>]*\sheight="([\d.]+)"', head)
    return round(float(width.group(1))), round(float(height.group(1)))


def command(name, args):
    quoted = [f'"{a}"' if any(c in a for c in " ',") else a for a in args]
    return " ".join(["svgmark", f"{name}.bob", *quoted])


class Page:
    def __init__(self, views):
        self.views = views
        self.used = {}

    def need(self, name, keys):
        if not (EXAMPLES / f"{name}.bob").exists():
            sys.exit(f"template refers to missing example {name}.bob")
        self.used.setdefault(name, set()).update(keys)

    def collect(self, match):
        kind, name = match.group(1), match.group(2)
        if kind in ("figure", "render", "sketch", "img"):
            self.need(name, [v.key for v in VIEWS] if kind != "img" else [DEFAULT_VIEW])
        elif kind == "animations":
            self.need(name, [v.key for v in ANIMATIONS])
        elif kind == "source":
            self.need(name, [])
        else:
            sys.exit(f"unknown template marker {match.group(0)}")
        return ""

    def expand(self, match):
        kind, name = match.group(1), match.group(2)
        if kind == "figure":
            return self.switcher(name, with_source=True)
        if kind == "render":
            return self.switcher(name, with_source=False)
        if kind == "sketch":
            return self.switcher(name, with_source=False, default="sketch")
        if kind == "animations":
            return self.switcher(name, with_source=True, views=ANIMATIONS, default="flow", group="a")
        if kind == "source":
            return html.escape((EXAMPLES / f"{name}.bob").read_text().rstrip("\n"))
        width, height = svg_size(EXAMPLES / f"{name}.svg")
        return (
            f'<img src="examples/{name}.svg" width="{width}" height="{height}" '
            f'alt="{name} rendered" loading="lazy">'
        )

    def switcher(self, name, with_source, views=VIEWS, default=DEFAULT_VIEW, group="v"):
        """One figure, one view visible at a time, switched by CSS radio tabs.

        The radios work without JavaScript; site.js upgrades them to an ARIA tablist.
        """
        tabs = [(SOURCE, "Source")] if with_source else []
        tabs += [(v.key, v.label) for v in views if v.key in self.views]
        group = f"{group}-{name}"
        radios, labels, panels = [], [], []
        for key, label in tabs:
            rid = f"{group}-{key}"
            checked = " checked" if key == default else ""
            radios.append(
                f'<input type="radio" class="view-radio r-{key}" name="{group}" id="{rid}" '
                f'value="{key}"{checked}>'
            )
            labels.append(f'<label for="{rid}" class="view-tab t-{key}" id="{rid}-tab">{label}</label>')
            panels.append(self.panel(name, key, label, rid))
        return (
            f'<figure class="views" data-example="{name}">'
            + "".join(radios)
            + f'<div class="view-tabs" role="radiogroup" aria-label="{name} view">'
            + "".join(labels)
            + '</div><div class="view-panels">'
            + "".join(panels)
            + "</div>"
            + "</figure>"
        )

    def panel(self, name, key, label, rid):
        attrs = f'class="view-panel p-{key}" id="{rid}-panel" data-view="{key}"'
        if key == SOURCE:
            bob = EXAMPLES / f"{name}.bob"
            source = html.escape(bob.read_text().rstrip("\n"))
            return (
                f"<div {attrs}>"
                f'<pre class="src">{source}</pre>'
                f'<div class="view-caption"><a href="examples/{bob.name}" download>{bob.name}</a></div>'
                f"</div>"
            )
        view = next(v for v in ALL_VIEWS if v.key == key)
        svg = svg_path(name, view)
        width, height = svg_size(svg)
        cmd = html.escape(command(name, self.views[key]))
        return (
            f'<div {attrs}>'
            f'<a class="view-frame" href="examples/{svg.name}" style="aspect-ratio:{width}/{height};max-width:{width}px">'
            f'<img src="examples/{svg.name}" width="{width}" height="{height}" '
            f'alt="{name} diagram, {label.lower()}" loading="lazy"></a>'
            f'<div class="view-caption"><code>{cmd}</code></div>'
            f"</div>"
        )


MARKER = re.compile(r"\{\{(\w+):([\w-]+)\}\}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", help="path to the svgmark binary")
    parser.add_argument("--out", type=Path, help="assemble the deployable site here")
    args = parser.parse_args()

    cli = find_cli(args.cli)
    page = Page(resolve_views(cli))
    template = TEMPLATE.read_text()
    MARKER.sub(page.collect, template)
    failures = render_all(cli, page.views, page.used)
    for name, extra in LOGOS.items():
        problems = render(cli, LOGO, SITE / name, extra)
        if problems:
            failures.append(f"{LOGO.name} {name}: {problems}")
    if failures:
        print("warnings from the CLI:", *failures, sep="\n  ", file=sys.stderr)
        sys.exit(1)
    INDEX.write_text(MARKER.sub(page.expand, template))
    if args.out:
        assemble(args.out.resolve())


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


if __name__ == "__main__":
    main()
