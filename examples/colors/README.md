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
a = seagreen               # outline and text color, fill a light tint of it
b = royalblue/lavender     # outline color / fill color
c = blue/blue(95%)         # fill: blue at OKLCH lightness 95 %
d = oklch(55% 0.15 160)    # also #hex, rgb() and hsl()
e = { fill: gold; }        # raw css, as before
```

A color is one of the 148 CSS color names, `#hex`, `rgb()`, `hsl()` or `oklch(L C H)`.
Every color is converted to OKLCH, the space Campfire builds its palette in, and variants
are made by changing the lightness, which keeps the hue:

- `COLOR(L%)` sets the lightness and mixes the chroma toward white or black by the same
  amount, as `color-mix(in oklab, ...)` would: `blue(95%)` is a pale blue. Keeping the full
  chroma instead gives the most saturated color sRGB has at that lightness, which reads as
  a different color (`seagreen(98%)` turns mint). A color still outside sRGB loses chroma
  until it fits; lightness and hue stay.
- A single color fills with its hue at lightness 94 % and a third of its chroma, at most
  0.04, about what Tailwind's 100 shades have. With a light `--stroke-color` the fill is
  dark instead (lightness 30 %), so the diagram's text stays readable on it.
- Text tagged with the class is drawn in the outline color, darkened (or lightened on a
  dark `--background`) until it has 4.5:1 contrast against the background.
- An explicit fill is used as given. If the outline has less than 3:1 contrast against it,
  or black text less than 4.5:1 (WCAG 2), svgmark warns and suggests a lightness that
  passes; `--strict` and `--check` exit 3 on it.
- Text inside a filled shape is not switched to a light color on a dark fill: it is plain
  diagram text, not tagged, and a light fill is what the shorthand produces by default.
  The warning catches the dark fill instead.
- The SVG gets `#rrggbb`: resvg, which renders png, jpeg and webp, does not read `oklch()`.

## Legend settings

`key: value` lines set the whole diagram and can sit anywhere between the entries:

```
# Legend:
style: sketch            # precise, sketch or comic
font: Virgil, cursive    # letters, digits, spaces and , ' " - _ . only
animate: flow            # flow, draw, pulse or reveal, on the arrows
db = blue/blue(95%)
q = crimson/animate: pulse   # what is tagged {q} pulses instead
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
