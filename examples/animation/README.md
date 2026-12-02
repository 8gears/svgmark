# Animation

```
svgmark request-flow.bob --animate draw -o request-flow-draw.svg
svgmark request-flow.bob --animate "draw 5s" -o request-flow-draw.svg
svgmark request-flow.bob --animate flow -o request-flow-flow.svg
```

| `--animate` | Effect |
|---|---|
| `none` | a static drawing, the default |
| `draw` | strokes are drawn once in reading order, top to bottom and left to right, in 3 s |
| `draw 5s` | the same in 5 s (0.5 to 30 s) |
| `flow` | dashes run along every line that ends in an arrowhead, towards it, forever |

`draw`: request-flow-draw.svg, hand-drawn in request-flow-sloppiness1-draw.svg

![draw](request-flow-draw.svg)

![draw, hand-drawn](request-flow-sloppiness1-draw.svg)

`flow`: request-flow-flow.svg

![flow](request-flow-flow.svg)

How it behaves:

- A line is drawn along its length, and its pen moves on to what it touches before
  returning to reading order, so a box is drawn as one stroke and an arrow ends in its head.
  Each stroke takes time in proportion to its length.
- Colored strokes are drawn with the shape they color. A colored fill and tagged text fade
  in right after their outline; other text after the shape around it, else after the
  nearest line.
- `flow` animates lines that lead to an arrowhead. Shape outlines, text, and lines without
  an arrowhead stay still. A line that runs into a junction is followed straight on only.
- It is CSS in the svg's own `<style>`, no JavaScript and no SMIL, so it plays in an
  `<img>` tag and on GitHub. Each element's hidden state exists only inside `@keyframes`:
  viewers without CSS animation, readers with `prefers-reduced-motion: reduce`, png, jpeg
  and webp output, and the last frame all show the static drawing.
- The service takes the option `animate`, as a query parameter, a
  `Kroki-Diagram-Options-Animate` header on `POST`, or in the JSON `diagram_options`.
