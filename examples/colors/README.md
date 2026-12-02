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

## Hand-drawn

```
svgbob_cli diagram.bob --sloppiness 1 --stroke-width 2
```

`--sloppiness` 0 is exact, 1 artist, 2 cartoonist, as in Excalidraw. Strokes are drawn with
a port of rough.js and seeded from the shape's coordinates, so output is reproducible.
