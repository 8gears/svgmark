---
name: svgmark
description: Draw diagrams as plain-text ASCII art and render them to SVG with svgmark (an svgbob fork with inline color tags and hand-drawn style). Use when asked to create, edit, color or render a diagram, flowchart, architecture sketch, sequence diagram, state machine or box-and-arrow figure as an SVG, when working on `.bob` files, or when the user mentions svgmark or svgbob.
---

# svgmark

svgmark turns a text diagram (`.bob` file) into an SVG. Boxes, lines and arrows are drawn
with ASCII characters; `{name}` tags color them, using colors from a `# Legend:` block at the
end of the file. Full syntax, every character, and known pitfalls: [reference.md](reference.md).
Read it before your first diagram.

## Workflow

1. **Draw** the diagram in a `.bob` file. Spaces only, no tabs. Count columns: every row of a
   box must have its walls in the same columns. Leave one blank row or column between text
   and lines. Quote text that contains `-` `/` `\` `|` `(` `)` `=` `+` `~`, or that starts
   with `o`, `v`, `V`, `*` right under a line: `"POST /login"`, `"HTTP(S)"`.
2. **Color** with tags. Write each tag over spaces, never insert it into a line.
   - inside a box, touching nothing but that box's own walls: `| {db} |` fills and outlines
     the box; in a box that contains other boxes, keep a blank cell between the tag and them
   - on a line: `---{e}--->`, or centered under a `|`
   - right after a word: `Alice{u}` colors the word
   - a tag must touch at most one thing; touching two warns and does nothing
   - a tag on plain text in open space has nothing to color and warns; for a color key,
     tag a sample line `---{e}--->` or a small box
   - define every tag name in the legend, the last block of the file, one per line, no
     comments, no blank lines:
     ```
     # Legend:
     db = #b45309/#fef3c7
     e = #dc2626
     ```
3. **Check, then render**.
   ```sh
   svgmark --check diagram.bob                 # no output; exit 3 if any warning
   svgmark --strict diagram.bob -o diagram.svg # writes the svg; exit 3 if any warning
   ```
   If `svgmark` is not installed, install it with `cargo install --git
   https://github.com/container-registry/svgmark svgmark`. Older builds are called
   `svgbob_cli`: same flags, but no `--check` or `--strict`, and warnings exit 0, so run
   `svgbob_cli diagram.bob -o diagram.svg` and check stderr yourself.
   Hand-drawn: add `--sloppiness 1`.
4. **Treat any warning as a failure.** A warning on stderr (exit 3 with `--check`/`--strict`)
   means a tag was ignored. Each warning names the line and column of the tag. Fix it and
   check again until there are none.
5. **Look at the result.** Many mistakes render without a warning.
   ```sh
   rsvg-convert -z 2 -b white diagram.svg -o diagram.png
   ```
   Open the PNG and check:
   - every box is closed and its fill stays inside it
   - arrows point where intended, and nothing else turned into an arrow or a dot
     (a word starting with `v` or `o` under a line, `-` or `/` inside text)
   - every tag colored what you meant, and no shape is filled solid black (an undefined
     tag name)
   Fix the `.bob` and repeat from step 3.

Patterns for sequence diagrams, state machines, arrows into boxes and color keys are at the
end of [reference.md](reference.md). Worked diagrams: [examples/](examples/).

## Starting point

```bob
+-----------+          +-----------+          .-----------.
|  Browser  |---{h}--->|    API    |---{q}--->| Postgres  |
|   {c}     |  HTTPS   |   {a}     |   SQL    |   {d}     |
+-----------+          +-----+-----+          '-----------'
                             |
                            {q}
                             v
                       +-----------+
                       |   Cache   |
                       |   {k}     |
                       +-----------+

# Legend:
c = #2563eb/#dbeafe
a = #7c3aed/#ede9fe
d = #b45309/#fef3c7
k = #dc2626/#fee2e2
h = #2563eb
q = #64748b
```
