# svgmark

[![crates.io](https://img.shields.io/crates/v/svgmark.svg)](https://crates.io/crates/svgmark)
[![docs.rs](https://img.shields.io/docsrs/svgmark-core)](https://docs.rs/svgmark-core)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](https://github.com/container-registry/svgmark/blob/master/LICENSE)

svgmark turns ASCII diagrams into SVG, with inline color tags and a hand-drawn style.
It is a fork of [svgbob](https://github.com/ivanceras/svgbob).

<table>
<tr><th>diagram.bob</th><th>svgmark diagram.bob -o diagram.svg</th></tr>
<tr>
<td>

<pre>
.--------.  https  .---------.         .------.
| client |--{e}--->|   api   |--{e}--->| auth |
|  {c}   |         |   {a}   |         | {k}  |
'--------'         '----+----'         '------'
                        |
                       {e}
                        v
                   .---------.
                  ( postgres  )
                  (   {d}     )
                   '---------'

# Legend:
c = #2563eb/#dbeafe
a = #059669/#d1fae5
k = #db2777/#fce7f3
d = #b45309/#fef3c7
e = #7c3aed
</pre>

</td>
<td><img src="https://raw.githubusercontent.com/container-registry/svgmark/master/docs/readme/hero.svg" width="384" alt="Rendered diagram: client, api, auth and postgres boxes in color, joined by purple arrows"></td>
</tr>
</table>

[Homepage and gallery](https://container-registry.github.io/svgmark/) ·
[Color syntax](https://github.com/container-registry/svgmark/blob/master/examples/colors/README.md) ·
[Full reference](https://github.com/container-registry/svgmark/blob/master/llms-full.txt)

## Install

```sh
brew install container-registry/tap/svgmark   # macOS, Linux
cargo install svgmark                         # any platform with Rust
```

Binaries for macOS (arm64, x86_64), Linux (x86_64, aarch64, static musl) and Windows
(x86_64) are attached to each [release](https://github.com/container-registry/svgmark/releases)
with a `SHA256SUMS` file.

Docker (no published image yet, build it from the repository):

```sh
docker build -t svgmark https://github.com/container-registry/svgmark.git
docker run --rm -p 3000:3000 svgmark                            # HTTP service
docker run --rm -i svgmark --format png < diagram.bob > diagram.png  # CLI
```

## Usage

```sh
svgmark diagram.bob -o diagram.svg            # file to file
cat diagram.bob | svgmark > diagram.svg       # stdin to stdout
svgmark -s 'a --> b' > arrow.svg              # inline string
svgmark build -i 'docs/*.bob' -o docs/svg     # every match, one svg each
svgmark --check diagram.bob                   # report warnings only
svgmark --strict diagram.bob -o diagram.svg   # write the svg, fail on warnings
```

Exit codes: 0 success, 1 input error, 2 usage error or write failure, 3 warnings with
`--strict` or `--check`. Use `--check` in CI to catch color tags that do nothing.
`svgmark --help` lists the styling flags: `--stroke-width`, `--stroke-color`,
`--font-family`, `--font-size`, `--background`, `--scale` and more.

### Colors

Put `{name}` on a line, inside a box or right after a word, and define `name` in a
`# Legend:` block at the end of the file.

```bob
.-------.         .-------.
| build |--{ok}-->| ship  |
|  {b}  |         |  {s}  |
'-------'         '-------'

# Legend:
b = #2563eb/#dbeafe
s = #059669
ok = #16a34a
```

![Two colored boxes, build and ship, joined by a green arrow](https://raw.githubusercontent.com/container-registry/svgmark/master/docs/readme/colors.svg)

`#outline/#fill` sets both colors, a single color fills at 25 %, `{ ... }` takes raw CSS.
A tag that touches two things colors nothing and prints a warning. All placement rules:
[examples/colors](https://github.com/container-registry/svgmark/blob/master/examples/colors/README.md).

### Hand-drawn

```sh
svgmark diagram.bob --sloppiness 1 -o diagram.svg
svgmark diagram.bob --sloppiness 1 --embed-font excalifont -o diagram.svg
```

![The diagram above, drawn by hand](https://raw.githubusercontent.com/container-registry/svgmark/master/docs/readme/hero-sketch.svg)

`--sloppiness` is 0 exact, 1 artist, 2 cartoonist, as in Excalidraw. The strokes come
from a port of rough.js, seeded from the shape, so the output is reproducible. Text uses
Excalidraw's fonts when the viewer has them installed; `--embed-font excalifont` puts the
bundled Excalifont in the svg so it looks the same everywhere, and `--embed-font` also
takes a ttf, otf, woff or woff2 file. Text is fitted to the
grid, so any font keeps the alignment.

### Animation

```sh
svgmark diagram.bob --animate draw -o diagram.svg     # draws itself once, in 3 s
svgmark diagram.bob --animate "draw 5s" -o diagram.svg
svgmark diagram.bob --animate flow -o diagram.svg     # dashes run along the arrows
```

![A request flowing from a client through a gateway and an API to Postgres and a queue, drawing itself](https://raw.githubusercontent.com/container-registry/svgmark/master/examples/animation/request-flow-draw.svg)

`draw` strokes the diagram in reading order, as a hand would, and keeps the lines of one
shape together; fills and text fade in once their outline is drawn. `flow` moves dashes
along every line that ends in an arrowhead, towards it, and keeps shapes and text still.
The animation is CSS inside the svg, without JavaScript or SMIL, so it plays in an `<img>`
tag and on GitHub. It runs once, ends on the full drawing, and stays still for readers who
ask for reduced motion. Viewers without CSS animation, and png, jpeg and webp output, show
the static drawing.
[examples/animation](https://github.com/container-registry/svgmark/blob/master/examples/animation/README.md).

### Output formats

The extension of `-o` picks the format: `svg`, `png`, `jpg`/`jpeg` or `webp`.
`--format` overrides it, stdout is svg by default, and `--raster-scale` sizes raster
output as a multiple of the svg.

```sh
svgmark diagram.bob -o diagram.png
svgmark diagram.bob --format webp --raster-scale 2 > diagram.webp
```

### HTTP service

`svgmark --service` serves a [kroki](https://kroki.io/)-compatible API on port 3000
(`--port`, `--bind`, or `PORT` and `BIND`). The diagram type is `svgmark` (`svgbob` is
an alias), formats are `svg`, `png`, `jpeg` and `webp`.

| Request | Body |
|---|---|
| `GET /svgmark/{format}/{encoded}` | none; source is deflated and base64url-encoded, as in kroki |
| `POST /svgmark/{format}` | diagram source as `text/plain` |
| `POST /svgmark` | diagram source; format from the `Accept` header, such as `image/png` |
| `POST /` | JSON `{"diagram_source", "diagram_type", "output_format", "diagram_options"}` |

CLI flags become query parameters or `Kroki-Diagram-Options-*` headers in kebab case:
`?sloppiness=1&stroke-width=3&animate=draw`. `GET /` is a live editor, `/healthz` and `/metrics` are
for operations. Limits, errors and deployment:
[docs/service.md](https://github.com/container-registry/svgmark/blob/master/docs/service.md).

```sh
svgmark --service --port 3000 &
curl -s --data-binary @diagram.bob -H 'Content-Type: text/plain' \
  'http://localhost:3000/svgmark/svg?sloppiness=1' > diagram.svg
```

In Markdown, the encoded form works as an image link. Encode with
`python3 -c 'import sys,zlib,base64; print(base64.urlsafe_b64encode(zlib.compress(sys.stdin.read().encode(),9)).decode())' < diagram.bob`:

```markdown
![a to b](http://localhost:3000/svgmark/svg/eNrT1tXV1VYAAW0Qi6tGIVGhBsjStatRSFKo4dJGkwcA3zgI-A==)
```

## Syntax

svgmark reads everything svgbob reads: boxes from `+ - |` or `. ' ,` corners and Unicode
box drawing, arrows ending in `> < ^ v`, curves, circles and dashed lines. Text that is
not part of a shape stays text.

- [Homepage](https://container-registry.github.io/svgmark/): syntax walkthrough and a gallery
- [Color tags and legend](https://github.com/container-registry/svgmark/blob/master/examples/colors/README.md)
- [Full reference](https://github.com/container-registry/svgmark/blob/master/llms-full.txt): every character, tag placement, legend, CLI flags, common mistakes
- [svgbob specification](https://ivanceras.github.io/content/Svgbob/Specification.html): the base syntax

## For agents and LLMs

- [`llms.txt`](https://container-registry.github.io/svgmark/llms.txt) and
  [`llms-full.txt`](https://container-registry.github.io/svgmark/llms-full.txt) give a model
  the whole syntax in one self-contained file.
- [`skills/svgmark`](https://github.com/container-registry/svgmark/tree/master/skills/svgmark)
  is an agent skill: draw, tag, run `svgmark --check`, fix warnings, look at the result.
  For Claude Code, copy the directory to `~/.claude/skills/svgmark`.

## Library

The renderer is the `svgmark-core` crate, imported as `svgmark_core`.

```sh
cargo add svgmark-core
```

```rust
use svgmark_core::{color_warnings, to_svg, to_svg_with_settings, Settings};

// one string per line: rustdoc would hide a code line that starts with `# `
let diagram = concat!(
    "+------+\n",
    "| {db} |--->\n",
    "+------+\n",
    "\n",
    "# Legend:\n",
    "db = #2563eb/#dbeafe\n",
);

assert!(color_warnings(diagram).is_empty());
let svg = to_svg(diagram);

let sketch = to_svg_with_settings(
    diagram,
    &Settings {
        sloppiness: 1.0,
        font_family: Settings::HAND_DRAWN_FONT_FAMILY.into(),
        ..Settings::default()
    },
);
assert!(svg.starts_with("<svg") && sketch.starts_with("<svg"));
```

## Contributing

See [CONTRIBUTING.md](https://github.com/container-registry/svgmark/blob/master/CONTRIBUTING.md)
and the [code of conduct](https://github.com/container-registry/svgmark/blob/master/CODE_OF_CONDUCT.md).
Report vulnerabilities as described in
[SECURITY.md](https://github.com/container-registry/svgmark/blob/master/SECURITY.md).
Maintainers cut releases with
[RELEASING.md](https://github.com/container-registry/svgmark/blob/master/RELEASING.md).

## License and credits

svgmark is a fork of [svgbob](https://github.com/ivanceras/svgbob) by Jovansonlee Cesar
and contributors, who wrote the parser and renderer it builds on. Like svgbob it is
licensed under the [Apache License 2.0](https://github.com/container-registry/svgmark/blob/master/LICENSE);
see [NOTICE](https://github.com/container-registry/svgmark/blob/master/NOTICE).
Excalifont, used for hand-drawn text when installed or embedded, is from
[Excalidraw](https://github.com/excalidraw/excalidraw) under the SIL Open Font License.
