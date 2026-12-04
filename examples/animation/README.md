# Animation

```
svgmark request-flow.bob --animate flow -o request-flow-flow.svg
svgmark request-flow.bob --animate draw -o request-flow-draw.svg
svgmark request-flow.bob --animate pulse -o request-flow-pulse.svg
svgmark request-flow.bob --animate reveal -o request-flow-reveal.svg
```

`flow`, `draw` and `pulse` loop on the arrows, as
[Excalidraw Animate](https://github.com/8gears/excalidraw-animate) does. `reveal` draws the
whole diagram once.

| `--animate` | Effect | Default cycle |
|---|---|---|
| `none` | a static drawing, the default | |
| `flow` | dashes march along each arrow, towards its head | 1 s per dash |
| `draw` | each arrow draws itself from its tail, or from its middle when it has two heads; its heads appear when it is whole, it holds, and starts again | 2 s |
| `pulse` | each arrow, head included, fades to a quarter and back | 1.5 s |
| `reveal` | the whole diagram is drawn once in reading order, top to bottom and left to right | 3 s |

A duration sets the cycle: `--animate "draw 3s"`, `flow 0.5s` (0.1 to 20 s; `reveal` 0.5 to
30 s). A legend line `animate: flow` does the same as the option, which wins over it.

`flow`: request-flow-flow.svg

![flow](request-flow-flow.svg)

`draw`: request-flow-draw.svg

![draw](request-flow-draw.svg)

`pulse`: request-flow-pulse.svg

![pulse](request-flow-pulse.svg)

`reveal`: request-flow-reveal.svg, hand-drawn in request-flow-sketch-reveal.svg

![reveal](request-flow-reveal.svg)

![reveal, hand-drawn](request-flow-sketch-reveal.svg)

How it behaves:

- An arrow is the lines that lead to an arrowhead, walked back from it. A line that runs
  into a junction is followed straight on only. Shape outlines, text, and lines without an
  arrowhead stay still.
- An arrow with a head at both ends goes both ways: `flow` marches three dashes towards
  one head and back towards the other, `draw` starts in its middle and grows towards both
  heads at once.
- The dashes of a dashed line, `- - ->`, and the two halves of a line around its label,
  `<-- data -->`, are one arrow. An arrowhead needs to touch its line: `- ->`, not `- >`.
  Arrows that meet at an arrowhead, as in `A --> B --> C`, stay apart.
- `flow` lays one dash pattern along the whole arrow, so its pieces move as one line. The
  dashes of a dashed line are already dashes, so they slide along it instead, one dash and
  gap per cycle, or back and forth on a two-headed arrow.
- `reveal` moves its pen on to what a line touches before returning to reading order, so
  a box is drawn as one stroke and an arrow ends in its head. Each stroke takes time in
  proportion to its length. A colored fill and tagged text fade in right after their
  outline; other text after the shape around it, else after the nearest line.
- It is CSS in the svg's own `<style>`, no JavaScript and no SMIL, so it plays in an
  `<img>` tag and on GitHub. Each element's hidden state exists only inside `@keyframes`:
  viewers without CSS animation, readers with `prefers-reduced-motion: reduce`, and png,
  jpeg and webp output show the static drawing.
- The service takes the option `animate`, as a query parameter, a
  `Kroki-Diagram-Options-Animate` header on `POST`, or in the JSON `diagram_options`.
