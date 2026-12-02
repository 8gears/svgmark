# Colors and hand-drawn rendering

## Inline color tags

A `{name}` tag colors what it is on, inside of, or touching. `name` is a class from the
`# Legend:` block. Rules are checked in order:

| Tag sits | Colors |
|---|---|
| on a line: `--{e}-->`, `- -{e}- ->`, or centered on a `\|`, `:` or `│` | the line, drawn on through the tag |
| right after text: `Alice{c}` | the word |
| touching nothing | the closed shape it is in: fill and outline |
| touching one thing (left, right, directly above or below) | that shape, from inside or outside, or that line |
| touching two or more | nothing, with a warning on stderr |

`{a,b}` applies several classes. Following a line stops at junctions, except straight on,
so a colored box does not color the arrows attached to it.

`p1-placements.bob` shows every rule.

## Legend shorthand

```
# Legend:
a = #059669              # outline and text color, fill at 25 %
b = #2563eb/#dbeafe      # outline color / fill color
c = { fill: gold; }      # raw css, as before
```

## Legend settings

`key: value` lines set the whole diagram and can sit anywhere between the entries:

```
# Legend:
style: sketch            # precise, sketch or comic
font: Virgil, cursive    # letters, digits, spaces and , ' " - _ . only
animate: draw 4s         # kept for animation
db = #2563eb/#dbeafe
```

`--style` and `--font-family` on the command line win over these lines, which win over the
style's defaults. An unknown key or a bad value warns (exit 3 with `--strict` or `--check`)
and is ignored.

## Hand-drawn

```
svgmark diagram.bob --style sketch --stroke-width 2
svgmark diagram.bob --style comic
```

`precise` draws exact lines, `sketch` like Excalidraw's artist and `comic` looser still.
Strokes are drawn with a port of rough.js and seeded from the shape's coordinates, so
output is reproducible. Each example here has a `-sketch.svg` and a `-comic.svg` render.

| Style | Default font |
|---|---|
| `precise` | `Iosevka Fixed, monospace` |
| `sketch` | `Excalifont, Virgil, cursive`, with the bundled Excalifont (25 KB) embedded |
| `comic` | `'Comic Sans MS', 'Comic Neue', 'Chalkboard SE', cursive` |

A `--font-family` or a legend `font:` replaces the style's font and turns the embedding
off. To embed a font of your own:

```
svgmark diagram.bob --style comic --embed-font ComicNeue-Regular.ttf
```

`--embed-font` takes ttf, otf, woff or woff2, or `excalifont` for the bundled one, and
works with any style. Text is fitted to its cells, so any font keeps the alignment.
