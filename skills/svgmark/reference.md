# svgmark reference

svgmark turns plain-text diagrams (`.bob` files) into SVG. It is a fork of svgbob that adds
inline color tags (`{name}`), a `# Legend:` color shorthand and settings, and hand-drawn
styles (`sketch`, `comic`).

Fenced blocks marked `bob` render with no warnings. Blocks marked `text` show mistakes.

## 1. The grid

- The file is a grid of cells: one character is one column, one line is one row.
- A cell is 8 px wide and 16 px tall, so a box looks square when it is about twice as many
  columns wide as it is rows tall.
- Edit in a monospace font. Count columns, not what looks aligned.
- A tab is one column, whatever your editor shows. Use spaces only.
- Wide characters (CJK, most emoji) take two columns. Avoid them in drawings; put them in
  quoted text if you need them.
- Coordinates in warnings are 1-based: `line 3, column 12`.

## 2. Characters

A character is drawn when it connects to a neighbour in a way svgbob recognises; otherwise
it is text. The same character can be either, depending on its neighbours.

| Character | Becomes |
|---|---|
| `-` | horizontal line, also alone and inside words (`e-mail` gets a stroke) |
| `_` | horizontal line along the bottom of the cell |
| `=` | double horizontal line |
| `~` | dashed horizontal line |
| `- - -` | dashed line (dashes one space apart) |
| `\|` | vertical line, also alone and between words |
| `:` `!` | dashed vertical line when it continues a vertical line; text when alone |
| `/` `\` | diagonal lines, also alone and inside words (`a/b`) |
| `+` | corner or junction of lines in any direction, square |
| `.` `,` | rounded top corner, when a line leaves it sideways and another goes down |
| `'` `` ` `` | rounded bottom corner, when a line leaves it sideways and another goes up |
| `(` `)` | arc, also alone |
| `>` `<` | arrow head at the end of a horizontal line |
| `^` | arrow head at the top end of a vertical line |
| `v` `V` | arrow head at the bottom end of a vertical or diagonal line |
| `o` `O` | small / big open circle at a line end; text otherwise |
| `*` | filled circle at a line end; text otherwise |
| `#` | filled square at a line end; text otherwise |
| `<>` | diamond marker at a line end |
| `┌ ┐ └ ┘ ├ ┤ ┬ ┴ ┼ ─ │` | box drawing, as drawn; `╭ ╮ ╰ ╯` rounded, `═ ║ ╔ ╗ ╚ ╝` double |
| `▲ ▼ ◀ ▶ ► ◄` | arrow heads |
| `● ○ ◆ □ █` and similar | the shape itself |
| `"text"` | the text verbatim, never drawn; the quotes are removed |
| anything else | text |

```bob
 lines     -------   _______   =======   ~~~~~~~   - - - -

 corners   +----     .----     ,----     +----     .----
           |         |         |         '----     `----

 arrows    ----->    <-----    <---->      ^    |     \     /
                                           |    |      \   /
                                           |    v       v v

 markers   o---->    *---->    #---->    <>---->   O---->
```

## 3. Text

- Letters, digits and anything not in the table above are text, drawn in the cell they are in.
- These characters are drawn even inside words: `-` `/` `\` `|` `(` `)` `=` `+` `~`, and `_`
  as an underline. `e-mail`, `HTTP(S)`, `f(x)`, `x=1`, `C++`, `~/home`, `a/b` all get strokes.
  `.` `:` `'` `,` `*` `#` `%` between letters or digits stay text: `v1.2`, `10:30`, `don't`.
- A letter `o`, `O`, `v`, `V` or a `*` directly below or beside a line end becomes a marker or
  arrow head, also as the first letter of a word.
- Quote text to keep it as typed: `"a -> b"`. The quotes are removed, the text starts at the
  column of the opening quote, and nothing inside is drawn or read as a color tag.
- Keep one blank row or column between text and the lines around it.

```bob
+-----------------+
| "a -> b | c"    |
| "e-mail, 1/2"   |
+-----------------+
```

## 4. Shapes

### Boxes

Corners: `+` square, `.` `,` top rounded, `'` `` ` `` bottom rounded. All four walls must line
up exactly, or the shape is not closed.

```bob
+-------+   .-------.   +-------+   ┌───────┐   ╭───────╮   ╔═══════╗
| plain |   | round |   | mixed |   │ box   │   │ round │   ║ dbl   ║
+-------+   '-------'   '-------'   └───────┘   ╰───────╯   ╚═══════╝

+- - - -+   .- - - -.   +=======+
: dash  :   : dash  :   | thick |
+- - - -+   '- - - -'   +=======+
```

### Boxes that share walls

```bob
+-------+-------+
| a     | b     |
+-------+-------+
| c     | d     |
+-------+-------+
```

### Circles

Circles are recognised only in these exact forms, with blank cells around them. Larger
sizes exist, but these cover most needs:

```bob
  ()      (_)


    ,-.         .--.            _              __
   (   )       (    )         .' '.          ,'  '.
    `-'         `--'         (     )        (      )
                              `._.'          `.__.'
```

A bigger circle holds a label:

```bob
    ______
  ,'      `.
 /          \
|   label    |
|            |
 \          /
  `.______.'
```

### Diamonds, hexagons, parallelograms

```bob
    /\          ____         ________
   /  \        /    \       /       /
  /    \      /      \     /_______/
  \    /      \      /
   \  /        \____/
    \/
```

There is no cylinder shape. Draw a database as a box or a circle.

## 5. Lines and arrows

- A line ends in an arrow head when its last character is `>` `<` `^` `v` `V`.
- `|` directly under a `-` does not join it. Join lines with `+`, `.` or `'`.
- Diagonals use `/` and `\`; end them with `v` or `^`.
- Dashed: `- - ->` horizontally, `:` vertically. The head touches the last dash: `- ->`;
  `- >` draws a plain `>` character, and `animate: flow` has no arrow to run towards.

```bob
+-----+     +-----+
|  A  |---->|  B  |
+--+--+     +--+--+
   |           ^
   |           |
   '----+------'
        :
        v
     +-----+
     |  C  |
     +-----+
```

## 6. Color tags

Write `{name}` into the diagram, where `name` is a class from the `# Legend:` block. Names
start with a letter or `_` and contain only letters, digits and `_`. `{a,b}` applies several
classes. Anything else in braces, such as `{my-class}`, stays text.

The tag's own columns become blank in the output. Write tags over spaces; never insert them
into a line, since that pushes the rest of the line to the right.

### Where a tag goes, and what it colors

The rules are checked in this order. "Touching" means a drawn cell directly left or right
of the tag, or directly above or below one of its characters.

| # | Tag sits | Colors |
|---|---|---|
| 1 | on a horizontal line: `--{e}-->`, `{e}--->`, `- -{e}- ->` | that line, drawn on through the tag |
| 2 | centered on a vertical line: the name under a `\|` or `:` with the line above or below | that line, drawn on through the tag |
| 3 | right after text: `Alice{c}` | that word |
| 4 | touching nothing, inside a closed shape | the shape: fill and outline |
| 5 | touching one shape, from inside or outside: `\|{a}`, `\|DB\|{a}` | that shape |
| 6 | touching one line: `\|{e}` beside a wire, `{e}` under a `v` | that line |
| 7 | touching two or more things | nothing, and a warning |
| - | touching nothing and not inside a closed shape | nothing, and a warning |

Coloring a line follows it through corners and goes straight on through junctions, but does
not turn into branches. A colored box does not color the arrows attached to it, and a
colored arrow stops at the box.

```bob
  Inside         At a wall      Outside        Word
  .--------.     .--------.     .----.
  |  {a}   |     |{a}     |     | DB |{a}      Alice{c} and Bob{a}
  '--------'     '--------'     '----'

  Line            Dashed           Vertical   Dashed      Below a head

  ----{e}---->    - - -{e}- - ->      |          :           |
                                     {e}        {e}          v
                                      |          :          {e}
                                      v          v

# Legend:
a = seagreen
c = royalblue
e = crimson
```

### Coloring a box with an arrow attached

```bob
+-----------+          +-----------+
|  Client   |---{e}--->|  Server   |
|    {c}    |          |    {s}    |
+-----------+          +-----------+

# Legend:
c = royalblue
s = seagreen
e = crimson
```

### Nested shapes

A tag inside the outer shape, with a blank cell on every side, colors the outer shape. A tag that
touches the inner shape from outside colors the inner one. Inner shapes keep their own
background.

```bob
+------------------------------+
|  {outer}                     |
|                              |
|   +--------+    +--------+   |
|   | api    |{a} | db     |   |
|   +--------+    |  {d}   |   |
|                 +--------+   |
+------------------------------+

# Legend:
outer = slategray
a = royalblue
d = chocolate
```

### Table cells

A tag against a wall shared by two cells colors its own cell.

```bob
+----------+----------+----------+
| write{w} | read {r} |  none    |
+----------+----------+----------+

# Legend:
w = forestgreen
r = orange
```

## 7. Legend

The legend is the last block of the file:

```bob
+-----+   +-----+   +-----+
| {a} |   | {b} |   | {c} |
+-----+   +-----+   +-----+

# Legend:
style: sketch               # hand-drawn
a = crimson                 # errors

b = royalblue/royalblue(90%) # services
c = { fill: gold; stroke: brown; stroke-dasharray: 4 2; }
```

| Form | Effect |
|---|---|
| `a = COLOR` | outline, line and text in COLOR; fill a light tint of COLOR's hue |
| `a = STROKE/FILL` | outline, line and text in STROKE; fill in FILL |
| `a = STROKE/FILL/animate: A` | as above, and what is tagged `a` animates with `none`, `flow`, `draw` or `pulse`, over what `animate:` and `--animate` say; no fill: `a = STROKE/animate: A` or `a = STROKE//animate: A` |
| `a = { css }` | raw CSS for class `.a`, applied to fills, strokes and text alike |
| `style: STYLE` | `precise`, `sketch` or `comic`, as `--style` |
| `font: FAMILY` | text font, as `--font-family`; letters, digits, spaces and `, ' " - _ .` only |
| `animate: A` | as `--animate`: `flow`, `draw`, `pulse`, `reveal` or `none`, with an optional duration such as `draw 3s`; `draw 3s once` draws one time and stays drawn |

`animate:` and `--animate` move the arrows only, except `reveal`, which draws the whole
diagram. A class's own `animate:` moves what the
class is on, and wins: a tagged arrow line takes its whole arrow along; a tagged shape's
outline marches (`flow`), draws itself as one pen stroke (`draw`) or fades (`pulse`), and
its fill and the text in it show when it is whole or fade with it. `reveal` is for the
whole diagram, not a class.

- COLOR is one of the 148 CSS color names (`steelblue`, `tomato`), `#hex`, `rgb()`,
  `hsl()` or `oklch(L C H)`: `royalblue`, `#2563eb`, `rgb(37 99 235)`, `oklch(55% 0.2 262)`.
  Transparency is not supported; use `{ css }` for it.
- `COLOR(L%)` is COLOR at OKLCH lightness L, the same hue mixed toward white or black:
  `blue(95%)` is a pale blue, `gold(45%)` a dark gold. `db = blue/blue(95%)` is a typical
  box.
- The tint of a single color is its hue at lightness 94 % and low chroma, so black text
  on it stays readable. Text tagged with the class is drawn in COLOR, darkened as far as
  needed for 4.5:1 contrast against the background.
- An explicit FILL is used as given, but warns when the outline has less than 3:1 contrast
  against it, or black text less than 4.5:1. `a = gold/lightyellow` warns
  ``legend entry `a`: outline `gold` against its fill has contrast 1.4:1, below 3:1; try `gold(65%)` ``.
  Text inside a filled shape keeps the diagram's text color: pick a light fill for it.
- Colors are computed in OKLCH and written to the svg as `#rrggbb`.
- The header is `# Legend:`. Then one `name = value` or `key: value` per line, in any order.
- `key: value` lines set the whole diagram. A flag on the command line (`--style`,
  `--font-family`) wins over them. An unknown key or a bad value warns, for example
  ``legend setting `style`: unknown style "wobbly", use precise, sketch or comic; ignored``,
  and is ignored. A `font:` turns off the Excalifont that `sketch` embeds.
- Blank lines are allowed. A comment goes at the end of an entry and needs a space on both
  sides of the `#`: `a = red   # errors`. `a = red #errors` is not a comment: it ends the
  legend there, and the entries after it are lost.
- Everything after the `# Legend:` line is never drawn.
- A tag whose name is not in the legend draws nothing and warns
  ``tag class `z` is not defined in the `# Legend:`; ignored``. A legend that cannot be read
  at all therefore shows up as one such warning per tag name.

## 8. Command line

```
svgmark --check diagram.bob                  # validate only
svgmark --strict diagram.bob -o diagram.svg  # render, fail on warnings
```

| Flag | Default | Effect |
|---|---|---|
| `-o, --output FILE` | stdout | where to write the svg |
| `--check` | | write nothing; exit 3 if there are warnings. Use this to validate a diagram |
| `--strict` | | write the svg, then exit 3 if there are warnings |
| `-s` | | read the diagram from the argument, `\n` for new lines |
| (no input) | | read the diagram from stdin |
| `--style S` | `precise` | `precise` exact lines; `sketch` hand-drawn with Excalifont embedded; `comic` looser strokes with Comic Sans. Overrides the legend's `style:` |
| `--stroke-width N` | 2 | line width |
| `--font-family F` | the style's | text font; overrides the legend's `font:`. Defaults: precise `Iosevka Fixed, monospace`, sketch `Excalifont, Virgil, cursive`, comic `'Comic Sans MS', 'Comic Neue', 'Chalkboard SE', cursive` |
| `--embed-font FILE` | | embed a ttf, otf, woff or woff2 in the svg so it renders the same everywhere |
| `--font-size N` | 14 | text size |
| `--stroke-color C` | black | color of uncolored lines |
| `--fill-color C` | black | color of solid markers |
| `--background C` | white | background color |
| `--scale N` | 1 | scales the whole svg |
| `--animate A` | none | looping on the arrows, as Excalidraw Animate: `flow` marching dashes (1 s per dash), `draw` each arrow draws itself and holds (2 s), `pulse` fades (1.5 s); a two-headed arrow flows back and forth and draws from its middle. `reveal` draws the whole diagram once (3 s). A duration such as `draw 3s` sets the cycle (0.1 to 20 s; reveal 0.5 to 30 s); svg only, png/jpeg/webp stay static |

Exit codes: 0 ok, 1 input error, 2 usage or write error, 3 warnings (only with `--check` or
`--strict`; without them warnings exit 0).

- Problems with color tags and legend settings are printed to stderr, one line each, and
  the tag or setting is ignored:
  ```
  svgmark: tag `{x}` at line 19, column 88 touches 2 different shapes or lines; move it so it touches one; ignored
  svgmark: tag `{a}` at line 9, column 3 is not inside a closed shape; ignored
  svgmark: tag class `z` is not defined in the `# Legend:`; ignored
  ```
  Line and column are 1-based and point at the `{`. The undefined-class warning has no
  position; search the diagram for `{z`.
- Hand-drawn output is seeded from the shapes, so the same input gives the same svg.
- Text is fitted to its cells, so any font keeps the alignment.

Install with one of these. The registry project is not live yet; until then only the last one
works, or an archive from https://github.com/8gears/svgmark/releases if the release has one for
your platform. svgmark is not distributed on crates.io: `--index` names the registry, and does not
go with `--git`.

```sh
brew install 8gears/tap/svgmark
cargo install --index sparse+https://8gears.container-registry.com/pkg/cargo/svgmark/ svgmark
cargo install --git https://github.com/8gears/svgmark svgmark   # from source
```

Or run the image `8gears.container-registry.com/svgmark/svgmark`. For the binaries, run
`oras pull 8gears.container-registry.com/svgmark/dist:latest`.

## 9. Common mistakes

### A tag touching two things

```text
+---+   +---+
| A |{x}| B |      warns: touches 2 different shapes or lines
+---+   +---+

# Legend:
x = gold
```

Fix: move the tag inside the shape, or leave a blank cell between it and everything else
it should not color.

```bob
+-------+   +---+
| A {x} |   | B |
+-------+   +---+

# Legend:
x = gold
```

### A word instead of a shape

`| DB{a} |` colors the word `DB`, not the box. Put a space before the tag: `| DB {a} |`.

### Columns shifted by an edit

Typing a tag into an existing line, instead of over its spaces, moves the right wall. The
box is then open: it renders broken, the fill leaks out, and nothing warns.

```text
+-------+
| {b}    |      the right wall moved one column
+-------+

# Legend:
b = blue
```

Fix: after every edit, check that each row of a shape has its walls in the same columns.
Write the tag over spaces: `| {b}   |`.

### Misaligned walls

Same symptom as above: a wall one column off leaves the shape open. A tag inside an open
shape either warns `is not inside a closed shape` or fills the wrong area.

### Letters read as shapes

```text
   |
   o       the o becomes a circle at the end of the line
  robot
```

```text
   |        |        |
   |        |        |
   via      Vote     *nix     v, V become arrow heads, * a dot
```

Fix: keep text one blank row or column away from lines, or quote it: `"o"`.

### Line characters in text

`T-junction`, `e-mail`, `HTTP(S)`, `POST /login`, `x=1` draw strokes through the text, with
no warning. Quote them: `"POST /login"`.

### A tag on plain text

A tag with nothing to color, such as `{r} request` in open space, warns `is not inside a
closed shape`. For a color key, tag a sample line or a small box (see Patterns).

### Color stops at a T-junction

A line tag colors the line straight through a junction but not its branches. To color a
branch, tag the branch itself.

```bob
+-----{a}-----+
|             |
+------+------+
       |
      {b}
       v
+-------------+
|             |
+-------------+

# Legend:
a = crimson
b = royalblue
```

### Legend entries lost

A comment without a space after the `#` (`a = red #note`), or any line that is not
`name = value`, ends the legend. Every tag that uses a lost entry then warns `tag class ...
is not defined`. Fix the line; write comments as ` # note`.

### Tabs and non-monospace editing

A tab is one column. A diagram that looks aligned in a proportional font is not. Use spaces
and count columns.

## 10. Patterns

### Sequence diagram

Lifelines leave the header boxes through a `+` in the bottom wall. Labels go on the row
above the arrow. Responses are dashed.

```bob
+---------+       +---------+
| Client  |       | Server  |
|  {c}    |       |  {s}    |
+----+----+       +----+----+
     |                 |
     |  "GET /items"   |
     |-----{r}-------->|
     |                 |
     |  200 OK         |
     |<- - -{p}- - - - |
     |                 |

# Legend:
c = royalblue
s = seagreen
r = royalblue
p = crimson
```

### Arrows between boxes, and a color key

An arrow can leave a box through a `+` in its wall and end with `v` right above the next
box. A color key is a tagged sample line or box with a label beside it.

```bob
+----------------+
|  Web      {w}  |
+-------+--------+
        |
       {h}
        v
+----------------+
|  App      {a}  |
+----------------+

 ---{h}--->  HTTP      +---+
                       |{w}|  web tier
                       +---+

# Legend:
w = royalblue
a = blueviolet
h = royalblue
```

### State machine

`*` above a line is a start dot, `(_)` is an end state. A back edge runs below the boxes
with `'` corners; one tag colors all of it.

```bob
     *
     |
     v
.---------.         .---------.         .---------.
| created |--{f}--->|  paid   |--{f}--->| shipped |--{f}-->  (_)
'---------'   pay   '---------'   ship  '----+----'
                         ^                   |
                         |                   |
                         '-------{b}---------'
                                return

# Legend:
f = royalblue
b = chocolate
```

### Venn diagram, two sets

Two of the 7-row circles, exactly 10 columns apart, overlap as true circles. Closer, one
of them breaks into arcs; a third circle that touches another breaks too. The overlap is
narrow, so its label goes below the circles.

```bob
      ______    ______
    ,'      `.,'      `.
   /         /\         \
  |   dev   |  |   ops   |
  |         |  |         |
   \         \/         /
    `.______.'`.______.'

         DevOps
```

### Heatmap

A tag in each cell fills that cell. One legend entry per value band.

```bob
         Mon   Tue   Wed   Thu
       +-----+-----+-----+-----+
  9:00 | {l}2| {m}5| {h}9| {m}6|
       +-----+-----+-----+-----+
 12:00 | {m}4| {h}8| {h}9| {h}7|
       +-----+-----+-----+-----+
 15:00 | {l}1| {m}4| {m}5| {l}2|
       +-----+-----+-----+-----+

# Legend:
l = lightsteelblue
m = orange
h = crimson
```

### Radar

The values are one closed shape with a tag inside, which fills it. The axes stop one
column short of the shape: an axis that touches it joins the shape to the outer ring, and
the fill floods the ring instead.

```bob
                          speed
           .----------------+----------------.
          /                 |                 \
         /                  |                  \
        /                  /\                   \
       /                  /  \                   \
      /       .----------'    '---------.         \
cost +------ |          {v}              | ------+ scale
      \       '------.          .-------'         /
       \              \        /                 /
        \              '------'                 /
         \                  |                  /
          '-----------------+-----------------'
                          safety

# Legend:
v = crimson
```

### Line chart

Join the points with `/`, `\` and `-`. A slope drawn with `.'` renders as broken dashes.

```bob
  ^
  |                                       *
  |                          *           /
  |                         / \         /
  |                  *     /   \       /
  |                 / \   /     *-----*
  |                /   \ /
  |         *-----*     *
  |        /
  |  *----*
  +------------------------------------------->
     Jan   Feb   Mar   Apr   May   Jun   Jul
```
