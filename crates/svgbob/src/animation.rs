//! Animated output: CSS animations in the SVG's own `<style>`, no JavaScript and no SMIL,
//! so the drawing also animates inside an `<img>` tag.
//!
//! The pass runs on the finished SVG tree. Every hidden state lives only inside
//! `@keyframes`, and the animations fill `backwards` only: before an element's turn the
//! first keyframe hides it, after its turn the static style applies again. A renderer
//! without CSS animations, a reader who prefers reduced motion and the last frame all
//! show the exact static drawing.
use crate::Settings;
use sauron::{html::attributes::attr, Node};
use std::{collections::BTreeMap, fmt, str::FromStr};

/// How the SVG animates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Animation {
    /// a static drawing
    #[default]
    None,
    /// draws the strokes once in reading order, as a hand would, then stays
    Draw {
        /// the whole drawing takes this long
        seconds: f32,
    },
    /// dashes run along the lines towards their arrowheads, forever
    Flow,
}

impl Animation {
    /// seconds the whole drawing takes when `draw` gives none
    pub const DEFAULT_DRAW_SECONDS: f32 = 3.0;
    pub const MIN_DRAW_SECONDS: f32 = 0.5;
    pub const MAX_DRAW_SECONDS: f32 = 30.0;
}

impl FromStr for Animation {
    type Err = String;

    /// `none`, `draw`, `draw 4s` (also `draw 4`, `draw 2.5s`) or `flow`
    fn from_str(s: &str) -> Result<Self, String> {
        let words: Vec<String> =
            s.split_whitespace().map(str::to_ascii_lowercase).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match words.as_slice() {
            ["none"] => Ok(Animation::None),
            ["flow"] => Ok(Animation::Flow),
            ["draw"] => Ok(Animation::Draw { seconds: Self::DEFAULT_DRAW_SECONDS }),
            ["draw", duration] => {
                let number = duration.strip_suffix('s').unwrap_or(duration);
                let seconds: f32 = number.parse().map_err(|_| {
                    format!("animation duration {duration:?} is not a number of seconds, such as 4s")
                })?;
                // `!(..)` also refuses NaN
                if !(Self::MIN_DRAW_SECONDS..=Self::MAX_DRAW_SECONDS).contains(&seconds) {
                    return Err(format!(
                        "animation duration {duration} must be between {}s and {}s",
                        Self::MIN_DRAW_SECONDS,
                        Self::MAX_DRAW_SECONDS
                    ));
                }
                Ok(Animation::Draw { seconds })
            }
            _ => Err(format!("unknown animation {:?}, use none, draw, draw <seconds>s or flow", s.trim())),
        }
    }
}

impl fmt::Display for Animation {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Animation::None => write!(f, "none"),
            Animation::Draw { seconds } => write!(f, "draw {seconds}s"),
            Animation::Flow => write!(f, "flow"),
        }
    }
}

/// Adds the animation to `svg`, the root that `CellBuffer` builds.
pub(crate) fn apply<MSG>(svg: &mut Node<MSG>, settings: &Settings) {
    let animation = settings.animation.unwrap_or(Animation::None);
    if animation == Animation::None || !settings.include_styles {
        return;
    }
    let mut items = vec![];
    collect(svg, &mut vec![], &mut items, settings);
    let geo = Scale::new(settings);
    let marks = match animation {
        Animation::Draw { seconds } => draw(&items, &geo, seconds),
        Animation::Flow => flow(&items, &geo),
        Animation::None => return,
    };
    for (item, mark) in items.iter().zip(marks) {
        if let Some(mark) = mark {
            if let Some(node) = node_at(svg, &item.path) {
                node.add_attributes(mark.attributes()).ok();
            }
        }
    }
    svg.add_children([sauron::html::tags::style(
        [],
        [sauron::html::text(css(settings, &geo))],
    )])
    .ok();
}

/// Sizes in pixels, from the settings.
struct Scale {
    /// a character cell is `cell` wide and twice as high
    cell: f32,
    /// distance at which two strokes touch; hand-drawn strokes miss their joints
    near: f32,
}

impl Scale {
    fn new(s: &Settings) -> Self {
        let cell = s.scale * crate::Cell::width();
        Scale {
            cell,
            near: cell * 0.25 + s.sloppiness() * 2.5,
        }
    }
}

/// One cycle of `flow`, in seconds.
const FLOW_SECONDS: f32 = 0.6;

/// How many dashes of a dashed line one wave of `flow` spans.
const WAVE_DASHES: f32 = 4.0;

/// The dash and the gap of `flow`, in pixels.
fn flow_pattern(geo: &Scale) -> (f32, f32) {
    (geo.cell.max(1.0), (geo.cell * 0.6).max(1.0))
}

fn css(settings: &Settings, geo: &Scale) -> String {
    let (dash, gap) = flow_pattern(geo);
    // markers are not dashed, so they would sit at the end of a line still being drawn;
    // a discrete property flips halfway between keyframes, hence the 99.9% step
    let marker_hide = "marker-start: none; marker-end: none;";
    let rules = match settings.animation.unwrap_or(Animation::None) {
        Animation::Draw { .. } => format!(
            "@keyframes bob-draw {{ from {{ stroke-dasharray: 1 2; stroke-dashoffset: 1; {marker_hide} }} \
             99.9% {{ stroke-dasharray: 1 2; stroke-dashoffset: 0; {marker_hide} }} \
             to {{ stroke-dasharray: 1 2; stroke-dashoffset: 0; }} }}\n\
             @keyframes bob-fade {{ from {{ opacity: 0; }} }}\n\
             .svgbob .bob-draw {{ animation: bob-draw var(--d) ease-in-out var(--t) backwards; }}\n\
             .svgbob .bob-fade {{ animation: bob-fade var(--d) ease-out var(--t) backwards; }}"
        ),
        Animation::Flow => format!(
            "@keyframes bob-flow {{ from {{ stroke-dasharray: {dash} {gap}; stroke-dashoffset: {period}; }} \
             to {{ stroke-dasharray: {dash} {gap}; stroke-dashoffset: 0; }} }}\n\
             .svgbob .bob-flow {{ animation: bob-flow {FLOW_SECONDS}s linear infinite; }}\n\
             @keyframes bob-flow-dashed {{ 50% {{ opacity: 0.2; }} }}\n\
             .svgbob .bob-flow-dashed {{ animation: bob-flow-dashed {wave}s ease-in-out infinite; }}\n\
             .svgbob .bob-flow-back {{ animation-direction: reverse; }}",
            period = dash + gap,
            wave = WAVE_DASHES * FLOW_SECONDS,
        ),
        Animation::None => String::new(),
    };
    format!(
        "{rules}\n@media (prefers-reduced-motion: reduce) {{ .svgbob * {{ animation: none !important; }} }}"
    )
}

type P = (f32, f32);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// a line, drawn along its length
    Stroke,
    /// a mark that only shows whole: arrowheads, dots, dashed lines
    Solid,
    /// a colored area under the strokes
    Fill,
    Text,
}

#[derive(Debug)]
struct Item {
    /// child indices from the root
    path: Vec<usize>,
    tag: String,
    classes: Vec<String>,
    kind: Kind,
    /// the drawn geometry as polylines, one per subpath
    lines: Vec<Vec<P>>,
    bbox: (P, P),
    length: f32,
    /// the longest subpath: browsers dash every subpath on its own, so the passes of a
    /// hand-drawn stroke draw side by side and are done when the longest one is
    longest: f32,
}

impl Item {
    fn start(&self) -> P {
        self.lines[0][0]
    }
    fn end(&self) -> P {
        *self.lines[0].last().expect("not empty")
    }
    fn has(&self, class: &str) -> bool {
        self.classes.iter().any(|c| c == class)
    }
    /// a copy of a plain stroke drawn in color on top of it
    fn colored(&self) -> bool {
        self.has("bob-stroke") || self.has("bob-outline")
    }
    /// the classes a legend defines, as opposed to the ones svgmark sets
    fn color_classes(&self) -> impl Iterator<Item = &String> {
        const OWN: &[&str] = &[
            "solid",
            "broken",
            "filled",
            "nofill",
            "bg_filled",
            "bob-fill",
            "bob-stroke",
            "bob-outline",
            "bob-text",
            "bob-punch",
        ];
        self.classes
            .iter()
            .filter(|c| !OWN.contains(&c.as_str()) && !c.contains("_marked_"))
    }
    /// a shape's outline rather than a line between shapes
    fn is_outline(&self, geo: &Scale) -> bool {
        !matches!(self.tag.as_str(), "line" | "path" | "polyline")
            || self.lines.len() > 2
            || (self.lines[0].len() > 2
                && dist(self.start(), self.end()) <= geo.near)
    }
}

/// what an element gets: a css class and the timing of its animation
struct Mark {
    class: &'static str,
    timing: Option<(f32, f32)>,
    /// a negative `animation-delay` in seconds, so that the dashes of the lines that make
    /// up one arrow line up and move as one
    phase: Option<f32>,
    /// `pathLength` that makes the longest subpath one unit long
    path_length: f32,
}

impl Mark {
    fn attributes<MSG>(&self) -> Vec<sauron::Attribute<MSG>> {
        let mut attrs = vec![attr("class", self.class)];
        if let Some((delay, duration)) = self.timing {
            // sauron joins values of one attribute with a space, which would end a
            // declaration in an existing style without a semicolon
            attrs.push(attr(
                "style",
                format!(";--t:{};--d:{}", secs(delay), secs(duration)),
            ));
        }
        if let Some(phase) = self.phase {
            attrs.push(attr("style", format!(";animation-delay:{phase:.3}s")));
        }
        if self.class == "bob-draw" {
            let length = format!("{:.3}", self.path_length);
            attrs.push(attr(
                "pathLength",
                length
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_string(),
            ));
        }
        attrs
    }
}

fn secs(s: f32) -> String {
    let v = format!("{:.2}", s.max(0.0));
    let v = v.trim_end_matches('0').trim_end_matches('.');
    format!("{}s", if v.is_empty() { "0" } else { v })
}

/// The drawn elements of the tree, in document order.
fn collect<MSG>(
    node: &Node<MSG>,
    path: &mut Vec<usize>,
    out: &mut Vec<Item>,
    settings: &Settings,
) {
    for (i, child) in node.children().iter().enumerate() {
        let Some(tag) = child.tag() else { continue };
        path.push(i);
        match *tag {
            "g" => collect(child, path, out, settings),
            "style" | "defs" | "marker" => {}
            _ => {
                if let Some(item) = item(child, tag, path.clone(), settings) {
                    out.push(item);
                }
            }
        }
        path.pop();
    }
}

fn item<MSG>(
    node: &Node<MSG>,
    tag: &str,
    path: Vec<usize>,
    settings: &Settings,
) -> Option<Item> {
    let get = |name: &str| attribute(node, name);
    let num = |name: &str| {
        get(name)
            .and_then(|v| v.trim().parse::<f32>().ok())
            .unwrap_or(0.0)
    };
    let classes: Vec<String> = get("class")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let style = get("style").unwrap_or_default().replace(' ', "");
    let has = |c: &str| classes.iter().any(|x| x == c);
    if has("backdrop") {
        return None;
    }
    let no_stroke = style.contains("stroke:none");
    if no_stroke && style.contains("fill:none") {
        return None;
    }
    let lines: Vec<Vec<P>> = match tag {
        "line" => vec![vec![(num("x1"), num("y1")), (num("x2"), num("y2"))]],
        "rect" => {
            let (x, y, w, h) =
                (num("x"), num("y"), num("width"), num("height"));
            vec![vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)]]
        }
        "circle" | "ellipse" => {
            let (cx, cy) = (num("cx"), num("cy"));
            let (rx, ry) = if tag == "circle" {
                (num("r"), num("r"))
            } else {
                (num("rx"), num("ry"))
            };
            vec![(0..=24)
                .map(|k| {
                    let a = k as f32 / 24.0 * std::f32::consts::TAU;
                    (cx + rx * a.cos(), cy + ry * a.sin())
                })
                .collect()]
        }
        "polygon" | "polyline" => {
            let n = numbers(&get("points").unwrap_or_default());
            let mut pts: Vec<P> =
                n.chunks_exact(2).map(|c| (c[0], c[1])).collect();
            if tag == "polygon" && !pts.is_empty() {
                pts.push(pts[0]);
            }
            vec![pts]
        }
        "path" => parse_path(&get("d").unwrap_or_default()),
        "text" => {
            let content: String =
                node.children().iter().filter_map(|c| c.as_text()).collect();
            let chars = content.chars().count().max(1) as f32;
            let width = get("textLength")
                .and_then(|v| v.parse().ok())
                .unwrap_or(chars * settings.scale);
            let (x, y, size) = (num("x"), num("y"), settings.font_size as f32);
            vec![vec![
                (x - width / 2.0, y - size * 0.8),
                (x + width / 2.0, y + size * 0.2),
            ]]
        }
        _ => return None,
    };
    let lines: Vec<Vec<P>> =
        lines.into_iter().filter(|l| !l.is_empty()).collect();
    if lines.is_empty() {
        return None;
    }
    let kind = if tag == "text" {
        Kind::Text
    } else if has("bob-fill") || no_stroke {
        Kind::Fill
    } else if has("filled") || has("broken") || tag == "polygon" {
        Kind::Solid
    } else {
        Kind::Stroke
    };
    let all = || lines.iter().flatten();
    let min =
        all().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
    let max =
        all().fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
    let lengths: Vec<f32> = lines
        .iter()
        .map(|l| l.windows(2).map(|w| dist(w[0], w[1])).sum::<f32>())
        .collect();
    let length = lengths.iter().sum();
    let longest = lengths.iter().copied().fold(0.0, f32::max);
    // a zero-length line only carries a marker; a dash on it would show as a round dot
    let kind = if kind == Kind::Stroke && longest < 1.0 {
        Kind::Solid
    } else {
        kind
    };
    Some(Item {
        path,
        tag: tag.to_string(),
        classes,
        kind,
        lines,
        bbox: (min, max),
        length,
        longest,
    })
}

/// an attribute's values as the renderer would join them
fn attribute<MSG>(node: &Node<MSG>, name: &str) -> Option<String> {
    let values: Vec<String> = node
        .attributes()?
        .iter()
        .filter(|a| a.name == name)
        .flat_map(|a| {
            a.value
                .iter()
                .filter_map(|v| v.get_simple())
                .map(|v| v.to_string())
        })
        .filter(|v| !v.is_empty())
        .collect();
    (!values.is_empty()).then(|| values.join(" "))
}

fn node_at<'a, MSG>(
    node: &'a mut Node<MSG>,
    path: &[usize],
) -> Option<&'a mut Node<MSG>> {
    match path.split_first() {
        None => Some(node),
        Some((i, rest)) => node_at(node.children_mut()?.get_mut(*i)?, rest),
    }
}

fn numbers(s: &str) -> Vec<f32> {
    let mut out = vec![];
    let mut current = String::new();
    let flush = |current: &mut String, out: &mut Vec<f32>| {
        if let Ok(v) = current.parse() {
            out.push(v);
        }
        current.clear();
    };
    for c in s.chars() {
        let starts_new = (c == '-' && !current.ends_with(['e', 'E']))
            || (c == '.'
                && current.contains('.')
                && !current.contains(['e', 'E']));
        if c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E' {
            if starts_new && !current.is_empty() {
                flush(&mut current, &mut out);
            }
            current.push(c);
        } else {
            flush(&mut current, &mut out);
        }
    }
    flush(&mut current, &mut out);
    out
}

/// The subpaths of a path as polylines, curves and arcs flattened.
fn parse_path(d: &str) -> Vec<Vec<P>> {
    let mut tokens: Vec<(char, Vec<f32>)> = vec![];
    let mut rest = d;
    while let Some(at) =
        rest.find(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E')
    {
        let cmd = rest[at..].chars().next().expect("found");
        let tail = &rest[at + 1..];
        let end = tail
            .find(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E')
            .unwrap_or(tail.len());
        tokens.push((cmd, numbers(&tail[..end])));
        rest = &tail[end..];
    }
    let mut subpaths: Vec<Vec<P>> = vec![];
    let mut cur: Vec<P> = vec![];
    let (mut pos, mut start): (P, P) = ((0.0, 0.0), (0.0, 0.0));
    let mut finish = |cur: &mut Vec<P>, subpaths: &mut Vec<Vec<P>>| {
        if cur.len() > 1 {
            subpaths.push(std::mem::take(cur));
        }
        cur.clear();
    };
    for (cmd, n) in tokens {
        let rel = cmd.is_ascii_lowercase();
        let at = |pos: P, x: f32, y: f32| {
            if rel {
                (pos.0 + x, pos.1 + y)
            } else {
                (x, y)
            }
        };
        match cmd.to_ascii_uppercase() {
            'M' => {
                for (i, c) in n.chunks_exact(2).enumerate() {
                    pos = at(pos, c[0], c[1]);
                    if i == 0 {
                        finish(&mut cur, &mut subpaths);
                        start = pos;
                    }
                    cur.push(pos);
                }
            }
            'L' | 'T' => {
                for c in n.chunks_exact(2) {
                    pos = at(pos, c[0], c[1]);
                    cur.push(pos);
                }
            }
            'H' => {
                for x in n {
                    pos = (if rel { pos.0 + x } else { x }, pos.1);
                    cur.push(pos);
                }
            }
            'V' => {
                for y in n {
                    pos = (pos.0, if rel { pos.1 + y } else { y });
                    cur.push(pos);
                }
            }
            'C' | 'S' | 'Q' => {
                let k = match cmd.to_ascii_uppercase() {
                    'C' => 6,
                    _ => 4,
                };
                for c in n.chunks_exact(k) {
                    let pts: Vec<P> = c
                        .chunks_exact(2)
                        .map(|p| at(pos, p[0], p[1]))
                        .collect();
                    let mut ctrl = vec![pos];
                    ctrl.extend(pts);
                    for s in 1..=8 {
                        cur.push(bezier(&ctrl, s as f32 / 8.0));
                    }
                    pos = *ctrl.last().expect("has points");
                }
            }
            'A' => {
                for c in n.chunks_exact(7) {
                    let to = at(pos, c[5], c[6]);
                    cur.extend(arc(
                        pos,
                        c[0],
                        c[1],
                        c[2],
                        c[3] != 0.0,
                        c[4] != 0.0,
                        to,
                    ));
                    pos = to;
                }
            }
            'Z' => {
                cur.push(start);
                pos = start;
            }
            _ => {}
        }
    }
    finish(&mut cur, &mut subpaths);
    subpaths
}

fn bezier(ctrl: &[P], t: f32) -> P {
    let mut pts = ctrl.to_vec();
    while pts.len() > 1 {
        pts = pts
            .windows(2)
            .map(|w| {
                (
                    w[0].0 + (w[1].0 - w[0].0) * t,
                    w[0].1 + (w[1].1 - w[0].1) * t,
                )
            })
            .collect();
    }
    pts[0]
}

/// An elliptical arc as points, from the endpoint to the center parameterization of the
/// SVG specification (implementation notes, F.6.5).
fn arc(
    from: P,
    rx: f32,
    ry: f32,
    rotation: f32,
    large: bool,
    sweep: bool,
    to: P,
) -> Vec<P> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || from == to {
        return vec![to];
    }
    let phi = rotation.to_radians();
    let (sin, cos) = phi.sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).max(0.0).sqrt();
    let (cx1, cy1) = (coef * rx * y1 / ry, -coef * ry * x1 / rx);
    let (cx, cy) = (
        cos * cx1 - sin * cy1 + (from.0 + to.0) / 2.0,
        sin * cx1 + cos * cy1 + (from.1 + to.1) / 2.0,
    );
    let angle =
        |u: P, v: P| (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1);
    let u = ((x1 - cx1) / rx, (y1 - cy1) / ry);
    let theta = angle((1.0, 0.0), u);
    let mut delta = angle(u, ((-x1 - cx1) / rx, (-y1 - cy1) / ry));
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    (1..=12)
        .map(|k| {
            let a = theta + delta * k as f32 / 12.0;
            (
                cx + rx * cos * a.cos() - ry * sin * a.sin(),
                cy + rx * sin * a.cos() + ry * cos * a.sin(),
            )
        })
        .collect()
}

fn dist(a: P, b: P) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn segment_distance(p: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    dist(p, (a.0 + t * dx, a.1 + t * dy))
}

fn point_distance(p: P, item: &Item) -> f32 {
    item.lines
        .iter()
        .flat_map(|l| {
            l.windows(2)
                .map(|w| segment_distance(p, w[0], w[1]))
                .chain(l.first().map(|q| dist(p, *q)))
        })
        .fold(f32::MAX, f32::min)
}

fn boxes_near(a: (P, P), b: (P, P), margin: f32) -> bool {
    a.0 .0 - margin <= b.1 .0
        && b.0 .0 - margin <= a.1 .0
        && a.0 .1 - margin <= b.1 .1
        && b.0 .1 - margin <= a.1 .1
}

/// whether two elements touch: a point of one lies on the other
fn touch(a: &Item, b: &Item, near: f32) -> bool {
    if !boxes_near(a.bbox, b.bbox, near) {
        return false;
    }
    let on = |x: &Item, y: &Item| {
        x.lines
            .iter()
            .flatten()
            .any(|p| point_distance(*p, y) <= near)
    };
    on(a, b) || on(b, a)
}

/// points every few pixels along the element
fn samples(item: &Item, step: f32) -> Vec<P> {
    let mut out = vec![];
    for line in &item.lines {
        for w in line.windows(2) {
            let n = (dist(w[0], w[1]) / step).ceil().max(1.0) as usize;
            out.extend((0..n).map(|k| {
                let t = k as f32 / n as f32;
                (
                    w[0].0 + (w[1].0 - w[0].0) * t,
                    w[0].1 + (w[1].1 - w[0].1) * t,
                )
            }));
        }
        out.extend(line.last());
    }
    out
}

/// For each colored stroke that lies on plain strokes, those plain strokes: the color
/// layer draws over the diagram, and its copy should move with the original.
fn shadows(items: &[Item], geo: &Scale) -> BTreeMap<usize, Vec<usize>> {
    let plain: Vec<usize> = (0..items.len())
        .filter(|i| {
            matches!(items[*i].kind, Kind::Stroke | Kind::Solid)
                && !items[*i].colored()
        })
        .collect();
    let mut out = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        if !item.colored() || !matches!(item.kind, Kind::Stroke | Kind::Solid) {
            continue;
        }
        let candidates: Vec<usize> = plain
            .iter()
            .copied()
            .filter(|p| boxes_near(items[*p].bbox, item.bbox, geo.near))
            .collect();
        if candidates.is_empty() {
            continue;
        }
        let mut owners = vec![];
        let covered = samples(item, geo.cell / 2.0).into_iter().all(|p| {
            let owner = candidates
                .iter()
                .copied()
                .find(|c| point_distance(p, &items[*c]) <= 1.0);
            if let Some(o) = owner.filter(|o| !owners.contains(o)) {
                owners.push(o);
            }
            owner.is_some()
        });
        if covered {
            out.insert(i, owners);
        }
    }
    out
}

/// Where a pen reads: rows from the top, then from the left.
fn reading_key(item: &Item, geo: &Scale) -> (i32, f32) {
    (
        (item.bbox.0 .1 / (geo.cell * 2.0)).floor() as i32,
        item.bbox.0 .0,
    )
}

/// The order a hand draws the strokes in: from the first in reading order on along the
/// strokes it touches, and back to the next in reading order when a line ends.
fn drawing_order(items: &[Item], strokes: &[usize], geo: &Scale) -> Vec<usize> {
    let key = |i: usize| reading_key(&items[i], geo);
    let earliest = |set: &mut dyn Iterator<Item = usize>| {
        set.min_by(|a, b| {
            key(*a)
                .partial_cmp(&key(*b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    };
    let mut remaining: Vec<usize> = strokes.to_vec();
    let mut order = vec![];
    let mut last: Option<usize> = None;
    while !remaining.is_empty() {
        let next = last
            .and_then(|l| {
                earliest(
                    &mut remaining
                        .iter()
                        .copied()
                        .filter(|r| touch(&items[l], &items[*r], geo.near)),
                )
            })
            .or_else(|| earliest(&mut remaining.iter().copied()))
            .expect("not empty");
        remaining.retain(|r| *r != next);
        order.push(next);
        last = Some(next);
    }
    order
}

/// `(delay, duration)` of every element for `draw`
fn draw(items: &[Item], geo: &Scale, seconds: f32) -> Vec<Option<Mark>> {
    let shadows = shadows(items, geo);
    let strokes: Vec<usize> = (0..items.len())
        .filter(|i| {
            matches!(items[*i].kind, Kind::Stroke | Kind::Solid)
                && !shadows.contains_key(i)
        })
        .collect();
    let order = drawing_order(items, &strokes, geo);

    let fade = (seconds * 0.12).clamp(0.2, 0.6);
    let budget = seconds - fade;
    let weight = |i: usize| match items[i].kind {
        Kind::Stroke => items[i].longest.max(geo.cell),
        _ => geo.cell * 2.0,
    };
    let total: f32 = order.iter().map(|i| weight(*i)).sum::<f32>().max(1.0);
    let mut timing: Vec<Option<(f32, f32)>> = vec![None; items.len()];
    let mut clock = 0.0;
    for i in &order {
        let duration = weight(*i) / total * budget;
        timing[*i] = Some((clock, duration));
        clock += duration;
    }
    for (shadow, owners) in &shadows {
        let start = owners
            .iter()
            .filter_map(|o| timing[*o])
            .map(|t| t.0)
            .fold(f32::MAX, f32::min);
        let end = owners
            .iter()
            .filter_map(|o| timing[*o])
            .map(|t| t.0 + t.1)
            .fold(0.0, f32::max);
        timing[*shadow] = (start <= end).then_some((start, end - start));
    }
    let end_of = |i: usize, timing: &[Option<(f32, f32)>]| {
        timing[i].map_or(0.0, |t| t.0 + t.1)
    };
    let drawn: Vec<usize> =
        (0..items.len()).filter(|i| timing[*i].is_some()).collect();
    let nearest = |item: &Item, timing: &[Option<(f32, f32)>]| {
        let center = center(item);
        drawn
            .iter()
            .min_by(|a, b| {
                point_distance(center, &items[**a])
                    .total_cmp(&point_distance(center, &items[**b]))
            })
            .map_or(0.0, |i| end_of(*i, timing))
    };
    for (i, item) in items.iter().enumerate() {
        let after = match item.kind {
            Kind::Fill => outline_of(item, items, &drawn, geo)
                .into_iter()
                .map(|o| end_of(o, &timing))
                .reduce(f32::max)
                .unwrap_or_else(|| nearest(item, &timing)),
            Kind::Text => {
                let c = center(item);
                drawn
                    .iter()
                    .filter(|d| encloses(&items[**d], c))
                    .map(|d| end_of(*d, &timing))
                    .reduce(f32::max)
                    .unwrap_or_else(|| nearest(item, &timing))
            }
            _ => continue,
        };
        timing[i] = Some((after, fade));
    }
    items
        .iter()
        .zip(timing)
        .map(|(item, t)| {
            let timing = Some(t?);
            let class = if item.kind == Kind::Stroke {
                "bob-draw"
            } else {
                "bob-fade"
            };
            let path_length = if item.longest > 0.0 {
                item.length / item.longest
            } else {
                1.0
            };
            Some(Mark {
                phase: None,
                class,
                timing,
                path_length,
            })
        })
        .collect()
}

fn center(item: &Item) -> P {
    (
        (item.bbox.0 .0 + item.bbox.1 .0) / 2.0,
        (item.bbox.0 .1 + item.bbox.1 .1) / 2.0,
    )
}

/// whether the element closes around `p`: its bounding box holds it and it is a shape
/// or a group of lines on all sides, so text in a box comes after the box
fn encloses(item: &Item, p: P) -> bool {
    let (a, b) = item.bbox;
    item.lines.iter().flatten().count() > 2
        && a.0 < p.0
        && p.0 < b.0
        && a.1 < p.1
        && p.1 < b.1
}

/// The strokes that outline a fill: of its color and around its edge, else any stroke
/// around its edge.
fn outline_of(
    fill: &Item,
    items: &[Item],
    drawn: &[usize],
    geo: &Scale,
) -> Vec<usize> {
    let margin = geo.cell * 1.5;
    let (lo, hi) = fill.bbox;
    let around = |s: &Item| {
        let (a, b) = s.bbox;
        let inside = a.0 >= lo.0 - margin
            && a.1 >= lo.1 - margin
            && b.0 <= hi.0 + margin
            && b.1 <= hi.1 + margin;
        let band = geo.cell * 0.75;
        let on_edge = a.0 <= lo.0 + band
            || a.1 <= lo.1 + band
            || b.0 >= hi.0 - band
            || b.1 >= hi.1 - band;
        inside && on_edge
    };
    let colors: Vec<&String> = fill.color_classes().collect();
    let candidates: Vec<usize> = drawn
        .iter()
        .copied()
        .filter(|d| {
            matches!(items[*d].kind, Kind::Stroke | Kind::Solid)
                && around(&items[*d])
        })
        .collect();
    let same_color: Vec<usize> = candidates
        .iter()
        .copied()
        .filter(|d| items[*d].color_classes().any(|c| colors.contains(&c)))
        .collect();
    if same_color.is_empty() {
        candidates
    } else {
        same_color
    }
}

/// `flow`: dashes on the lines that lead to an arrowhead, moving towards it.
fn flow(items: &[Item], geo: &Scale) -> Vec<Option<Mark>> {
    let shadows = shadows(items, geo);
    let lines: Vec<usize> = (0..items.len())
        .filter(|i| {
            items[*i].kind != Kind::Text && items[*i].kind != Kind::Fill
        })
        .filter(|i| {
            !items[*i].has("filled")
                && !items[*i].is_outline(geo)
                && !shadows.contains_key(i)
        })
        .collect();

    // the line ends, joined where they meet
    let mut nodes: Vec<P> = vec![];
    let mut node_of =
        |p: P| match nodes.iter().position(|n| dist(*n, p) <= geo.near) {
            Some(n) => n,
            None => {
                nodes.push(p);
                nodes.len() - 1
            }
        };
    let mut edges: Vec<(usize, usize, usize)> = lines
        .iter()
        .map(|i| (*i, node_of(items[*i].start()), node_of(items[*i].end())))
        .collect();
    let bridges = dash_bridges(items, &lines, geo);
    let mut dashed: Vec<usize> =
        bridges.iter().flat_map(|(x, y, _, _)| [*x, *y]).collect();
    edges.extend(
        bridges
            .iter()
            .map(|(_, _, a, b)| (BRIDGE, node_of(*a), node_of(*b))),
    );
    let length = |e: usize| {
        let (i, a, b) = edges[e];
        if i == BRIDGE {
            dist(nodes[a], nodes[b])
        } else {
            items[i].length
        }
    };
    let mut incident: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (e, (_, a, b)) in edges.iter().enumerate() {
        incident.entry(*a).or_default().push(e);
        if a != b {
            incident.entry(*b).or_default().push(e);
        }
    }

    // arrowheads: filled triangles, and arrow markers
    let mut tips: Vec<usize> = vec![];
    for item in items
        .iter()
        .filter(|it| it.tag == "polygon" && it.lines[0].len() == 4)
    {
        let c = center(item);
        let size = dist(item.bbox.0, item.bbox.1);
        let found = (0..nodes.len())
            .filter(|n| dist(nodes[*n], c) <= size + geo.near)
            .min_by(|a, b| dist(nodes[*a], c).total_cmp(&dist(nodes[*b], c)));
        tips.extend(found);
    }
    for (i, a, b) in edges.iter().filter(|e| e.0 != BRIDGE) {
        if items[*i].has("start_marked_arrow") {
            tips.push(*a);
        }
        if items[*i].has("end_marked_arrow") {
            tips.push(*b);
        }
    }

    // walk back from each arrowhead, along the line it ends
    let mut toward: Vec<Option<usize>> = vec![None; edges.len()];
    let mut queue: Vec<usize> = tips.clone();
    let mut entered: Vec<Option<P>> = vec![None; nodes.len()];
    // how far each node is from the arrowhead its line leads to
    let mut from_tip: Vec<f32> = vec![0.0; nodes.len()];
    while let Some(n) = queue.pop() {
        let around = incident.get(&n).cloned().unwrap_or_default();
        let free: Vec<usize> = around
            .iter()
            .copied()
            .filter(|e| toward[*e].is_none())
            .collect();
        let out_dir = entered[n];
        let next: Vec<usize> =
            if (tips.contains(&n) && out_dir.is_none()) || around.len() == 2 {
                free
            } else if let Some(dir) = out_dir {
                // through a junction only straight on
                free.into_iter()
                    .filter(|e| {
                        let other = other_end(&edges[*e], n);
                        let v = (
                            nodes[other].0 - nodes[n].0,
                            nodes[other].1 - nodes[n].1,
                        );
                        let len = (v.0 * v.0 + v.1 * v.1).sqrt().max(1e-3);
                        (v.0 * dir.0 + v.1 * dir.1) / len < -0.9
                    })
                    .take(1)
                    .collect()
            } else {
                vec![]
            };
        for e in next {
            toward[e] = Some(n);
            let from = other_end(&edges[e], n);
            let v = (nodes[n].0 - nodes[from].0, nodes[n].1 - nodes[from].1);
            let len = (v.0 * v.0 + v.1 * v.1).sqrt().max(1e-3);
            if entered[from].is_none() && !tips.contains(&from) {
                entered[from] = Some((v.0 / len, v.1 / len));
                from_tip[from] = from_tip[n] + length(e);
                queue.push(from);
            }
        }
    }

    // A dash pattern runs from the start of its path. Shifting each line's cycle by how
    // far its start is from the arrowhead puts all of them on one pattern, so a line
    // drawn in pieces, such as a dashed one, moves as one line.
    let (dash, gap) = flow_pattern(geo);
    let mut back: BTreeMap<usize, bool> = BTreeMap::new();
    let mut phase: BTreeMap<usize, f32> = BTreeMap::new();
    for (e, (i, a, b)) in edges.iter().enumerate() {
        let Some(t) = toward[e] else { continue };
        if *i == BRIDGE {
            continue;
        }
        let rev = t != *b;
        back.insert(*i, rev);
        if dashed.contains(i) {
            // dashing the dashes of a dashed line again breaks them into dots; a wave of
            // brightness runs along them towards the arrowhead instead
            let wave = WAVE_DASHES * 2.0 * geo.cell;
            let at = from_tip[t] + length(e) / 2.0;
            phase.insert(*i, -(at / wave).rem_euclid(1.0) * WAVE_DASHES * FLOW_SECONDS);
            continue;
        }
        let period = dash + gap;
        let shift = if rev {
            -from_tip[*a] - dash
        } else {
            -from_tip[*a]
        };
        phase.insert(*i, (shift.rem_euclid(period) / period - 1.0) * FLOW_SECONDS);
    }
    for (shadow, owners) in &shadows {
        let item = &items[*shadow];
        let v = (item.end().0 - item.start().0, item.end().1 - item.start().1);
        if let Some((o, rev)) =
            owners.iter().find_map(|o| back.get(o).map(|r| (*o, *r)))
        {
            let owner = &items[o];
            let w = (
                owner.end().0 - owner.start().0,
                owner.end().1 - owner.start().1,
            );
            let same = v.0 * w.0 + v.1 * w.1 >= 0.0;
            back.insert(*shadow, rev == same);
            let wave = dashed.contains(&o);
            if same || wave {
                if let Some(p) = phase.get(&o).copied() {
                    phase.insert(*shadow, p);
                }
            }
            if wave {
                dashed.push(*shadow);
            }
        }
    }
    (0..items.len())
        .map(|i| {
            back.get(&i).map(|rev| Mark {
                phase: phase.get(&i).copied(),
                class: match (dashed.contains(&i), *rev) {
                    (false, false) => "bob-flow",
                    (false, true) => "bob-flow bob-flow-back",
                    (true, _) => "bob-flow bob-flow-dashed",
                },
                timing: None,
                path_length: 1.0,
            })
        })
        .collect()
}

/// The item of an edge that joins two dashes of one dashed line.
const BRIDGE: usize = usize::MAX;

/// The gaps of dashed lines: the two lines and the two points to join.
///
/// `- - ->` draws every `-` as a line of its own. Two straight lines continue each other
/// when they lie on one line, one of them is a single dash, and at most one cell is
/// empty between them.
fn dash_bridges(
    items: &[Item],
    lines: &[usize],
    geo: &Scale,
) -> Vec<(usize, usize, P, P)> {
    let straight: Vec<(usize, &Item)> = lines
        .iter()
        .map(|i| (*i, &items[*i]))
        .filter(|(_, it)| it.lines.len() == 1 && it.lines[0].len() == 2)
        .collect();
    let dir = |it: &Item| {
        let (a, b) = (it.start(), it.end());
        let len = dist(a, b).max(1e-3);
        ((b.0 - a.0) / len, (b.1 - a.1) / len)
    };
    let mut bridges = vec![];
    for (k, (xi, x)) in straight.iter().enumerate() {
        for (yi, y) in &straight[k + 1..] {
            if x.length.min(y.length) > geo.cell * 1.05 {
                continue;
            }
            let (dx, dy) = (dir(x), dir(y));
            if (dx.0 * dy.1 - dx.1 * dy.0).abs() > 0.05 {
                continue;
            }
            let ends = [
                (x.start(), y.start()),
                (x.start(), y.end()),
                (x.end(), y.start()),
                (x.end(), y.end()),
            ];
            let (p, q) = ends
                .into_iter()
                .min_by(|a, b| dist(a.0, a.1).total_cmp(&dist(b.0, b.1)))
                .expect("four pairs");
            let gap = dist(p, q);
            let across = ((q.0 - p.0) * dx.1 - (q.1 - p.1) * dx.0).abs();
            // the cell a vertical gap spans is twice as high as it is wide
            let reach = geo.cell * (1.05 + dx.1.abs());
            if gap > geo.near && gap <= reach && across <= geo.near {
                bridges.push((*xi, *yi, p, q));
            }
        }
    }
    bridges
}

fn other_end(edge: &(usize, usize, usize), n: usize) -> usize {
    if edge.1 == n {
        edge.2
    } else {
        edge.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_documented_values() {
        assert_eq!("none".parse(), Ok(Animation::None));
        assert_eq!("flow".parse(), Ok(Animation::Flow));
        assert_eq!(" Draw ".parse(), Ok(Animation::Draw { seconds: 3.0 }));
        assert_eq!("draw 4s".parse(), Ok(Animation::Draw { seconds: 4.0 }));
        assert_eq!("draw 2.5".parse(), Ok(Animation::Draw { seconds: 2.5 }));
        for value in ["none", "flow", "draw 4s", "draw 2.5s"] {
            let a: Animation = value.parse().unwrap();
            assert_eq!(a.to_string(), value);
        }
    }

    #[test]
    fn refuses_with_a_reason() {
        let err = |s: &str| s.parse::<Animation>().unwrap_err();
        assert!(
            err("bounce").contains("unknown animation \"bounce\""),
            "{}",
            err("bounce")
        );
        assert!(err("").contains("unknown animation"));
        assert!(err("draw fast").contains("not a number of seconds"));
        assert!(err("draw 100s").contains("between 0.5s and 30s"));
        assert!(err("draw NaN").contains("between"));
        assert!(err("draw 0s").contains("between"));
        assert!(err("draw 4s 5s").contains("unknown animation"));
    }

    #[test]
    fn path_lengths_follow_lines_and_arcs() {
        let lines = parse_path("M 0,0 L 10,0 L 10,10");
        assert_eq!(lines.len(), 1);
        let quarter = parse_path("M 10,0 A 10,10 0,0,1 0,10");
        let len: f32 = quarter[0].windows(2).map(|w| dist(w[0], w[1])).sum();
        assert!((len - std::f32::consts::PI * 5.0).abs() < 0.2, "{len}");
        assert_eq!(parse_path("M1,2 C3,4 5,6 7,8 M9,9 L1-1").len(), 2);
        assert_eq!(numbers("1-2.5.5e-1"), vec![1.0, -2.5, 0.05]);
    }

    #[test]
    fn secs_are_short() {
        assert_eq!(secs(1.0), "1s");
        assert_eq!(secs(0.0), "0s");
        assert_eq!(secs(0.126), "0.13s");
    }

    fn render(art: &str, animation: &str, sloppiness: f32) -> String {
        let settings = Settings {
            animation: Some(animation.parse().unwrap()),
            style: Some(if sloppiness > 0.0 { crate::Style::Sketch } else { crate::Style::Precise }),
            ..Settings::default()
        };
        crate::to_svg_with_settings(art, &settings)
    }

    /// `(tag, first y coordinate, delay)` of every timed element, in document order
    fn delays(svg: &str) -> Vec<(String, f32, f32)> {
        svg.lines()
            .filter_map(|line| {
                let line = line.trim();
                let tag =
                    line.strip_prefix('<')?.split(' ').next()?.to_string();
                let value = |key: &str| {
                    let at = line.find(key)? + key.len();
                    line[at..]
                        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
                        .next()?
                        .parse::<f32>()
                        .ok()
                };
                let y = value(" y1=\"")
                    .or_else(|| value(" y=\""))
                    .or_else(|| value(" d=\"M"))?;
                Some((tag, y, value("--t:")?))
            })
            .collect()
    }

    const STACK: &str = "  +-------+\n  |  top  |\n  +-------+\n\n  ---------->\n\n  +-------+\n  |bottom |\n  +-------+\n";

    #[test]
    fn none_adds_nothing() {
        let plain = crate::to_svg_with_settings(STACK, &Settings::default());
        assert_eq!(render(STACK, "none", 0.0), plain);
        for word in ["@keyframes", "bob-draw", "bob-flow", "pathLength", "--t:"]
        {
            assert!(!plain.contains(word), "{word}");
        }
    }

    #[test]
    fn legend_animate_applies_unless_an_option_is_given() {
        let art = "+--+   +--+\n|  |-->|  |\n+--+   +--+\n\n# Legend:\nanimate: flow\n";
        assert!(crate::to_svg(art).contains("bob-flow"));
        let none = Settings { animation: Some(Animation::None), ..Settings::default() };
        assert!(!crate::to_svg_with_settings(art, &none).contains("@keyframes"));
        let draw = Settings { animation: Some(Animation::Draw { seconds: 2.0 }), ..Settings::default() };
        let svg = crate::to_svg_with_settings(art, &draw);
        assert!(svg.contains("bob-draw") && !svg.contains("bob-flow"));
    }

    #[test]
    fn draw_delays_follow_reading_order() {
        for sloppiness in [0.0, 1.0] {
            let svg = render(STACK, "draw", sloppiness);
            let strokes: Vec<_> = delays(&svg)
                .into_iter()
                .filter(|(tag, ..)| tag != "text")
                .collect();
            assert!(strokes.len() >= 3, "{svg}");
            let mut by_delay = strokes.clone();
            by_delay.sort_by(|a, b| a.2.total_cmp(&b.2));
            let rows: Vec<f32> = by_delay.iter().map(|(_, y, _)| *y).collect();
            assert!(
                rows.windows(2).all(|w| w[0] <= w[1] + 16.0),
                "{rows:?}\n{svg}"
            );
            let last = by_delay.last().unwrap().2;
            assert!(last < 3.0, "{last}");
        }
    }

    #[test]
    fn text_shows_after_its_box() {
        let svg = render(STACK, "draw", 0.0);
        let all = delays(&svg);
        let text = all
            .iter()
            .find(|(tag, y, _)| tag == "text" && *y > 100.0)
            .expect("bottom text");
        let bottom_box = all
            .iter()
            .filter(|(tag, y, _)| tag != "text" && *y > 90.0)
            .map(|d| d.2)
            .fold(0.0, f32::max);
        assert!(text.2 >= bottom_box, "{text:?} {bottom_box}");
    }

    #[test]
    fn hidden_states_live_only_in_keyframes() {
        for animation in ["draw", "flow"] {
            let svg = render(
                "+--+\n|{a}|--->\n+--+\n\n# Legend:\na = #2563eb/#dbeafe\n",
                animation,
                0.0,
            );
            let style: String = svg
                .split("<style>")
                .skip(1)
                .map(|s| s.split("</style>").next().unwrap())
                .collect();
            let outside_keyframes: String = style
                .split("@keyframes")
                .enumerate()
                .map(|(i, part)| {
                    if i == 0 {
                        part
                    } else {
                        part.split_once("} }").map_or("", |(_, rest)| rest)
                    }
                })
                .collect();
            for hidden in
                ["opacity: 0", "stroke-dashoffset", "stroke-dasharray: 1 2"]
            {
                assert!(
                    !outside_keyframes.contains(hidden),
                    "{animation}: {hidden} in {outside_keyframes}"
                );
            }
            assert!(
                style.contains("animation: none !important"),
                "reduced motion"
            );
            assert!(
                !style.contains("forwards") && !style.contains(" both"),
                "{style}"
            );
        }
    }

    #[test]
    fn flow_runs_along_every_dash_of_a_dashed_arrow() {
        let svg = render("|<- - - - -  data  - - - - ->|\n", "flow", 0.0);
        let dashes: Vec<&str> = svg
            .lines()
            .filter(|l| l.trim_start().starts_with("<line") && l.contains("y1=\"8\""))
            .collect();
        assert!(dashes.len() >= 8, "{svg}");
        for dash in &dashes {
            assert!(dash.contains("bob-flow-dashed"), "{dash}");
            assert!(dash.contains("animation-delay:-"), "{dash}");
        }
        assert!(svg.contains("@keyframes bob-flow-dashed"));
    }

    #[test]
    fn flow_moves_arrows_not_shapes() {
        let svg = render(
            "+--+      +--+\n|  |----->|  |\n+--+      +--+\n",
            "flow",
            0.0,
        );
        let flowing: Vec<&str> = svg
            .lines()
            .filter(|l| l.contains("class=") && l.contains("bob-flow"))
            .collect();
        assert_eq!(flowing.len(), 1, "{svg}");
        assert!(
            flowing[0].trim_start().starts_with("<line"),
            "{}",
            flowing[0]
        );
        assert!(!flowing[0].contains("bob-flow-back"));
        let back = render(
            "+--+      +--+\n|  |<-----|  |\n+--+      +--+\n",
            "flow",
            0.0,
        );
        let line = back
            .lines()
            .find(|l| l.contains("class=") && l.contains("bob-flow"))
            .expect("flows");
        let x1: f32 = line
            .split("x1=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let x2: f32 = line
            .split("x2=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(line.contains("bob-flow-back"), x1 < x2, "{line}");
    }
}
