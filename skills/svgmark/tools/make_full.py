#!/usr/bin/env python3
"""Rebuild llms-full.txt at the repo root from SKILL.md's workflow and reference.md.

Run after every change to either file: llms-full.txt is never edited by hand.
"""
import pathlib

SKILL_DIR = pathlib.Path(__file__).resolve().parents[1]
ROOT = SKILL_DIR.parents[1]

HEADER = """# svgmark

> svgmark renders plain-text ASCII diagrams (`.bob` files) to SVG. It is a fork of svgbob that adds inline color tags (`{name}`) defined in a `# Legend:` block, legend settings (`style:`, `font:`), and hand-drawn styles (`--style sketch`, `--style comic`). This file is the complete reference for writing correct diagrams.

Homepage: https://container-registry.github.io/svgmark/
Source: https://github.com/container-registry/svgmark

"""


def main():
    ref = (SKILL_DIR / "reference.md").read_text()
    skill = (SKILL_DIR / "SKILL.md").read_text()
    body = ref[ref.index("Fenced blocks"):]
    workflow = skill[skill.index("## Workflow"):skill.index("Patterns for sequence")].rstrip()
    workflow = workflow.replace("[reference.md](reference.md)", "this file")
    (ROOT / "llms-full.txt").write_text(HEADER + workflow + "\n\n" + body)


if __name__ == "__main__":
    main()
