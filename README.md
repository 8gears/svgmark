<h1><picture><source media="(prefers-color-scheme: dark)" srcset="site/logo-dark.svg"><img alt="svgmark" src="site/logo.svg" width="420"></picture></h1>

[![Release](https://img.shields.io/github/v/release/8gears/svgmark)](https://github.com/8gears/svgmark/releases)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](https://github.com/8gears/svgmark/blob/master/LICENSE)

**Beautiful Diagrams for Humans and AI Who Prefer Plain Text for Everything.**

svgmark converts plain text ASCII diagrams into colorful or animated SVGs. Plain text,
in-place diagrams, easy to read, edit and keep current, which on top can turn into
beautiful SVGs when desired.

<img src="https://raw.githubusercontent.com/8gears/svgmark/master/docs/readme/hero-sketch.svg" width="528" alt="Hand-drawn diagram: a plain text box holding a small ASCII diagram, an arrow to svgmark, an arrow to svg">

Rendered with `svgmark diagram.bob --style sketch -o diagram.svg` from this plain text:

```text
  .------------------.
  |    plain text    |        .-----------.        .------------.
  |                  |        |           |        |            |
  | "+---+    +---+" |--{e}-->|  svgmark  |--{e}-->|    svg     |
  | "| a |--->| b |" |        |    {m}    |        |    {s}     |
  | "+---+    +---+" |        '-----------'        '------------'
  |       {t}        |
  '------------------'

# Legend:
animate: flow
t = slategray
m = blueviolet
s = seagreen
e = royalblue
```

[Homepage and gallery](https://svgmark.dev/) ·
[Online editor](https://svgmark.dev/editor/) ·
[Color syntax](https://github.com/8gears/svgmark/blob/master/examples/colors/README.md) ·
[Full reference](https://github.com/8gears/svgmark/blob/master/llms-full.txt)

## Install

From the first registry release on, everything is hosted in the public project `svgmark` on
[8gears.container-registry.com](https://8gears.container-registry.com). No login is needed.

| Artifact | Location |
|---|---|
| Container image | `8gears.container-registry.com/svgmark/svgmark` |
| Binaries | `8gears.container-registry.com/svgmark/dist` |
| Crates | `8gears.container-registry.com/pkg/cargo/svgmark/` |

The Homebrew formula is in the git repository `8gears/homebrew-tap` and downloads the binaries
from the registry.

The registry project is not live yet, so `brew` and every command that names
8gears.container-registry.com fail for now. Until then, take an archive from a
[GitHub release](https://github.com/8gears/svgmark/releases) that has one for your platform, or build
from source:

```sh
cargo install --git https://github.com/8gears/svgmark svgmark
```

Homebrew, on macOS and Linux:

```sh
brew install 8gears/tap/svgmark
```

Cargo, on any platform with Rust. svgmark is not distributed on crates.io, so name the
registry with `--index`:

```sh
cargo install --index sparse+https://8gears.container-registry.com/pkg/cargo/svgmark/ svgmark
```

Container image, for linux/amd64 and linux/arm64:

```sh
docker run --rm -p 3000:3000 8gears.container-registry.com/svgmark/svgmark          # HTTP service
docker run --rm -i 8gears.container-registry.com/svgmark/svgmark --format png < diagram.bob > diagram.png  # CLI
```

Binaries for macOS (arm64, x86_64), Linux (x86_64, aarch64, static musl) and Windows (x86_64),
with an SBOM per archive and a `SHA256SUMS` file. This downloads all platforms with [oras](https://oras.land); use a
version instead of `latest` to pin one:

```sh
oras pull 8gears.container-registry.com/svgmark/dist:latest
```

Each [GitHub release](https://github.com/8gears/svgmark/releases) carries the same files.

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
b = royalblue
s = seagreen
ok = forestgreen
```

![Two colored boxes, build and ship, joined by a green arrow](https://raw.githubusercontent.com/8gears/svgmark/master/docs/readme/colors.svg)

A color is any of the 148 CSS color names, `#hex`, `rgb()`, `hsl()` or `oklch()`. A
single color outlines in that color and fills with a light tint of its hue, `outline/fill`
sets both, `blue(95%)` is blue at OKLCH lightness 95 %, and `{ ... }` takes raw CSS. The
colors are computed in OKLCH, so tints keep the hue, and written to the SVG as hex. An
outline or text that loses contrast against an explicit fill prints a warning.
A tag that touches two things colors nothing and prints a warning. All placement rules:
[examples/colors](https://github.com/8gears/svgmark/blob/master/examples/colors/README.md).

### Hand-drawn

```sh
svgmark diagram.bob --style sketch -o diagram.svg
svgmark diagram.bob --style comic -o diagram.svg
```

![The diagram above in the comic style](https://raw.githubusercontent.com/8gears/svgmark/master/docs/readme/hero-comic.svg)

`--style` is `precise` (the default), `sketch` or `comic`. `sketch` draws like
Excalidraw's artist setting and embeds the bundled Excalifont (25 KB), so the svg looks
the same everywhere. `comic` draws looser and uses Comic Sans where the viewer has it.
The strokes come from a port of rough.js, seeded from the shape, so the output is
reproducible. `--font-family` replaces the style's font and turns the embedding off;
`--embed-font` takes a ttf, otf, woff or woff2 file. Text is fitted to the grid, so any
font keeps the alignment.

A diagram can carry its own settings as `key: value` lines in the legend. Flags given on
the command line win over them:

```text
# Legend:
style: sketch
font: Virgil, cursive
b = #2563eb/#dbeafe
```

### Animation

```sh
svgmark diagram.bob --animate flow -o diagram.svg     # dashes march along the arrows
svgmark diagram.bob --animate draw -o diagram.svg     # each arrow draws itself, in a loop
svgmark diagram.bob --animate pulse -o diagram.svg    # arrows fade out and in
svgmark diagram.bob --animate "draw 3s" -o diagram.svg
svgmark diagram.bob --animate reveal -o diagram.svg   # the whole diagram draws itself once
```

![A request flowing from a client through a gateway and an API to Postgres and a queue](https://raw.githubusercontent.com/8gears/svgmark/master/examples/animation/request-flow-flow.svg)

`flow`, `draw` and `pulse` loop on the arrows, as
[Excalidraw Animate](https://github.com/8gears/excalidraw-animate) does: each arrow moves
towards its head; an arrow with a head at both ends flows back and forth, and draws from
its middle towards both heads. A dashed
line, and a line split by its label, count as one arrow. Boxes and text stay still.
`reveal` strokes the whole diagram once in reading order, as a hand would. A legend line
`animate: flow` does the same as the option. A color entry can animate its own class,
whatever the diagram does, boxes included: `db = royalblue/lavender/animate: draw 3s`,
`q = crimson/animate: pulse` or `s = gray/animate: none`. A tagged line takes its whole
arrow along. The animation is CSS inside the svg, without
JavaScript or SMIL, so it plays in an `<img>` tag and on GitHub. Readers who ask for
reduced motion, viewers without CSS animation, and png, jpeg and webp output get the
static drawing.
More in [examples/animation](https://github.com/8gears/svgmark/blob/master/examples/animation/README.md).

### Diagrams in Markdown

`svgmark md` renders every ` ```svgmark ` block in Markdown files (` ```svgbob ` works too)
and puts the image under it. The source stays in the file, hidden in an HTML comment, so
it is edited where it is used and re-rendered on the next run:

````markdown
<!--
```svgmark
.---.    .---.
| a |--–>| b |
'---'    '---'
```
-->
![diagram](README-1.svg)
````

```sh
svgmark md docs/*.md                                    # svg files next to each .md
svgmark md --check docs/*.md                            # CI: exit 3 if anything is stale
svgmark md --url https://kroki.io/svgbob/svg docs/*.md  # link a kroki-compatible service
svgmark md --embed inline docs/*.md                     # the svg in the page (not on GitHub)
```

A fence that is not in a comment yet is put in one. `-->` inside a diagram would end the
comment, so it is written as `-–>` (an en dash in the middle) and rendered as `-->`.
Notes after the fence inside the comment and the image's alt text are kept. Running it
twice changes nothing.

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
`?style=sketch&stroke-width=3&animate=flow`. `GET /` is a live editor, `/healthz` and `/metrics` are
for operations. Limits, errors and deployment:
[docs/service.md](https://github.com/8gears/svgmark/blob/master/docs/service.md).

```sh
svgmark --service --port 3000 &
curl -s --data-binary @diagram.bob -H 'Content-Type: text/plain' \
  'http://localhost:3000/svgmark/svg?style=sketch' > diagram.svg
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

- [Homepage](https://svgmark.dev/): syntax walkthrough and a gallery
- [Color tags and legend](https://github.com/8gears/svgmark/blob/master/examples/colors/README.md)
- [Full reference](https://github.com/8gears/svgmark/blob/master/llms-full.txt): every character, tag placement, legend, CLI flags, common mistakes
- [svgbob specification](https://ivanceras.github.io/content/Svgbob/Specification.html): the base syntax

## For agents and LLMs

- [`llms.txt`](https://svgmark.dev/llms.txt) and
  [`llms-full.txt`](https://svgmark.dev/llms-full.txt) give a model
  the whole syntax in one self-contained file.
- [`skills/svgmark`](https://github.com/8gears/svgmark/tree/master/skills/svgmark)
  is an agent skill: draw, tag, run `svgmark --check`, fix warnings, look at the result.
  For Claude Code, copy the directory to `~/.claude/skills/svgmark`.

## Library

The renderer is the `svgmark-core` crate, imported as `svgmark_core`. Add the registry to
`.cargo/config.toml` in your project:

```toml
[registries.svgmark]
index = "sparse+https://8gears.container-registry.com/pkg/cargo/svgmark/"
```

```sh
cargo add svgmark-core --registry svgmark
```

The registry project is not live yet; until then, use the git repository:

```sh
cargo add svgmark-core --git https://github.com/8gears/svgmark
```

```rust
use svgmark_core::{color_warnings, to_svg, to_svg_with_settings, Settings, Style};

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
        style: Some(Style::Sketch),
        ..Settings::default()
    },
);
assert!(svg.starts_with("<svg") && sketch.contains("@font-face"));
```

## Contributing

See [CONTRIBUTING.md](https://github.com/8gears/svgmark/blob/master/CONTRIBUTING.md)
and the [code of conduct](https://github.com/8gears/svgmark/blob/master/CODE_OF_CONDUCT.md).
Report vulnerabilities as described in
[SECURITY.md](https://github.com/8gears/svgmark/blob/master/SECURITY.md).
Maintainers cut releases with
[RELEASING.md](https://github.com/8gears/svgmark/blob/master/RELEASING.md).

## License and credits

svgmark is a fork of [svgbob](https://github.com/ivanceras/svgbob) by Jovansonlee Cesar
and contributors, who wrote the parser and renderer it builds on. Like svgbob it is
licensed under the [Apache License 2.0](https://github.com/8gears/svgmark/blob/master/LICENSE);
see [NOTICE](https://github.com/8gears/svgmark/blob/master/NOTICE).
Excalifont, used for hand-drawn text when installed or embedded, is from
[Excalidraw](https://github.com/excalidraw/excalidraw) under the SIL Open Font License.
