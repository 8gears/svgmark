//! Coloring of diagrams with inline tags: `{name}` written into the diagram itself.
//!
//! Every tag resolves into one of three operations:
//! - region: flood fill the enclosed whitespace around a cell, fill it and color its outline
//! - flood: follow a connected line from a cell and color it
//! - word: color a run of text
use crate::{
    buffer::{
        cell_buffer::{CellBuffer, Span},
        fragment_buffer::{
            sketch::{self, Sketch},
            FragmentBuffer,
        },
    },
    fragment::CellText,
    Cell, Fragment, Merge, Point, Settings,
};
use sauron::{
    html::attributes::{attr, classes},
    svg::{attributes::d, path},
    Node,
};
use std::{
    cell::RefCell,
    rc::Rc,
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    f32::consts::{PI, TAU},
};

const HORIZONTAL_LINE_CHARS: &[char] =
    &['-', '=', '~', '_', '─', '═', '━', '┄', '┅', '╌'];

/// Class of an endorsed shape that bounds a colored region. Its fill is drawn below it,
/// so the shape itself must not fill, even when the legend css gives its class a fill.
pub(crate) const OUTLINE_ROLE: &str = "bob-outline";

/// Tolerance, in cell units, for two fragment ends to count as touching.
const EPSILON: f32 = 0.05;

/// Fill pieces are grown by this much so that neighbouring pieces overlap and
/// the renderer's anti-aliasing leaves no hairline seams between them.
const GROW: f32 = 0.04;

/// Removes the classes not in `defined` from the tags, and the tags left without any;
/// returns the names removed, each once, in the order they appear.
pub(crate) fn keep_defined_classes(ops: &mut Vec<Op>, defined: &[String]) -> Vec<String> {
    let mut undefined: Vec<String> = vec![];
    ops.retain_mut(|op| {
        let (Op::Free { classes, .. } | Op::Flood { classes, .. }) = op;
        for name in classes.iter().filter(|c| !defined.contains(c)) {
            if !undefined.contains(name) {
                undefined.push(name.clone());
            }
        }
        classes.retain(|c| defined.contains(c));
        !classes.is_empty()
    });
    undefined
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Op {
    /// a tag that is not on a horizontal line, now blank cells `start..=end` of `row`;
    /// what it colors depends on what is drawn around it, see `Canvas::free_tag`
    Free { row: i32, start: i32, end: i32, classes: Vec<String> },
    /// color the line passing through this cell
    Flood { seed: Cell, classes: Vec<String> },
}

#[derive(Debug, Clone)]
enum Fill {
    /// convex polygons in cell units, to be drawn as one path
    Pieces(Vec<Vec<(f32, f32)>>),
    /// an endorsed rect or circle that bounds the region exactly; it gets the classes
    /// itself, as tags always did, which keeps its own fill and z-order
    Shape(Fragment),
}

enum FreeTag {
    Region(RegionFill),
    Line(Cell),
    Word(Cell),
}

#[derive(PartialEq)]
enum Touched {
    /// the line around the region the tag sits in
    Own,
    /// another closed shape, by its cells
    Shape(BTreeSet<Cell>),
    /// a line, by its fragments
    Line(Vec<Fragment>),
}

const VERTICAL_LINE_CHARS: &[char] = &['|', ':', '│', '┃', '║', '┆', '┇', '╎', '┊', '┋'];

/// The cell of a vertical line that runs through a tag, such as `{a}` centered on a `|`.
/// One brace is not enough to stand for the line, so the cell must be inside the braces.
/// One side must be the line itself (`|`, `:`, or an arrow head pointing along it); the
/// other may be anything a line joins, such as the edge of a box. Two horizontal edges,
/// as in a one-row box, are never enough.
fn on_vertical_line(cb: &CellBuffer, row: i32, start: i32, end: i32) -> Option<(Cell, char)> {
    let at = |x: i32, y: i32| cb.get(&Cell::new(x, y)).copied();
    (start + 1..end).find_map(|x| {
        let (above, below) = (at(x, row - 1)?, at(x, row + 1)?);
        let is_vertical = |c: char| VERTICAL_LINE_CHARS.contains(&c);
        let line_above = is_vertical(above) || "^▲".contains(above);
        let line_below = is_vertical(below) || "vV▼".contains(below);
        // anything with an arm reaching down to the tag, or up to it
        let joins_above = line_above || "+.,-=_─═━┌┐┬├┤┼╭╮╷╤╥".contains(above);
        let joins_below = line_below || "+'`-=─═━└┘┴├┤┼╰╯╵╧╨".contains(below);
        let box_drawing = |c: char| ('\u{2500}'..='\u{257f}').contains(&c);
        let ch = [above, below].into_iter().find(|c| is_vertical(*c)).unwrap_or(
            if box_drawing(above) || box_drawing(below) { '│' } else { '|' },
        );
        ((line_above || line_below) && joins_above && joins_below).then_some((Cell::new(x, row), ch))
    })
}

/// a set of cells of the canvas, as one flag per cell, for the searches that visit most of it
struct Mask {
    lo: Cell,
    hi: Cell,
    width: usize,
    bits: Vec<bool>,
}

impl Mask {
    fn index(&self, c: Cell) -> Option<usize> {
        let inside = c.x >= self.lo.x && c.x <= self.hi.x && c.y >= self.lo.y && c.y <= self.hi.y;
        inside.then(|| (c.y - self.lo.y) as usize * self.width + (c.x - self.lo.x) as usize)
    }

    fn contains(&self, c: Cell) -> bool {
        self.index(c).map_or(false, |i| self.bits[i])
    }

    fn insert(&mut self, c: Cell) {
        if let Some(i) = self.index(c) {
            self.bits[i] = true;
        }
    }
}

/// the part of a region's fill that does not depend on where in it a tag sits
struct Geometry {
    /// the region with everything it encloses
    inside: BTreeSet<Cell>,
    walls: BTreeSet<Cell>,
    open_holes: Vec<Fill>,
    outline: Vec<Fragment>,
    pieces: Vec<Vec<(f32, f32)>>,
}

struct RegionFill {
    /// the empty cells of the region, which tell two regions apart
    cells: BTreeSet<Cell>,
    /// the cells of the line that encloses the region, not of shapes nested in it
    walls: BTreeSet<Cell>,
    fill: Fill,
    outline: Vec<Fragment>,
    /// closed shapes nested in the region, painted back with the background
    /// so they stay as they were drawn
    punches: Vec<Fill>,
}

impl Fill {
    fn area(&self) -> f32 {
        match self {
            Fill::Shape(shape) => shape_area(shape),
            Fill::Pieces(pieces) => pieces.iter().map(|p| polygon_area(p)).sum(),
        }
    }
}

/// The colored overlay of a diagram, ready to be rendered
#[derive(Debug, Default, Clone)]
pub struct ColorLayer {
    fills: Vec<(Vec<String>, Fill)>,
    strokes: Vec<(Vec<String>, Vec<Fragment>)>,
    texts: Vec<(Vec<String>, CellText)>,
    punches: Vec<Fill>,
    pub(crate) warnings: Vec<String>,
}

/// Removes `{a}` / `{a,b}` tags from one line of the diagram, returning the
/// cleaned line and the operations the tags stand for.
///
/// - on a horizontal line (`--{a}-->`, `{a}---`): colors that line
/// - anywhere else: decided once the whole diagram is known, see `Canvas::free_tag`
/// A tag none of whose classes is in `defined` stays in the line as text, and its
/// classes are added to `undefined`: `GET /users/{id}` must not lose its `{id}`.
pub(crate) fn extract_tags(
    row: usize,
    line: &str,
    defined: &[String],
    undefined: &mut Vec<String>,
) -> (String, Vec<Op>) {
    let mut chars: Vec<char> = line.chars().collect();
    let mut ops = vec![];
    let row = row as i32;
    let is_hline =
        |c: Option<char>| c.map_or(false, |c| HORIZONTAL_LINE_CHARS.contains(&c));
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '{' {
            i += 1;
            continue;
        }
        let close = chars[i + 1..]
            .iter()
            .position(|c| *c == '}')
            .map(|p| i + 1 + p);
        let parsed = close.and_then(|close| {
            let inner: String = chars[i + 1..close].iter().collect();
            parse_tag_classes(&inner).map(|classes| (close, classes))
        });
        let Some((close, classes)) = parsed else {
            i += 1;
            continue;
        };
        if !classes.iter().any(|c| defined.contains(c)) {
            for name in classes {
                if !undefined.contains(&name) {
                    undefined.push(name);
                }
            }
            i = close + 1;
            continue;
        }
        let left = i.checked_sub(1).map(|l| chars[l]);
        let right = chars.get(close + 1).copied();
        let right_is_drawn = right.map_or(false, |c| !c.is_whitespace());
        let in_word = |at: Option<usize>| {
            at.and_then(|at| chars.get(at)).map_or(false, |c| c.is_alphanumeric())
        };
        // `my_var{a}` and `{a}_id` are words, not lines
        let left_is_line = is_hline(left) && !(left == Some('_') && in_word(i.checked_sub(2)));
        let right_is_line = is_hline(right) && !(right == Some('_') && in_word(Some(close + 2)));

        let op = if left_is_line {
            // keep the line going through the tag when it goes on after it, dashed if it
            // is dashed (`- -{a}- -`): dashes stay on the columns of the dashes before the
            // tag, and the column next to a dash after it stays blank, so an even-length
            // tag cannot join two dashes into one
            let dashed = i >= 3 && chars[i - 2] == ' ' && is_hline(Some(chars[i - 3]));
            for (k, c) in chars[i..=close].iter_mut().enumerate() {
                let dash_column = k % 2 == 1 && !(i + k == close && is_hline(right));
                *c = match (right_is_drawn, dashed) {
                    (false, _) => ' ',
                    (true, true) if !dash_column => ' ',
                    (true, _) => left.unwrap(),
                };
            }
            Op::Flood { seed: Cell::new(i as i32 - 1, row), classes }
        } else if right_is_line {
            chars[i..=close].iter_mut().for_each(|c| *c = ' ');
            Op::Flood { seed: Cell::new(close as i32 + 1, row), classes }
        } else {
            chars[i..=close].iter_mut().for_each(|c| *c = ' ');
            // after a wide character the cell to the left is its padding, which is never
            // stored; start the tag on it so the word to its left is found
            let start = if left == Some('\0') { i - 1 } else { i };
            Op::Free { row, start: start as i32, end: close as i32, classes }
        };
        ops.push(op);
        i = close + 1;
    }
    (chars.into_iter().collect(), ops)
}

fn parse_tag_classes(inner: &str) -> Option<Vec<String>> {
    let classes: Vec<String> =
        inner.split(',').map(|c| c.trim().to_string()).collect();
    let valid = |c: &String| {
        let mut chars = c.chars();
        chars
            .next()
            .map_or(false, |ch| ch.is_ascii_alphabetic() || ch == '_')
            && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    };
    classes.iter().all(valid).then_some(classes)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Empty,
    Text,
    Wall,
}

/// The per-cell drawing fragments of the whole diagram, in absolute cell units
struct Canvas {
    fragments: BTreeMap<Cell, Vec<Fragment>>,
    /// The drawn fragments of each wall cell, text left out. Where endorsing an arc
    /// changed the drawing, these are what is drawn there instead: the arc in the cells
    /// it was drawn for, and the characters around it as they are drawn without those
    /// cells. Regions, strokes and fill edges then follow the plain drawing.
    walls: HashMap<Cell, Vec<Fragment>>,
    shapes: Vec<Fragment>,
    lo: Cell,
    hi: Cell,
    /// The geometry of each region, keyed by the region's first cell. Every tag asks for
    /// the region it is in and for the shapes next to it, and each region resolves its
    /// holes, so the same region comes up many times, and its geometry takes walks over
    /// the whole canvas. Only this part is shared: the rest depends on the tag's own cell.
    geometries: RefCell<HashMap<Cell, Rc<Geometry>>>,
    joins: RefCell<HashMap<(Cell, Cell), bool>>,
}

impl Canvas {
    fn new(cb: &CellBuffer) -> Self {
        let mut fragments = BTreeMap::new();
        let mut redrawn = HashMap::new();
        let spans: Vec<Span> = cb.into();
        for span in spans {
            fragments.extend(drawn_per_cell(span.clone()));
            redrawn.extend(redrawn_around_arcs(span));
        }
        let shapes = cb
            .into_shapes_fragment()
            .into_iter()
            .map(|fs| fs.fragment)
            .collect();
        let (lo, hi) = cb.bounds().unwrap_or((Cell::new(0, 0), Cell::new(0, 0)));
        let mut walls: HashMap<Cell, Vec<Fragment>> = fragments
            .iter()
            .filter(|(_, frags)| frags.iter().any(|f| f.as_cell_text().is_none()))
            .map(|(cell, frags)| {
                let drawn = frags.iter().filter(|f| f.as_cell_text().is_none()).cloned().collect();
                (*cell, drawn)
            })
            .collect();
        walls.extend(redrawn);
        // one cell of margin so an open region can be detected by reaching it
        Self {
            fragments,
            walls,
            geometries: RefCell::default(),
            joins: RefCell::default(),
            shapes,
            lo: Cell::new(lo.x.min(0) - 1, lo.y.min(0) - 1),
            hi: Cell::new(hi.x + 1, hi.y + 1),
        }
    }

    fn kind(&self, cell: Cell) -> Kind {
        if self.walls.contains_key(&cell) {
            Kind::Wall
        } else if self.fragments.contains_key(&cell) {
            Kind::Text
        } else {
            Kind::Empty
        }
    }

    fn drawn(&self, cell: Cell) -> Vec<Fragment> {
        self.walls.get(&cell).cloned().unwrap_or_default()
    }

    fn in_bounds(&self, c: Cell) -> bool {
        c.x >= self.lo.x && c.x <= self.hi.x && c.y >= self.lo.y && c.y <= self.hi.y
    }

    fn on_margin(&self, c: Cell) -> bool {
        c.x == self.lo.x || c.x == self.hi.x || c.y == self.lo.y || c.y == self.hi.y
    }

    fn flood4(&self, start: Cell, pass: impl Fn(Cell) -> bool) -> BTreeSet<Cell> {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        seen.insert(start);
        while let Some(c) = queue.pop_front() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let n = Cell::new(c.x + dx, c.y + dy);
                if self.in_bounds(n) && pass(n) && seen.insert(n) {
                    queue.push_back(n);
                }
            }
        }
        seen
    }

    /// two neighbouring wall cells are connected when a fragment end of one touches the other
    fn connected(&self, a: Cell, b: Cell) -> bool {
        let key = if a < b { (a, b) } else { (b, a) };
        if let Some(joined) = self.joins.borrow().get(&key) {
            return *joined;
        }
        let (Some(fa), Some(fb)) = (self.walls.get(&a), self.walls.get(&b)) else {
            return false;
        };
        let joined = fa.iter().any(|x| fb.iter().any(|y| touches(x, y)));
        self.joins.borrow_mut().insert(key, joined);
        joined
    }

    fn connected_neighbours(&self, c: Cell) -> Vec<Cell> {
        let mut next: Vec<Cell> = neighbours8(c)
            .filter(|n| self.kind(*n) == Kind::Wall && self.connected(c, *n))
            .collect();
        next.extend(self.dash_neighbours(c));
        next
    }

    /// The next dash of a dashed line `- - -`, across the one empty cell between them.
    /// Two solid lines a space apart (`--- ---`) stay separate: at least one of the two
    /// cells has to be a lone dash.
    fn dash_neighbours(&self, c: Cell) -> Vec<Cell> {
        let is_hdash = |cell: Cell| {
            self.kind(cell) == Kind::Wall
                && self
                    .drawn(cell)
                    .iter()
                    .any(|f| ends(f).map_or(false, |(a, b)| (a.1 - b.1).abs() < EPSILON))
        };
        let is_lone = |cell: Cell| {
            self.kind(Cell::new(cell.x - 1, cell.y)) != Kind::Wall
                && self.kind(Cell::new(cell.x + 1, cell.y)) != Kind::Wall
        };
        if !is_hdash(c) {
            return vec![];
        }
        [-1, 1]
            .into_iter()
            .filter_map(|dx| {
                let gap = Cell::new(c.x + dx, c.y);
                let other = Cell::new(c.x + 2 * dx, c.y);
                (self.kind(gap) == Kind::Empty && is_hdash(other) && (is_lone(c) || is_lone(other)))
                    .then_some(other)
            })
            .collect()
    }

    /// What a tag that is not on a horizontal line colors:
    /// 1. right after text (`Alice{a}`): the word
    /// 2. touching nothing: the closed shape it sits in
    /// 3. touching one shape, from inside or outside (`|Bob|{a}`): that shape
    /// 4. touching one line (`|{a}`, `{a}` under a `v`): that line
    /// 5. touching more than one: nothing, since any choice would be a guess
    ///
    /// Touching means drawn in a cell left or right of the tag, or right above or below it.
    /// A tag on a vertical line is turned into a line tag before this, see `on_vertical_line`.
    fn free_tag(&self, row: i32, start: i32, end: i32) -> Result<FreeTag, String> {
        let left = Cell::new(start - 1, row);
        if self.kind(left) == Kind::Text {
            return Ok(FreeTag::Word(left));
        }
        let own = self.region(Cell::new(start, row));
        let touched = [left, Cell::new(end + 1, row)]
            .into_iter()
            .chain((start..=end).flat_map(|x| [Cell::new(x, row - 1), Cell::new(x, row + 1)]))
            .filter(|c| self.kind(*c) == Kind::Wall);
        let mut found: Vec<(Touched, Cell)> = vec![];
        for t in touched {
            let what = match &own {
                Ok(region) if region.walls.contains(&t) => Touched::Own,
                _ => match self.shape_beyond(t, own.as_ref().ok()) {
                    Some(cells) => Touched::Shape(cells),
                    None => {
                        let mut line = self.flood(t)?;
                        line.sort();
                        Touched::Line(line)
                    }
                },
            };
            if found.iter().all(|(w, _)| *w != what) {
                found.push((what, t));
            }
        }
        match found.as_slice() {
            [] => own.map(FreeTag::Region),
            [(Touched::Own, _)] => own.map(FreeTag::Region),
            [(Touched::Shape(cells), _)] => {
                self.region(*cells.first().expect("a region has cells")).map(FreeTag::Region)
            }
            [(Touched::Line(_), t)] => Ok(FreeTag::Line(*t)),
            many => Err(format!(
                "touches {} different shapes or lines; move it so it touches one",
                many.len()
            )),
        }
    }

    /// The closed shape that wall cell `t` encloses, seen from outside `own`: a shape
    /// nested in the tag's region, or one standing in open space.
    fn shape_beyond(&self, t: Cell, own: Option<&RegionFill>) -> Option<BTreeSet<Cell>> {
        let mut seen: BTreeSet<Cell> = BTreeSet::new();
        for n in neighbours8(t) {
            let skip = self.kind(n) == Kind::Wall
                || seen.contains(&n)
                || own.map_or(false, |r| r.cells.contains(&n));
            if skip {
                continue;
            }
            seen.extend(self.flood4(n, |c| self.kind(c) != Kind::Wall));
            if let Ok(shape) = self.region_with_holes(n, false) {
                if shape.walls.contains(&t) {
                    return Some(shape.cells);
                }
            }
        }
        None
    }

    /// wall cells that draw a leaky ascii shape svgbob closes into an endorsed one; all of
    /// them count, since the cells of `.' '.` stand well inside the circle drawn for them
    fn walls_along(&self, shape: &Fragment) -> BTreeSet<Cell> {
        self.fragments
            .keys()
            .filter(|c| self.kind(**c) == Kind::Wall)
            .filter(|c| shape_contains(shape, center(**c), 1.0))
            .copied()
            .collect()
    }

    fn region(&self, seed: Cell) -> Result<RegionFill, String> {
        self.region_with_holes(seed, true)
    }

    fn region_with_holes(&self, seed: Cell, punch_holes: bool) -> Result<RegionFill, String> {
        if self.kind(seed) == Kind::Wall {
            return Err("sits on a line, not inside a shape".into());
        }
        let region = self.flood4(seed, |c| self.kind(c) != Kind::Wall);
        let around = self.smallest_shape_around(seed);
        let spills_out_of =
            |shape: &Fragment| region.iter().any(|c| !shape_contains(shape, center(*c), 1.0));
        if region.iter().any(|c| self.on_margin(*c)) || around.map_or(false, spills_out_of) {
            // some ascii circles leave gaps between their cells, yet svgbob draws them closed
            return around
                .map(|shape| RegionFill {
                    cells: region.clone(),
                    walls: self.walls_along(shape),
                    fill: Fill::Shape(shape.clone()),
                    outline: vec![],
                    punches: vec![],
                })
                .ok_or_else(|| "is not inside a closed shape".into());
        }
        let geometry = self.geometry(&region);
        let punches = if punch_holes {
            // svgbob draws some shapes closed even where their cells leave gaps,
            // so their inside is part of the region and not a hole
            let nested_shapes = self
                .shapes
                .iter()
                .filter(|s| !shape_contains(s, center(seed), 0.0))
                .filter(|s| geometry.inside.contains(&cell_at(shape_center(s))))
                .map(|s| Fill::Shape(s.clone()));
            geometry.open_holes.iter().cloned().chain(nested_shapes).collect()
        } else {
            vec![]
        };
        let walls = geometry.walls.clone();
        if let Some(shape) = self.enclosing_shape(seed, &geometry.inside) {
            return Ok(RegionFill {
                cells: region,
                walls,
                fill: Fill::Shape(shape.clone()),
                outline: vec![],
                punches,
            });
        }
        Ok(RegionFill {
            cells: region,
            walls,
            fill: Fill::Pieces(geometry.pieces.clone()),
            outline: geometry.outline.clone(),
            punches,
        })
    }

    /// What a region looks like regardless of the cell it is asked for from; see `geometries`
    fn geometry(&self, region: &BTreeSet<Cell>) -> Rc<Geometry> {
        let key = *region.first().expect("a region has cells");
        if let Some(known) = self.geometries.borrow().get(&key) {
            return known.clone();
        }
        let geometry = Rc::new(self.find_geometry(region));
        self.geometries.borrow_mut().insert(key, geometry.clone());
        geometry
    }

    fn find_geometry(&self, region: &BTreeSet<Cell>) -> Geometry {
        let outside = self.outside_of(region);
        let outside = &outside;
        let inside: BTreeSet<Cell> = self.cells().filter(|c| !outside.contains(*c)).collect();

        let open_holes = self
            .holes(&inside, region)
            .into_iter()
            .filter_map(|hole| self.region_with_holes(hole, false).ok())
            .map(|hole| hole.fill)
            .collect();
        let near_inside = |c: Cell, reach: i32| -> Vec<Cell> {
            (-reach..=reach)
                .flat_map(|dy| (-reach..=reach).map(move |dx| Cell::new(c.x + dx, c.y + dy)))
                .filter(|n| inside.contains(n))
                .collect()
        };
        let is_outside_wall = |c: &Cell| outside.contains(*c) && self.kind(*c) == Kind::Wall;
        let ring1: BTreeSet<Cell> = inside
            .iter()
            .flat_map(|c| neighbours8(*c))
            .filter(|c| is_outside_wall(c))
            .collect();
        // corners such as the bottom-left `/` of `/___` touch only other walls; they belong
        // to the outline when they join two of its walls, which an attached arrow never does
        let ring2: BTreeSet<Cell> = ring1
            .iter()
            .flat_map(|c| neighbours8(*c))
            .filter(|c| is_outside_wall(c) && !ring1.contains(c))
            .filter(|c| !near_inside(*c, 2).is_empty())
            .filter(|c| {
                neighbours8(*c)
                    .filter(|n| ring1.contains(n) && self.connected(*c, *n))
                    .count()
                    >= 2
            })
            .collect();

        let mut walls: BTreeSet<Cell> = ring1.union(&ring2).copied().collect();
        let bridges = self.bridges(&walls);
        walls.extend(bridges.keys());
        let mut wall_pieces: BTreeMap<Cell, Vec<Vec<(f32, f32)>>> = BTreeMap::new();
        for wall in ring1.iter().chain(ring2.iter()) {
            let reach = if ring1.contains(wall) { 1 } else { 2 };
            let targets: Vec<(f32, f32)> =
                near_inside(*wall, reach).into_iter().map(center).collect();
            let barriers: Vec<_> = std::iter::once(*wall)
                .chain(neighbours8(*wall))
                .flat_map(|c| self.drawn(c))
                .flat_map(|f| barrier_segments(&f))
                .collect();
            wall_pieces.insert(*wall, sample_cell(*wall, &barriers, &targets));
        }
        let mut outline = vec![];
        for wall in wall_pieces.keys() {
            for frag in self.drawn(*wall) {
                if faces_region(&frag, &wall_pieces, &inside) {
                    outline.push(frag);
                }
            }
        }
        for (cell, horizontal) in &bridges {
            outline.extend(self.drawn(*cell).into_iter().filter(|f| {
                ends(f).map_or(false, |(a, b)| ((a.1 - b.1).abs() < EPSILON) == *horizontal)
            }));
        }
        dedup_arcs(&mut outline);
        let mut pieces = interior_runs(&inside);
        pieces.extend(wall_pieces.into_values().flatten());
        Geometry { inside, walls, open_holes, outline, pieces }
    }

    /// Everything reachable from beyond the drawing without entering the region. Within the
    /// region's bounds, from one line cell to the next it only goes where they are joined:
    /// two lines merely lying side by side, like a shape nested against its container's
    /// wall, stay a barrier, while a wall shared by two table cells still leads out. Beyond
    /// those bounds nothing can be nested in the region, so any line can be crossed there;
    /// otherwise the insides of unrelated double-walled shapes would count as enclosed.
    fn outside_of(&self, region: &BTreeSet<Cell>) -> Mask {
        let (lo, hi) = region.iter().fold((self.hi, self.lo), |(lo, hi), c| {
            (Cell::new(lo.x.min(c.x), lo.y.min(c.y)), Cell::new(hi.x.max(c.x), hi.y.max(c.y)))
        });
        let near_region =
            |w: Cell| w.x >= lo.x - 1 && w.x <= hi.x + 1 && w.y >= lo.y - 1 && w.y <= hi.y + 1;
        let mut in_region = self.mask();
        region.iter().for_each(|c| in_region.insert(*c));
        let mut seen = self.mask();
        seen.insert(self.lo);
        let mut queue = VecDeque::from([self.lo]);
        while let Some(c) = queue.pop_front() {
            let steps = [(1, 0), (-1, 0), (0, 1), (0, -1)].map(|(dx, dy)| Cell::new(c.x + dx, c.y + dy));
            for n in steps {
                if !self.in_bounds(n) || in_region.contains(n) || seen.contains(n) {
                    continue;
                }
                let wall_to_wall = self.kind(c) == Kind::Wall
                    && self.kind(n) == Kind::Wall
                    && near_region(c)
                    && near_region(n);
                if wall_to_wall && !self.connected(c, n) {
                    continue;
                }
                seen.insert(n);
                queue.push_back(n);
            }
        }
        seen
    }

    fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        (self.lo.y..=self.hi.y).flat_map(move |y| (self.lo.x..=self.hi.x).map(move |x| Cell::new(x, y)))
    }

    fn mask(&self) -> Mask {
        let width = (self.hi.x - self.lo.x + 1) as usize;
        let height = (self.hi.y - self.lo.y + 1) as usize;
        Mask { lo: self.lo, hi: self.hi, width, bits: vec![false; width * height] }
    }

    /// Straight runs of wall between two parts of the outline, which the outline missed:
    /// stretches of a container's wall that only shapes nested against it border, when a
    /// wire through the wall joins those shapes to the outside. The value tells whether
    /// the run is horizontal.
    fn bridges(&self, outline: &BTreeSet<Cell>) -> BTreeMap<Cell, bool> {
        let mut found = BTreeMap::new();
        for start in outline {
            for (dx, dy) in [(1, 0), (0, 1)] {
                let mut run = vec![];
                let mut c = *start;
                loop {
                    let step = |k: i32| Cell::new(c.x + dx * k, c.y + dy * k);
                    let next = step(1);
                    let goes_on = self.kind(next) == Kind::Wall && self.connected(c, next);
                    // a wire crossing as `│` or `─ │` instead of `┼` interrupts the wall
                    // for a cell or two; the wall counts as going on when it resumes
                    let resumes = (2..=3).map(step).find(|k| {
                        self.kind(*k) == Kind::Wall
                            && (outline.contains(k)
                                || self.connected(*k, Cell::new(k.x + dx, k.y + dy)))
                    });
                    let next = match (goes_on, resumes) {
                        (true, _) => next,
                        (false, Some(k)) if !outline.contains(&c) || !run.is_empty() => k,
                        _ => {
                            run.clear();
                            break;
                        }
                    };
                    if outline.contains(&next) {
                        break;
                    }
                    run.push(next);
                    c = next;
                }
                found.extend(run.into_iter().map(|c| (c, dy == 0)));
            }
        }
        found
    }

    /// one cell of each enclosed open area inside the region that is not part of it
    fn holes(&self, inside: &BTreeSet<Cell>, region: &BTreeSet<Cell>) -> Vec<Cell> {
        let mut seen: BTreeSet<Cell> = BTreeSet::new();
        let mut seeds = vec![];
        for c in inside {
            if self.kind(*c) == Kind::Wall || region.contains(c) || seen.contains(c) {
                continue;
            }
            seen.extend(self.flood4(*c, |n| self.kind(n) != Kind::Wall));
            seeds.push(*c);
        }
        seeds
    }

    /// The smallest endorsed rect or circle around the seed whose inside is exactly the region.
    /// Its own geometry is used, since a circle drawn by svgbob is rounder than its cells.
    fn enclosing_shape(&self, seed: Cell, inside: &BTreeSet<Cell>) -> Option<&Fragment> {
        let seed_center = center(seed);
        self.shapes
            .iter()
            .filter(|s| shape_contains(s, seed_center, 0.0))
            .filter(|s| {
                let all_inside_covered =
                    inside.iter().all(|c| shape_contains(s, center(*c), 0.75));
                let all_open_cells_inside = self.fragments_free_cells_within(s)
                    .all(|c| inside.contains(&c));
                all_inside_covered && all_open_cells_inside
            })
            .min_by(|a, b| shape_area(a).total_cmp(&shape_area(b)))
    }

    fn smallest_shape_around(&self, seed: Cell) -> Option<&Fragment> {
        self.shapes
            .iter()
            .filter(|s| shape_contains(s, center(seed), 0.0))
            .min_by(|a, b| shape_area(a).total_cmp(&shape_area(b)))
    }

    fn fragments_free_cells_within<'a>(
        &'a self,
        shape: &'a Fragment,
    ) -> impl Iterator<Item = Cell> + 'a {
        (self.lo.y..=self.hi.y)
            .flat_map(move |y| (self.lo.x..=self.hi.x).map(move |x| Cell::new(x, y)))
            .filter(move |c| self.kind(*c) != Kind::Wall)
            .filter(move |c| shape_contains(shape, center(*c), -0.75))
    }

    /// Follows the line through `seed`. At a junction it only goes straight on, so a
    /// box keeps its color past an attached arrow and an arrow stops at the box.
    fn flood(&self, seed: Cell) -> Result<Vec<Fragment>, String> {
        if self.kind(seed) != Kind::Wall {
            return Err("is not on a line".into());
        }
        let mut visited = BTreeSet::from([seed]);
        let mut queue = VecDeque::from([(seed, None::<(i32, i32)>)]);
        while let Some((c, came)) = queue.pop_front() {
            let next = self.connected_neighbours(c);
            let is_junction = next.len() >= 3;
            for n in next {
                let dir = ((n.x - c.x).signum(), (n.y - c.y).signum());
                let straight = came.map_or(true, |d| d == dir);
                if (is_junction && c != seed && !straight) || !visited.insert(n) {
                    continue;
                }
                queue.push_back((n, Some(dir)));
            }
        }
        let mut frags = vec![];
        for c in &visited {
            let neighbours = self.connected_neighbours(*c);
            if neighbours.len() < 3 || *c == seed {
                frags.extend(self.drawn(*c));
                continue;
            }
            for frag in self.drawn(*c) {
                let leads_to_visited = neighbours.iter().any(|n| {
                    visited.contains(n) && self.drawn(*n).iter().any(|o| touches(&frag, o))
                });
                if leads_to_visited {
                    frags.push(frag);
                }
            }
        }
        dedup_arcs(&mut frags);
        Ok(frags)
    }

    fn word(&self, cb: &CellBuffer, seed: Cell) -> Result<CellText, String> {
        if self.kind(seed) != Kind::Text {
            return Err("is not on text".into());
        }
        let is_text = |x: i32| self.kind(Cell::new(x, seed.y)) == Kind::Text;
        let mut start = seed.x;
        while is_text(start - 1) {
            start -= 1;
        }
        let mut end = seed.x;
        while is_text(end + 1) {
            end += 1;
        }
        let content: String = (start..=end)
            .filter_map(|x| cb.get(&Cell::new(x, seed.y)).copied())
            .collect();
        Ok(CellText::new(Cell::new(start, seed.y), content))
    }
}

impl ColorLayer {
    pub(crate) fn build(cb: &mut CellBuffer, ops: Vec<Op>) -> Self {
        let mut layer = ColorLayer::default();
        if ops.is_empty() {
            return layer;
        }
        let ops: Vec<Op> = ops
            .into_iter()
            .map(|op| match op {
                Op::Free { row, start, end, classes } => {
                    match on_vertical_line(cb, row, start, end) {
                        Some((cell, ch)) => {
                            cb.insert(cell, ch);
                            Op::Flood { seed: cell, classes }
                        }
                        None => Op::Free { row, start, end, classes },
                    }
                }
                op => op,
            })
            .collect();
        let canvas = Canvas::new(cb);
        let mut words: BTreeMap<Cell, (Vec<String>, CellText)> = BTreeMap::new();
        for op in ops {
            let (op_name, seed, result) = layer.apply(&canvas, cb, op, &mut words);
            if let Err(why) = result {
                layer.warnings.push(format!(
                    "{op_name} at line {}, column {} {why}; ignored",
                    seed.y + 1,
                    seed.x + 1
                ));
            }
        }
        for (_, (classes, text)) in words {
            for x in 0..text.content.chars().count() as i32 {
                cb.remove(&Cell::new(text.start.x + x, text.start.y));
            }
            layer.texts.push((classes, text));
        }
        layer
    }

    fn apply(
        &mut self,
        canvas: &Canvas,
        cb: &CellBuffer,
        op: Op,
        words: &mut BTreeMap<Cell, (Vec<String>, CellText)>,
    ) -> (String, Cell, Result<(), String>) {
        let mut add_word = |seed: Cell, classes: &Vec<String>| {
            canvas.word(cb, seed).map(|text| {
                words.insert(text.start, (classes.clone(), text));
            })
        };
        match op {
            Op::Free { row, start, end, classes } => {
                let result = canvas.free_tag(row, start, end).and_then(|tag| match tag {
                    FreeTag::Region(region) => Ok(self.add_region(&classes, region)),
                    FreeTag::Line(cell) => canvas
                        .flood(cell)
                        .map(|frags| self.strokes.push((classes.clone(), frags))),
                    FreeTag::Word(cell) => add_word(cell, &classes),
                });
                (tag_name(&classes), Cell::new(start, row), result)
            }
            Op::Flood { seed, classes } => {
                let result = canvas
                    .flood(seed)
                    .map(|frags| self.strokes.push((classes.clone(), frags)));
                (tag_name(&classes), seed, result)
            }
        }
    }

    fn add_region(&mut self, classes: &[String], region: RegionFill) {
        self.fills.push((classes.to_vec(), region.fill));
        self.strokes.push((classes.to_vec(), region.outline));
        self.punches.extend(region.punches);
    }

    pub(crate) fn text_cells(&self) -> impl Iterator<Item = Cell> + '_ {
        self.texts.iter().flat_map(|(_, text)| {
            (0..text.content.chars().count() as i32)
                .map(move |x| Cell::new(text.start.x + x, text.start.y))
        })
    }

    pub fn is_empty(&self) -> bool {
        self.fills.is_empty() && self.strokes.is_empty() && self.texts.is_empty()
    }

    /// The fills, drawn below the diagram. Larger areas go first so nested regions stay
    /// visible, and a punch goes before a colored fill of the same area so it does not
    /// erase it.
    pub(crate) fn under_nodes<MSG>(&self, settings: &Settings) -> Vec<Node<MSG>> {
        let scale = settings.scale;
        let colored = self.fills.iter().map(|(names, fill)| (Some(names), fill));
        let punches = self.punches.iter().map(|fill| (None, fill));
        let mut layers: Vec<_> = colored.chain(punches).collect();
        layers.sort_by(|a, b| {
            b.1.area()
                .total_cmp(&a.1.area())
                .then(a.0.is_some().cmp(&b.0.is_some()))
        });
        layers
            .into_iter()
            .map(|(names, fill)| {
                let node: Node<MSG> = match fill {
                    Fill::Shape(shape) => shape.scale(scale).into(),
                    Fill::Pieces(pieces) => path([d(pieces_to_path(pieces, scale))], []),
                };
                match names {
                    Some(names) => node.merge_attributes([
                        classes(role_classes("bob-fill", names)),
                        attr("style", "stroke:none"),
                    ]),
                    None => node.merge_attributes([
                        classes(["bob-punch"]),
                        attr("style", format!("fill:{};stroke:none", settings.background)),
                    ]),
                }
            })
            .collect()
    }

    /// classes for the endorsed shapes of the diagram that bound a colored region
    pub(crate) fn shape_tags(&self, settings: &Settings) -> Vec<(Fragment, Vec<String>)> {
        self.fills
            .iter()
            .filter_map(|(names, fill)| match fill {
                Fill::Shape(shape) => Some((
                    shape.scale(settings.scale),
                    role_classes(OUTLINE_ROLE, names),
                )),
                Fill::Pieces(_) => None,
            })
            .collect()
    }

    /// Whether colored strokes draw all of this fragment, so that the plain one can be left
    /// out. Hand-drawn strokes are random per fragment, and the colored ones are split
    /// differently from the plain ones, so drawing both would show the plain one beside it.
    pub(crate) fn covers(&self, frag: &Fragment) -> bool {
        let mut colored = self.strokes.iter().flat_map(|(_, frags)| frags);
        if frag.as_arc().is_some() || frag.as_polygon().is_some() {
            return colored.any(|c| c == frag);
        }
        let Some((a, b)) = ends(frag) else { return false };
        let colored: Vec<&Fragment> = colored.collect();
        let samples = (segment_length(a, b) / 0.25).ceil().max(1.0) as usize;
        (0..=samples).all(|i| {
            let p = lerp(a, b, i as f32 / samples as f32);
            colored.iter().any(|c| near(p, c))
        })
    }

    /// the colored lines and text, drawn over the diagram
    pub(crate) fn over_nodes<MSG>(&self, settings: &Settings) -> Vec<Node<MSG>> {
        let scale = settings.scale;
        let mut nodes = vec![];
        for (names, frags) in &self.strokes {
            for frag in Fragment::merge_recursive(frags.clone()) {
                let keeps_fill = frag.as_polygon().is_some()
                    || frag.as_circle().map_or(false, |c| c.is_filled);
                // same fragment, same seed: a hand-drawn overlay lands on the stroke it colors
                let node: Node<MSG> = sketch::to_node(frag.scale(scale), Sketch::from_settings(settings));
                let mut attrs = vec![classes(role_classes("bob-stroke", names))];
                if !keeps_fill {
                    attrs.push(attr("style", "fill:none;"));
                }
                nodes.push(sketch::merge_attributes(node, attrs));
            }
        }
        for (names, text) in &self.texts {
            let text = Fragment::CellText(text.clone()).scale(scale);
            let node: Node<MSG> = sketch::to_node(text, Sketch::from_settings(settings));
            nodes.push(node.merge_attributes([classes(role_classes("bob-text", names))]));
        }
        nodes
    }

    /// css that the layer needs on top of the base styles
    pub(crate) fn base_css(&self, settings: &Settings) -> String {
        if self.is_empty() {
            return String::new();
        }
        // shapes are filled with the background by default, which would hide the fills below
        format!(
            ".svgbob .nofill{{ fill: none; }}\n.svgbob .bob-stroke{{ stroke-width: {}; }}",
            settings.stroke_width + 0.6
        )
    }
}

/// the fragments each cell of `span` draws, in absolute cell units
fn drawn_per_cell(span: Span) -> Vec<(Cell, Vec<Fragment>)> {
    let context = span.clone();
    drawn_per_cell_in(span, &context)
}

/// as `drawn_per_cell`, each character read with its neighbours in `context`
fn drawn_per_cell_in(span: Span, context: &Span) -> Vec<(Cell, Vec<Fragment>)> {
    let fb = FragmentBuffer::from_span_in(span, context);
    fb.iter()
        .map(|(cell, frag_spans)| {
            let mut frags: Vec<Fragment> =
                frag_spans.iter().map(|fs| fs.fragment.absolute_position(*cell)).collect();
            frags.sort();
            frags.dedup();
            (*cell, frags)
        })
        .collect()
}

/// What the cells of `span` draw where endorsing an arc changed them, see `Canvas::walls`.
/// Empty when no arc was endorsed in it.
fn redrawn_around_arcs(span: Span) -> HashMap<Cell, Vec<Fragment>> {
    let context = span.clone();
    let endorsed = span.endorse();
    let arcs: Vec<_> = endorsed.accepted.iter().filter(|fs| fs.fragment.as_arc().is_some()).collect();
    if arcs.is_empty() {
        return HashMap::new();
    }
    let mut redrawn: HashMap<Cell, Vec<Fragment>> = HashMap::new();
    for reject in endorsed.rejects {
        for (cell, frags) in drawn_per_cell_in(reject, &context) {
            let drawn: Vec<Fragment> = frags.into_iter().filter(|f| f.as_cell_text().is_none()).collect();
            if !drawn.is_empty() {
                redrawn.insert(cell, drawn);
            }
        }
    }
    for arc in arcs {
        for cell in arc.cells() {
            let frags = redrawn.entry(cell).or_default();
            if !frags.contains(&arc.fragment) {
                frags.push(arc.fragment.clone());
            }
        }
    }
    redrawn
}

/// an arc is drawn for several cells, so it comes up once for each of them
fn dedup_arcs(frags: &mut Vec<Fragment>) {
    let mut arcs: Vec<Fragment> = vec![];
    frags.retain(|f| {
        if f.as_arc().is_none() || !arcs.contains(f) {
            arcs.extend(f.as_arc().map(|_| f.clone()));
            true
        } else {
            false
        }
    });
}

fn tag_name(classes: &[String]) -> String {
    format!("tag `{{{}}}`", classes.join(","))
}

fn role_classes(role: &str, names: &[String]) -> Vec<String> {
    std::iter::once(role.to_string()).chain(names.iter().cloned()).collect()
}

fn neighbours8(c: Cell) -> impl Iterator<Item = Cell> {
    (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
        .filter(|d| *d != (0, 0))
        .map(move |(dx, dy)| Cell::new(c.x + dx, c.y + dy))
}

fn center(c: Cell) -> (f32, f32) {
    (c.x as f32 + 0.5, c.y as f32 * 2.0 + 1.0)
}

fn pt(p: &Point) -> (f32, f32) {
    (p.x, p.y)
}

/// The two ends of a fragment, used both as a cutting line and for touch tests
fn ends(frag: &Fragment) -> Option<((f32, f32), (f32, f32))> {
    if let Some(line) = frag.as_line() {
        Some((pt(&line.start), pt(&line.end)))
    } else if let Some(ml) = frag.as_marker_line() {
        Some((pt(&ml.line.start), pt(&ml.line.end)))
    } else {
        frag.as_arc().map(|arc| (pt(&arc.start), pt(&arc.end)))
    }
}

fn end_points(frag: &Fragment) -> Vec<(f32, f32)> {
    if let Some((a, b)) = ends(frag) {
        vec![a, b]
    } else if let Some(poly) = frag.as_polygon() {
        poly.points.iter().map(pt).collect()
    } else {
        vec![]
    }
}

fn near(p: (f32, f32), frag: &Fragment) -> bool {
    if let Some(line) = frag.as_line() {
        segment_distance(p, pt(&line.start), pt(&line.end)) <= EPSILON
    } else if let Some(ml) = frag.as_marker_line() {
        segment_distance(p, pt(&ml.line.start), pt(&ml.line.end)) <= EPSILON
    } else if let Some(arc) = frag.as_arc() {
        distance(p, pt(&arc.start)) <= EPSILON || distance(p, pt(&arc.end)) <= EPSILON
    } else if let Some(poly) = frag.as_polygon() {
        let xs = poly.points.iter().map(|q| q.x);
        let ys = poly.points.iter().map(|q| q.y);
        let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
        let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
        p.0 >= x0 - EPSILON && p.0 <= x1 + EPSILON && p.1 >= y0 - EPSILON && p.1 <= y1 + EPSILON
    } else if let Some(circle) = frag.as_circle() {
        (distance(p, pt(&circle.center)) - circle.radius).abs() <= EPSILON * 2.0
    } else {
        false
    }
}

fn touches(a: &Fragment, b: &Fragment) -> bool {
    let at_base = |base: (f32, f32), other: &Fragment| {
        near(base, other) || end_points(other).into_iter().any(|p| distance(p, base) <= EPSILON)
    };
    match (arrow_base(a), arrow_base(b)) {
        (Some(base), _) => at_base(base, b),
        (_, Some(base)) => at_base(base, a),
        _ => end_points(a).into_iter().any(|p| near(p, b)) || end_points(b).into_iter().any(|p| near(p, a)),
    }
}

/// The middle of an arrowhead's base, where its shaft joins it. An arrowhead joins
/// nothing else: its tip touching a box edge does not carry the arrow's color on.
fn arrow_base(frag: &Fragment) -> Option<(f32, f32)> {
    let poly = frag.as_polygon()?;
    if poly.points.len() != 3 || !poly.tags.iter().any(|t| t.direction().is_some()) {
        return None;
    }
    let p: Vec<(f32, f32)> = poly.points.iter().map(pt).collect();
    // the base is the shortest side, opposite the tip
    let side = |(a, b): (usize, usize)| segment_length(p[a], p[b]);
    let (i, j) = [(0, 1), (1, 2), (2, 0)].into_iter().min_by(|x, y| side(*x).total_cmp(&side(*y)))?;
    Some(lerp(p[i], p[j], 0.5))
}

fn segment_length(a: (f32, f32), b: (f32, f32)) -> f32 {
    distance(a, b)
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return distance(p, a);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0);
    distance(p, (a.0 + t * dx, a.1 + t * dy))
}

fn cross(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

/// samples per cell unit; a cell is 8 x 16 pixels at the default scale
const SAMPLES: usize = 8;

/// The part of a wall cell that belongs to the region, as one rect per run of samples.
/// A sample belongs to it when it can see one of the `targets`, the centers of nearby
/// cells inside the region, without crossing anything drawn around it. Sampling at one
/// pixel keeps the edge within the stroke that is drawn over it.
fn sample_cell(
    c: Cell,
    barriers: &[((f32, f32), (f32, f32))],
    targets: &[(f32, f32)],
) -> Vec<Vec<(f32, f32)>> {
    let step = 1.0 / SAMPLES as f32;
    let (x0, y0) = (c.x as f32, c.y as f32 * 2.0);
    let mut runs = vec![];
    for j in 0..SAMPLES * 2 {
        let y = y0 + j as f32 * step;
        let mut run_start: Option<f32> = None;
        for i in 0..=SAMPLES {
            let x = x0 + i as f32 * step;
            let seen = i < SAMPLES && {
                let p = (x + step / 2.0, y + step / 2.0);
                targets.iter().any(|t| {
                    !barriers.iter().any(|(a, b)| segments_cross(p, *t, *a, *b))
                })
            };
            match (seen, run_start) {
                (true, None) => run_start = Some(x),
                (false, Some(rx)) => {
                    runs.push(vec![(rx, y), (x, y), (x, y + step), (rx, y + step)]);
                    run_start = None;
                }
                _ => (),
            }
        }
    }
    runs
}

/// the straight pieces a fragment blocks sight with
fn barrier_segments(frag: &Fragment) -> Vec<((f32, f32), (f32, f32))> {
    let chain = |points: Vec<(f32, f32)>, closed: bool| {
        let n = points.len();
        let count = if closed { n } else { n.saturating_sub(1) };
        (0..count).map(|i| (points[i], points[(i + 1) % n])).collect()
    };
    if let Some(arc) = frag.as_arc() {
        arc_outline(arc).map_or_else(
            || vec![(pt(&arc.start), pt(&arc.end))],
            |(_, points)| chain(points, false),
        )
    } else if let Some(poly) = frag.as_polygon() {
        chain(poly.points.iter().map(pt).collect(), true)
    } else {
        ends(frag).map_or_else(Vec::new, |(a, b)| vec![(a, b)])
    }
}

fn segments_cross(p: (f32, f32), q: (f32, f32), a: (f32, f32), b: (f32, f32)) -> bool {
    let d1 = cross(a, b, p);
    let d2 = cross(a, b, q);
    let d3 = cross(p, q, a);
    let d4 = cross(p, q, b);
    (d1 * d2 < 0.0) && (d3 * d4 <= 0.0)
}

/// Points along a minor arc from start to end, and the side of its chord it bulges to,
/// as the sign of `cross(start, end, p)`.
fn arc_outline(arc: &crate::fragment::Arc) -> Option<(f32, Vec<(f32, f32)>)> {
    if arc.major_flag {
        return None;
    }
    // an elliptical arc is a circular one with y scaled by `y_scale`
    let y_scale = arc.ry.map_or(1.0, |ry| ry / arc.radius);
    let (a, b) = (pt(&arc.start), pt(&arc.end));
    let (a, b) = ((a.0, a.1 / y_scale), (b.0, b.1 / y_scale));
    let chord = distance(a, b);
    if chord < 1e-4 {
        return None;
    }
    let half = chord / 2.0;
    let r = arc.radius.max(half);
    // svg arcs with sweep 1 turn clockwise on screen, which puts a minor arc on the
    // negative side of its chord
    let side = if arc.sweep_flag { -1.0 } else { 1.0 };
    let normal = ((a.1 - b.1) / chord * side, (b.0 - a.0) / chord * side);
    let mid = lerp(a, b, 0.5);
    let depth = (r * r - half * half).sqrt();
    let center = (mid.0 - normal.0 * depth, mid.1 - normal.1 * depth);
    let points: Vec<(f32, f32)> = if depth * 2.0 < half {
        // Projecting the chord onto the arc puts every point on its two ends when the
        // center is on the chord, as for the end cap of a pill, so step the angle instead.
        let from = (a.1 - center.1).atan2(a.0 - center.0);
        let to_middle = normal.1.atan2(normal.0) - from;
        let to_middle = (to_middle + PI).rem_euclid(TAU) - PI;
        (0..=8)
            .map(|i| from + to_middle * 2.0 * i as f32 / 8.0)
            .map(|angle| (center.0 + r * angle.cos(), center.1 + r * angle.sin()))
            .collect()
    } else {
        (0..=8)
            .map(|i| {
                let q = lerp(a, b, i as f32 / 8.0);
                let len = distance(q, center);
                (center.0 + (q.0 - center.0) / len * r, center.1 + (q.1 - center.1) / len * r)
            })
            .collect()
    };
    let points = points.into_iter().map(|(x, y)| (x, y * y_scale)).collect();
    Some((side, points))
}

fn lerp(a: (f32, f32), b: (f32, f32), t: f32) -> (f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// A fragment of a boundary wall belongs to the region's outline when a point just off its
/// middle, on either side, is in the region; this drops stubs that lead away from it.
fn faces_region(
    frag: &Fragment,
    wall_pieces: &BTreeMap<Cell, Vec<Vec<(f32, f32)>>>,
    inside: &BTreeSet<Cell>,
) -> bool {
    let Some((a, b)) = ends(frag) else { return false };
    let len = distance(a, b);
    if len < 1e-4 {
        return false;
    }
    let mid = lerp(a, b, 0.5);
    let normal = ((a.1 - b.1) / len * 0.2, (b.0 - a.0) / len * 0.2);
    [1.0, -1.0].iter().any(|side| {
        let probe = (mid.0 + normal.0 * side, mid.1 + normal.1 * side);
        let cell = cell_at(probe);
        inside.contains(&cell)
            || wall_pieces
                .get(&cell)
                .map_or(false, |pieces| pieces.iter().any(|p| point_in_convex(probe, p)))
    })
}

fn point_in_convex(p: (f32, f32), poly: &[(f32, f32)]) -> bool {
    let signs: Vec<f32> = (0..poly.len())
        .map(|i| cross(poly[i], poly[(i + 1) % poly.len()], p))
        .collect();
    signs.iter().all(|s| *s >= -1e-4) || signs.iter().all(|s| *s <= 1e-4)
}

/// Rows of whole inside cells merged into horizontal runs, to keep the path small
fn interior_runs(inside: &BTreeSet<Cell>) -> Vec<Vec<(f32, f32)>> {
    let mut rows: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
    for c in inside {
        rows.entry(c.y).or_default().push(c.x);
    }
    let mut runs = vec![];
    for (y, mut xs) in rows {
        xs.sort();
        let mut start = xs[0];
        let mut prev = xs[0];
        for x in xs.into_iter().skip(1).chain(std::iter::once(i32::MAX)) {
            if x != prev + 1 {
                let (x0, x1) = (start as f32, prev as f32 + 1.0);
                let (y0, y1) = (y as f32 * 2.0, y as f32 * 2.0 + 2.0);
                runs.push(vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
                start = x;
            }
            prev = x;
        }
    }
    runs
}

fn grow(poly: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let n = poly.len() as f32;
    let c = poly
        .iter()
        .fold((0.0, 0.0), |acc, p| (acc.0 + p.0 / n, acc.1 + p.1 / n));
    poly.iter()
        .map(|p| {
            let len = distance(*p, c);
            if len < 1e-4 {
                *p
            } else {
                (p.0 + (p.0 - c.0) / len * GROW, p.1 + (p.1 - c.1) / len * GROW)
            }
        })
        .collect()
}

/// One path for all pieces. Every piece keeps the clockwise order of the cell rect it was
/// cut from, so with the default nonzero fill rule overlaps never cancel out.
fn pieces_to_path(pieces: &[Vec<(f32, f32)>], scale: f32) -> String {
    let mut d = String::new();
    for piece in pieces {
        for (i, (x, y)) in grow(piece).iter().enumerate() {
            let cmd = if i == 0 { 'M' } else { 'L' };
            d.push_str(&format!("{cmd}{:.2},{:.2} ", x * scale, y * scale));
        }
        d.push_str("Z ");
    }
    d
}

fn shape_contains(shape: &Fragment, p: (f32, f32), margin: f32) -> bool {
    if let Some(rect) = shape.as_rect() {
        let (x0, x1) = (rect.start.x.min(rect.end.x), rect.start.x.max(rect.end.x));
        let (y0, y1) = (rect.start.y.min(rect.end.y), rect.start.y.max(rect.end.y));
        p.0 >= x0 - margin && p.0 <= x1 + margin && p.1 >= y0 - margin && p.1 <= y1 + margin
    } else if let Some(circle) = shape.as_circle() {
        distance(p, pt(&circle.center)) <= circle.radius + margin
    } else {
        false
    }
}

fn polygon_area(poly: &[(f32, f32)]) -> f32 {
    (0..poly.len())
        .map(|i| {
            let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
            p.0 * q.1 - q.0 * p.1
        })
        .sum::<f32>()
        .abs()
        / 2.0
}

fn cell_at(p: (f32, f32)) -> Cell {
    Cell::new(p.0.floor() as i32, (p.1 / 2.0).floor() as i32)
}

fn shape_center(shape: &Fragment) -> (f32, f32) {
    if let Some(rect) = shape.as_rect() {
        lerp(pt(&rect.start), pt(&rect.end), 0.5)
    } else if let Some(circle) = shape.as_circle() {
        pt(&circle.center)
    } else {
        (f32::NAN, f32::NAN)
    }
}

fn shape_area(shape: &Fragment) -> f32 {
    if let Some(rect) = shape.as_rect() {
        ((rect.end.x - rect.start.x) * (rect.end.y - rect.start.y)).abs()
    } else if let Some(circle) = shape.as_circle() {
        std::f32::consts::PI * circle.radius * circle.radius
    } else {
        f32::MAX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_classified_by_their_neighbours() {
        let (line, ops) = extract_tags(3, "| {a} |--{b}-->  Alice{c} {x,y}", &all(&["a", "b", "c", "x", "y"]), &mut vec![]);
        assert_eq!(line, "|     |------->  Alice         ");
        assert_eq!(
            ops,
            vec![
                Op::Free { row: 3, start: 2, end: 4, classes: vec!["a".into()] },
                Op::Flood { seed: Cell::new(8, 3), classes: vec!["b".into()] },
                Op::Free { row: 3, start: 22, end: 24, classes: vec!["c".into()] },
                Op::Free {
                    row: 3,
                    start: 26,
                    end: 30,
                    classes: vec!["x".into(), "y".into()]
                },
            ]
        );
    }

    fn all(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn undefined_tags_stay_as_text() {
        let mut undefined = vec![];
        let (line, ops) =
            extract_tags(0, "GET /users/{id} {a,id} {zz}", &all(&["a"]), &mut undefined);
        assert_eq!(line, "GET /users/{id}        {zz}");
        assert_eq!(ops.len(), 1);
        assert_eq!(undefined, all(&["id", "zz"]));
    }

    #[test]
    fn even_length_dashed_tag_does_not_join_dashes() {
        let (line, _) = extract_tags(0, "|<- - -{ab}- - |", &all(&["ab"]), &mut vec![]);
        assert!(!line.contains("--"), "{line}");
        assert_eq!(line, "|<- - - -  - - |");
    }

    #[test]
    fn tag_after_snake_case_or_wide_text_tags_the_word() {
        for art in ["my_var{a}\n", "中文{a}\n"] {
            let (_, layer) = layer(art);
            assert!(layer.warnings.is_empty(), "{art}: {:?}", layer.warnings);
            assert_eq!(layer.texts.len(), 1, "{art}");
        }
    }

    #[test]
    fn braces_that_are_not_tags_stay() {
        let (line, ops) = extract_tags(0, "{ not a tag } {1x} {}", &[], &mut vec![]);
        assert_eq!(line, "{ not a tag } {1x} {}");
        assert!(ops.is_empty());
    }

    /// the layer of `art`, with every tag class defined in a legend unless it has one
    fn layer(art: &str) -> (CellBuffer, ColorLayer) {
        let mut input = art.to_string();
        if !art.contains("# Legend:") {
            let names: std::collections::BTreeSet<&str> = art
                .split('{')
                .skip(1)
                .filter_map(|rest| rest.split_once('}'))
                .flat_map(|(names, _)| names.split(','))
                .collect();
            input.push_str("\n\n# Legend:\n");
            for name in names {
                input.push_str(&format!("{name} = #123456\n"));
            }
        }
        let cb = CellBuffer::from(input.as_str());
        let layer = cb.color_layer().clone();
        (cb, layer)
    }

    #[test]
    fn region_in_a_box_with_an_arrow_attached() {
        let (_, layer) = layer(".-----.\n| {a} |---->\n'-----'\n");
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        assert_eq!(layer.fills.len(), 1);
        let (_, outline) = &layer.strokes[0];
        // the stub towards the arrow is not part of the box outline
        assert!(outline.iter().all(|f| ends(f).map_or(true, |(a, b)| a.0 <= 6.6 && b.0 <= 6.6)));
    }

    #[test]
    fn region_in_a_hexagon() {
        let (_, layer) = layer("  ____\n /    \\\n/ {h}  \\\n\\      /\n \\____/\n");
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        assert!(matches!(layer.fills[0].1, Fill::Pieces(_)));
    }

    #[test]
    fn endorsed_rect_uses_its_own_geometry() {
        let (_, layer) = layer("+-----+\n| {a} |\n+-----+\n");
        assert!(matches!(&layer.fills[0].1, Fill::Shape(f) if f.as_rect().is_some()));
    }

    #[test]
    fn open_region_warns() {
        let (_, layer) = layer("  {a}  \n\n-------\n");
        assert_eq!(layer.fills.len(), 0);
        assert_eq!(layer.warnings.len(), 1);
    }

    #[test]
    fn leaky_ascii_circle_falls_back_to_the_endorsed_circle() {
        let (_, layer) = layer("   _\n .' '.\n({red})\n `._.'\n");
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        assert!(matches!(&layer.fills[0].1, Fill::Shape(f) if f.as_circle().is_some()));
    }

    #[test]
    fn leaky_circle_inside_a_closed_box_stays_the_circle() {
        let art = "+-------------+\n|     _       |\n|   .' '.     |\n|  ( {r} )    |\n|   `._.'     |\n+-------------+\n";
        let (_, layer) = layer(art);
        assert!(matches!(&layer.fills[0].1, Fill::Shape(f) if f.as_circle().is_some()));
    }

    /// the plain arcs of the drawing, which stay visible as uncolored caps unless a colored
    /// stroke draws each of them exactly
    fn uncolored_arcs(art: &str) -> Vec<Fragment> {
        let (cb, layer) = layer(art);
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        let arcs: Vec<Fragment> = cb
            .endorse_to_fragment_spans()
            .accepted
            .into_iter()
            .map(|fs| fs.fragment)
            .filter(|f| f.as_arc().is_some())
            .collect();
        assert!(!arcs.is_empty());
        arcs.into_iter().filter(|f| !layer.covers(f)).collect()
    }

    #[test]
    fn tagged_pill_has_no_uncolored_cap() {
        let art = " .------.\n(  {c}   )\n '------'\n";
        assert_eq!(uncolored_arcs(art), vec![]);
    }

    #[test]
    fn tagged_pill_outline_has_no_uncolored_cap() {
        let art = " .--{c}-.\n(        )\n '------'\n";
        assert_eq!(uncolored_arcs(art), vec![]);
    }

    #[test]
    fn tagged_cylinder_top_has_no_uncolored_cap() {
        let art = "  .-------.\n (   {c}   )\n |`-------'|\n |         |\n  `-------'\n";
        assert_eq!(uncolored_arcs(art), vec![]);
    }

    #[test]
    fn tagged_ellipse_has_no_uncolored_cap() {
        let art = "    ____\n  ,'    `.\n (  {c}   )\n  `.____.'\n";
        assert_eq!(uncolored_arcs(art), vec![]);
    }

    #[test]
    fn flood_goes_straight_through_junctions() {
        // the seed is on the box top; the arrow on the right side must stay uncolored
        let (_, layer) = layer(".-{b}--.\n|      |---->\n'------'\n");
        let (_, frags) = &layer.strokes[0];
        assert!(frags.iter().all(|f| ends(f).map_or(true, |(a, b)| a.0 <= 7.6 && b.0 <= 7.6)));
        // and it went all the way around, including the bottom edge (row 2)
        assert!(frags.iter().any(|f| ends(f).map_or(false, |(a, _)| a.1 >= 4.9)));
    }

    #[test]
    fn dashed_tag_keeps_the_dashes() {
        let (line, _) = extract_tags(0, "|<- - -{i}- - |", &all(&["i"]), &mut vec![]);
        assert_eq!(line, "|<- - - - - - |");
    }

    #[test]
    fn dashed_line_is_followed_across_its_gaps() {
        let (_, layer) = layer("|<- - -{i}- - |\n");
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        let xs: Vec<f32> = layer.strokes[0].1.iter().filter_map(ends).map(|(a, _)| a.0).collect();
        // from the arrow at the left to the last dash at the right
        assert!(xs.iter().any(|x| *x <= 2.5) && xs.iter().any(|x| *x >= 12.0), "{xs:?}");
        // but not into the lifelines
        assert!(xs.iter().all(|x| *x > 0.6 && *x < 14.4), "{xs:?}");
    }

    #[test]
    fn solid_lines_a_space_apart_stay_separate() {
        let (_, layer) = layer("---{a}-- ----\n");
        assert!(layer.strokes[0].1.iter().filter_map(ends).all(|(_, b)| b.0 <= 8.1));
    }

    fn strokes_and_fills(art: &str) -> (usize, usize, Vec<String>) {
        let (_, layer) = layer(art);
        (layer.strokes.len(), layer.fills.len(), layer.warnings)
    }

    #[test]
    fn tag_on_a_vertical_line_colors_it_and_keeps_it_drawn() {
        let (cb, layer) = layer("  |\n {v}\n  |\n  v\n");
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        assert_eq!(cb.get(&Cell::new(2, 1)), Some(&'|'));
        assert!(layer.strokes[0].1.len() >= 4, "{:?}", layer.strokes);
    }

    #[test]
    fn tag_on_a_wire_between_a_box_edge_and_an_arrow_head() {
        let (cb, layer) = layer("+---+\n|   |\n+---+\n {w}\n  v\n");
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        assert_eq!(cb.get(&Cell::new(2, 3)), Some(&'|'));
        assert!(layer.fills.is_empty());
    }

    #[test]
    fn tag_on_a_box_drawing_wire() {
        let (cb, layer) = layer("┌──┬──┐\n└──┼──┘\n  {w}\n   ▼\n");
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        assert_eq!(cb.get(&Cell::new(3, 2)), Some(&'│'));
    }

    #[test]
    fn tag_in_a_one_row_box_is_not_a_vertical_line() {
        let (_, layer) = layer("+-----+\n| {a} |\n+-----+\n");
        assert_eq!(layer.fills.len(), 1);
    }

    #[test]
    fn tag_on_a_dashed_vertical_line_keeps_the_dashes() {
        let (cb, _) = layer("  :\n {v}\n  :\n");
        assert_eq!(cb.get(&Cell::new(2, 1)), Some(&':'));
    }

    #[test]
    fn tag_below_a_loose_line_end_colors_the_line() {
        let (strokes, fills, warnings) = strokes_and_fills("  |\n  |\n  v\n {v}\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((strokes, fills), (1, 0));
    }

    #[test]
    fn tag_above_a_diagonal_end_colors_the_line() {
        let (_, layer) = layer(" {d}\n   /\n  /\n");
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        assert_eq!(layer.strokes[0].1.len(), 2);
    }

    #[test]
    fn tag_beside_a_wire_colors_the_wire() {
        let art = "+---+\n|   |\n+-+-+\n  |\n  |{w}\n  v\n+---+\n|   |\n+---+\n";
        let (strokes, fills, warnings) = strokes_and_fills(art);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((strokes, fills), (1, 0));
    }

    #[test]
    fn tag_against_a_wall_from_inside_fills_the_shape() {
        let (strokes, fills, warnings) = strokes_and_fills(".------.\n|{w} A |-->\n'------'\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((strokes, fills), (1, 1));
    }

    #[test]
    fn tag_against_a_wall_from_outside_fills_the_shape() {
        let (_, layer) = layer(",---.\n|Bob|{b}\n`---'\n");
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        assert_eq!(layer.fills.len(), 1);
        assert!(layer.fills[0].1.area() < 20.0, "{}", layer.fills[0].1.area());
    }

    #[test]
    fn tag_outside_a_nested_shape_fills_that_shape_not_the_container() {
        let art = "+-------------+\n|             |\n|  +---+      |\n|  | A |{a}   |\n|  +---+      |\n|             |\n+-------------+\n";
        let (_, layer) = layer(art);
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        assert!(layer.fills[0].1.area() < 20.0, "{}", layer.fills[0].1.area());
    }

    #[test]
    fn shape_nested_against_the_container_wall_is_not_part_of_it() {
        let art = "+-------------+\n|         {c} |\n|  +---+      |\n|  | A |{a}   |\n|  +---+      |\n+-------------+\n";
        let (_, layer) = layer(art);
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        let areas: Vec<f32> = layer.fills.iter().map(|(_, f)| f.area()).collect();
        assert!(areas[0] > 40.0 && areas[1] < 20.0, "{areas:?}");
    }

    #[test]
    fn region_fill_stays_within_its_shape() {
        let art = "+------+\n| {a}  |\n+------+\n\n+--+\n|  |\n+--+\n+--+\n|  |\n+--+\n";
        let (_, layer) = layer(art);
        let Fill::Shape(shape) = &layer.fills[0].1 else {
            let Fill::Pieces(pieces) = &layer.fills[0].1 else { unreachable!() };
            assert!(pieces.iter().flatten().all(|p| p.1 < 6.5), "{pieces:?}");
            return;
        };
        assert!(shape.as_rect().is_some());
    }

    #[test]
    fn tag_in_a_table_cell_against_the_shared_wall_fills_its_own_cell() {
        let art = "+-----+-----+\n| a   |{b}  |\n+-----+-----+\n";
        let (_, layer) = layer(art);
        assert!(layer.warnings.is_empty(), "{:?}", layer.warnings);
        let Fill::Pieces(pieces) = &layer.fills[0].1 else { panic!("expected pieces") };
        let xs = pieces.iter().flatten().map(|p| p.0);
        assert!(xs.fold(f32::MAX, f32::min) > 5.5);
    }

    #[test]
    fn tag_next_to_an_arrow_inside_a_container_colors_the_arrow() {
        let art = "+-------------+\n|             |\n|  ---->{a}   |\n|             |\n+-------------+\n";
        let (strokes, fills, warnings) = strokes_and_fills(art);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((strokes, fills), (1, 0));
    }

    #[test]
    fn tag_touching_two_things_warns() {
        let (strokes, fills, warnings) = strokes_and_fills("|A|{x}|B|\n");
        assert_eq!((strokes, fills, warnings.len()), (0, 0, 1));
        assert!(warnings[0].contains("touches 2"), "{warnings:?}");
    }

    #[test]
    fn tag_after_text_colors_the_word_but_not_after_an_arrow_head() {
        let (_, word) = layer("Alice{c}\n");
        assert_eq!(word.texts.len(), 1);
        let (_, arrow) = layer("  |\n  v{c}\n");
        assert!(arrow.texts.is_empty() && arrow.strokes.len() == 1, "{:?}", arrow.warnings);
    }

    #[test]
    fn word_is_removed_from_the_base_text() {
        let (cb, layer) = layer("hello Alice{r} bye\n");
        assert_eq!(layer.texts[0].1.content, "Alice");
        assert!(cb.get(&Cell::new(6, 0)).is_none());
        assert!(cb.get(&Cell::new(0, 0)).is_some());
        assert_eq!(cb.bounds(), Some((Cell::new(0, 0), Cell::new(17, 0))));
    }
}
