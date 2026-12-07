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
///
/// `reveal` draws the whole diagram once. The others loop on the arrows only, as
/// [Excalidraw Animate](https://github.com/8gears/excalidraw-animate) does: an arrow moves
/// towards its head, and an arrow with a head at both ends moves back and forth.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Animation {
    /// a static drawing
    #[default]
    None,
    /// draws the strokes once in reading order, as a hand would, then stays
    Reveal {
        /// the whole drawing takes this long
        seconds: f32,
    },
    /// each arrow draws itself, holds, and starts again
    Draw {
        /// one cycle
        seconds: f32,
        /// draws one time and stays drawn, rather than starting again
        once: bool,
    },
    /// dashes march along each arrow
    Flow {
        /// the time a dash takes to move one dash and gap on
        seconds: f32,
    },
    /// each arrow fades out and in
    Pulse {
        /// one cycle
        seconds: f32,
    },
}

impl Animation {
    pub const DEFAULT_REVEAL_SECONDS: f32 = 3.0;
    pub const MIN_REVEAL_SECONDS: f32 = 0.5;
    pub const MAX_REVEAL_SECONDS: f32 = 30.0;
    /// the cycles of the looping animations, from Excalidraw Animate
    pub const DEFAULT_DRAW_SECONDS: f32 = 2.0;
    pub const DEFAULT_FLOW_SECONDS: f32 = 1.0;
    pub const DEFAULT_PULSE_SECONDS: f32 = 1.5;
    pub const MIN_CYCLE_SECONDS: f32 = 0.1;
    pub const MAX_CYCLE_SECONDS: f32 = 20.0;

    const NAMES: &'static str = "none, flow, draw, pulse or reveal, each but none with an optional duration such as 2s; draw also takes `once`, as in `draw 3s once`";
}

impl FromStr for Animation {
    type Err = String;

    /// `none`, or `flow`, `draw`, `pulse`, `reveal` with an optional duration: `draw 4s`,
    /// `flow 0.5`, `reveal 2.5s`
    fn from_str(s: &str) -> Result<Self, String> {
        let words: Vec<String> =
            s.split_whitespace().map(str::to_ascii_lowercase).collect();
        let mut words: Vec<&str> = words.iter().map(String::as_str).collect();
        let once = words.last() == Some(&"once");
        if once {
            words.pop();
            if words.first() != Some(&"draw") {
                return Err(format!(
                    "only draw runs `once`, as in `draw 3s once`; {:?} loops or already runs once",
                    s.trim()
                ));
            }
        }
        let (name, duration) = match words.as_slice() {
            [name] => (*name, None),
            [name, duration] => (*name, Some(*duration)),
            _ => {
                return Err(format!(
                    "unknown animation {:?}, use {}",
                    s.trim(),
                    Self::NAMES
                ))
            }
        };
        let (default, min, max) = match name {
            "none" if duration.is_none() => return Ok(Animation::None),
            "reveal" => (
                Self::DEFAULT_REVEAL_SECONDS,
                Self::MIN_REVEAL_SECONDS,
                Self::MAX_REVEAL_SECONDS,
            ),
            "draw" => (
                Self::DEFAULT_DRAW_SECONDS,
                Self::MIN_CYCLE_SECONDS,
                Self::MAX_CYCLE_SECONDS,
            ),
            "flow" => (
                Self::DEFAULT_FLOW_SECONDS,
                Self::MIN_CYCLE_SECONDS,
                Self::MAX_CYCLE_SECONDS,
            ),
            "pulse" => (
                Self::DEFAULT_PULSE_SECONDS,
                Self::MIN_CYCLE_SECONDS,
                Self::MAX_CYCLE_SECONDS,
            ),
            _ => {
                return Err(format!(
                    "unknown animation {:?}, use {}",
                    s.trim(),
                    Self::NAMES
                ))
            }
        };
        let seconds = match duration {
            None => default,
            Some(duration) => {
                let number = duration.strip_suffix('s').unwrap_or(duration);
                let seconds: f32 = number.parse().map_err(|_| {
                    format!("animation duration {duration:?} is not a number of seconds, such as 2s")
                })?;
                // `!(..)` also refuses NaN
                if !(min..=max).contains(&seconds) {
                    return Err(format!(
                        "{name} duration {duration} must be between {min}s and {max}s"
                    ));
                }
                seconds
            }
        };
        Ok(match name {
            "reveal" => Animation::Reveal { seconds },
            "draw" => Animation::Draw { seconds, once },
            "flow" => Animation::Flow { seconds },
            _ => Animation::Pulse { seconds },
        })
    }
}

impl fmt::Display for Animation {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Animation::None => write!(f, "none"),
            Animation::Reveal { seconds } => write!(f, "reveal {seconds}s"),
            Animation::Draw { seconds, once: false } => write!(f, "draw {seconds}s"),
            Animation::Draw { seconds, once: true } => write!(f, "draw {seconds}s once"),
            Animation::Flow { seconds } => write!(f, "flow {seconds}s"),
            Animation::Pulse { seconds } => write!(f, "pulse {seconds}s"),
        }
    }
}

/// Adds the animation to `svg`, the root that `CellBuffer` builds.
pub(crate) fn apply<MSG>(
    svg: &mut Node<MSG>,
    settings: &Settings,
    classes: &[(String, Animation)],
) {
    let global = settings.animation.unwrap_or(Animation::None);
    if !settings.include_styles
        || (global == Animation::None && classes.is_empty())
    {
        return;
    }
    let geo = Scale::new(settings);
    split_at_tees(svg, settings, &geo);
    let mut items = vec![];
    collect(svg, &mut vec![], &mut items, settings);
    let (marks, rules) = plan(&items, &geo, global, classes);
    if rules.is_empty() {
        return;
    }
    for (item, mark) in items.iter().zip(marks) {
        if let Some(mark) = mark {
            if let Some(node) = node_at(svg, &item.path) {
                node.add_attributes(mark.attributes()).ok();
            }
        }
    }
    let css = format!(
        "{rules}\n@media (prefers-reduced-motion: reduce) {{ .svgbob * {{ animation: none !important; }} }}"
    );
    svg.add_children([sauron::html::tags::style(
        [],
        [sauron::html::text(css)],
    )])
    .ok();
}

/// Splits each straight line where another line ends on it, as the bar of a T, so the
/// stem joins the bar at a line end and an arrow can run from the stem into either half.
fn split_at_tees<MSG>(svg: &mut Node<MSG>, settings: &Settings, geo: &Scale) {
    let mut items = vec![];
    collect(svg, &mut vec![], &mut items, settings);
    let strokes: Vec<usize> = (0..items.len()).filter(|i| items[*i].kind == Kind::Stroke).collect();
    let ends: Vec<P> = strokes.iter().flat_map(|i| [items[*i].start(), items[*i].end()]).collect();
    let mut nodes: Vec<P> = vec![];
    let joints: Vec<(usize, usize, usize)> = strokes
        .iter()
        .map(|i| {
            let near = end_reach(&items[*i], geo);
            (*i, node_of(&mut nodes, items[*i].start(), near), node_of(&mut nodes, items[*i].end(), near))
        })
        .collect();
    // a line on a closed loop, as the side of a box, is where arrows start and end, no bar
    let on_loop = |line: usize| {
        let mut root: Vec<usize> = (0..nodes.len()).collect();
        fn find(root: &mut [usize], n: usize) -> usize {
            let mut n = n;
            while root[n] != n {
                root[n] = root[root[n]];
                n = root[n];
            }
            n
        }
        let Some((_, x, y)) = joints.iter().find(|j| j.0 == line).copied() else {
            return false;
        };
        // its colored copy joins the same two ends
        for (_, a, b) in joints.iter().filter(|j| (j.1, j.2) != (x, y) && (j.1, j.2) != (y, x)) {
            let (ra, rb) = (find(&mut root, *a), find(&mut root, *b));
            root[ra] = rb;
        }
        find(&mut root, x) == find(&mut root, y)
    };
    for (k, item) in items.iter().enumerate() {
        if item.tag != "line" || item.kind != Kind::Stroke || on_loop(k) {
            continue;
        }
        let (a, b) = (item.start(), item.end());
        let len = dist(a, b);
        let mut at: Vec<f32> = ends
            .iter()
            // a stem ends short of the bar it meets, see the `+` rules in ascii_map
            .filter(|p| segment_distance(**p, a, b) <= geo.near + 0.5)
            .map(|p| (p.0 - a.0) * (b.0 - a.0) / len + (p.1 - a.1) * (b.1 - a.1) / len)
            .filter(|d| *d > 1.0 && *d < len - 1.0)
            .collect();
        if at.is_empty() {
            continue;
        }
        at.sort_by(f32::total_cmp);
        at.dedup_by(|x, y| (*x - *y).abs() < 1.0);
        let point = |d: f32| (a.0 + (b.0 - a.0) * d / len, a.1 + (b.1 - a.1) * d / len);
        let mut cuts: Vec<P> = vec![a];
        cuts.extend(at.into_iter().map(point));
        cuts.push(b);
        let (parent, index) = item.path.split_at(item.path.len() - 1);
        let Some(parent) = node_at(svg, parent) else { continue };
        let Some(original) = parent.children().get(index[0]) else { continue };
        // the attributes as text: a node of any MSG cannot be cloned
        let mut names: Vec<&str> = original
            .attributes()
            .unwrap_or_default()
            .iter()
            .map(|a| a.name)
            .filter(|n| !["x1", "y1", "x2", "y2"].contains(n))
            .collect();
        names.dedup();
        let kept: Vec<(&str, String)> = names
            .into_iter()
            .filter_map(|n| attribute(original, n).map(|v| (n, v)))
            .collect();
        let piece = |p: P, q: P| -> Node<MSG> {
            let mut attrs = vec![
                attr("x1", short(p.0)),
                attr("y1", short(p.1)),
                attr("x2", short(q.0)),
                attr("y2", short(q.1)),
            ];
            attrs.extend(kept.iter().map(|(n, v)| attr(*n, v.clone())));
            sauron::svg::line(attrs, [])
        };
        let pieces: Vec<Node<MSG>> = cuts.windows(2).map(|w| piece(w[0], w[1])).collect();
        // in a group where the line was, so they are drawn in its turn
        if let Some(children) = parent.children_mut() {
            children[index[0]] = sauron::svg::g([], pieces);
        }
    }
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

fn reveal_css() -> String {
    // markers are not dashed, so they would sit at the end of a line still being drawn;
    // a discrete property flips halfway between keyframes, hence the 99.9% step
    format!(
        "@keyframes bob-reveal {{ from {{ stroke-dasharray: 1 2; stroke-dashoffset: 1; {MARKERS_OFF} }} \
         99.9% {{ stroke-dasharray: 1 2; stroke-dashoffset: 0; {MARKERS_OFF} }} \
         to {{ stroke-dasharray: 1 2; stroke-dashoffset: 0; }} }}\n\
         @keyframes bob-fade {{ from {{ opacity: 0; }} }}\n\
         .svgbob .bob-reveal {{ animation: bob-reveal var(--d) ease-in-out var(--t) backwards; }}\n\
         .svgbob .bob-fade {{ animation: bob-fade var(--d) ease-out var(--t) backwards; }}"
    )
}

const MARKERS_OFF: &str = "marker-start: none; marker-end: none;";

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
            // closed: a short hand-drawn dash ends within `near` of where it starts too
            || (self.lines[0].len() > 2
                && dist(self.start(), self.end()) <= geo.near.min(self.longest * 0.25))
    }
}

/// what an element gets: css classes, its own declarations and a `pathLength`
struct Mark {
    class: String,
    /// declarations for the element's `style`, such as its timing
    style: String,
    /// makes the longest subpath one unit long, for a dash that reveals the line
    path_length: Option<f32>,
}

impl Mark {
    fn attributes<MSG>(&self) -> Vec<sauron::Attribute<MSG>> {
        let mut attrs = vec![attr("class", self.class.clone())];
        if !self.style.is_empty() {
            // sauron joins values of one attribute with a space, which would end a
            // declaration in an existing style without a semicolon
            attrs.push(attr("style", format!(";{}", self.style)));
        }
        if let Some(length) = self.path_length {
            attrs.push(attr("pathLength", short(length)));
        }
        attrs
    }
}

/// at most three decimals, without trailing zeros
fn short(v: f32) -> String {
    let v = format!("{v:.3}");
    let v = v.trim_end_matches('0').trim_end_matches('.');
    if v.is_empty() || v == "-" || v == "-0" {
        "0".to_string()
    } else {
        v.to_string()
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
                n.as_chunks::<2>().0.iter().map(|c| (c[0], c[1])).collect();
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
                for (i, c) in n.as_chunks::<2>().0.iter().enumerate() {
                    pos = at(pos, c[0], c[1]);
                    if i == 0 {
                        finish(&mut cur, &mut subpaths);
                        start = pos;
                    }
                    cur.push(pos);
                }
            }
            'L' | 'T' => {
                for c in n.as_chunks::<2>().0 {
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
                        .as_chunks::<2>()
                        .0
                        .iter()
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
                for c in n.as_chunks::<7>().0 {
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

/// `(delay, duration)` of every element for `reveal`
fn reveal(items: &[Item], geo: &Scale, seconds: f32) -> Vec<Option<Mark>> {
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
            let (delay, duration) = t?;
            let stroke = item.kind == Kind::Stroke;
            let path_length = if item.longest > 0.0 {
                item.length / item.longest
            } else {
                1.0
            };
            Some(Mark {
                class: if stroke { "bob-reveal" } else { "bob-fade" }
                    .to_string(),
                style: format!("--t:{};--d:{}", secs(delay), secs(duration)),
                path_length: stroke.then_some(path_length),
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

/// One arrow: the lines that lead to an arrowhead, walked back from it.
struct Route {
    /// the filled triangles at its ends
    heads: Vec<usize>,
    /// from the arrowhead to the far end of the arrow
    length: f32,
    /// a head at both ends: the arrow moves back and forth
    alternate: bool,
}

/// Where a line lies in its arrow.
#[derive(Debug, Clone, Copy)]
struct Leg {
    route: usize,
    /// distance from the arrowhead at the start of the path
    start: f32,
    /// distance from the arrowhead at the end of the path
    end: f32,
    /// a dash of a dashed line
    dashed: bool,
}

impl Leg {
    /// the path runs towards the arrowhead
    fn forward(&self) -> bool {
        self.start > self.end
    }
    fn near(&self) -> f32 {
        self.start.min(self.end)
    }
    fn far(&self) -> f32 {
        self.start.max(self.end)
    }
}

/// The item of an edge that joins two pieces of one line: the dashes of a dashed line,
/// or the two halves of a line around its label.
const BRIDGE: usize = usize::MAX;

/// the node at `p`, added if no node is near
/// How close an end of `item` has to be to another to touch it: `near`, but a short
/// hand-drawn dash would touch itself.
fn end_reach(item: &Item, geo: &Scale) -> f32 {
    geo.near.min(item.longest * 0.4)
}

fn node_of(nodes: &mut Vec<P>, p: P, near: f32) -> usize {
    match nodes.iter().position(|n| dist(*n, p) <= near) {
        Some(n) => n,
        None => {
            nodes.push(p);
            nodes.len() - 1
        }
    }
}

/// The arrows of the drawing, and for each line that belongs to one, where it lies in it.
fn arrows(items: &[Item], geo: &Scale) -> (Vec<Route>, BTreeMap<usize, Leg>) {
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
    let mut edges: Vec<(usize, usize, usize)> = vec![];
    for i in &lines {
        let near = end_reach(&items[*i], geo);
        let a = node_of(&mut nodes, items[*i].start(), near);
        let b = node_of(&mut nodes, items[*i].end(), near);
        edges.push((*i, a, b));
    }

    // arrowheads: filled triangles, and arrow markers
    let mut tips: Vec<usize> = vec![];
    let mut heads: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, item) in items.iter().enumerate() {
        if item.tag != "polygon"
            || (item.lines[0].len() != 4 && !item.has("arrowhead"))
        {
            continue;
        }
        let c = center(item);
        let size = dist(item.bbox.0, item.bbox.1);
        let found = (0..nodes.len())
            .filter(|n| dist(nodes[*n], c) <= size + geo.near)
            .min_by(|a, b| dist(nodes[*a], c).total_cmp(&dist(nodes[*b], c)));
        if let Some(n) = found {
            tips.push(n);
            heads.entry(n).or_default().push(k);
        }
    }
    for (i, a, b) in &edges {
        if items[*i].has("start_marked_arrow") {
            tips.push(*a);
        }
        if items[*i].has("end_marked_arrow") {
            tips.push(*b);
        }
    }
    tips.sort_unstable();
    tips.dedup();

    // a gap ending at an arrowhead is between two arrows, as in `A --> B --> C`
    let mut dashed: Vec<usize> = vec![];
    for (x, y, p, q, dash) in bridges(items, &lines, geo) {
        // the node each end joined, not the first one within `near`
        let a = node_of(&mut nodes, p, end_reach(&items[x], geo));
        let b = node_of(&mut nodes, q, end_reach(&items[y], geo));
        if tips.contains(&a) || tips.contains(&b) {
            continue;
        }
        if dash {
            dashed.extend([x, y]);
        }
        edges.push((BRIDGE, a, b));
    }
    let length = |e: usize| {
        let (i, a, b) = edges[e];
        if i == BRIDGE {
            dist(nodes[a], nodes[b])
        } else {
            items[i].longest
        }
    };
    let mut incident: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (e, (_, a, b)) in edges.iter().enumerate() {
        incident.entry(*a).or_default().push(e);
        if a != b {
            incident.entry(*b).or_default().push(e);
        }
    }

    // walk back from each arrowhead, along the line it ends; one that reaches another
    // arrowhead is an arrow with a head at both ends
    let mut toward: Vec<Option<usize>> = vec![None; edges.len()];
    let mut route_of: Vec<Option<usize>> = vec![None; nodes.len()];
    let mut entered: Vec<Option<P>> = vec![None; nodes.len()];
    let mut from_tip: Vec<f32> = vec![0.0; nodes.len()];
    let mut routes: Vec<Route> = vec![];
    for tip in tips.iter().copied() {
        if route_of[tip].is_some() {
            continue;
        }
        let r = routes.len();
        routes.push(Route {
            heads: heads.get(&tip).cloned().unwrap_or_default(),
            length: 0.0,
            alternate: false,
        });
        route_of[tip] = Some(r);
        let mut queue = vec![tip];
        while let Some(n) = queue.pop() {
            let around = incident.get(&n).cloned().unwrap_or_default();
            let free: Vec<usize> = around
                .iter()
                .copied()
                .filter(|e| toward[*e].is_none())
                .collect();
            let next: Vec<usize> = if n == tip || around.len() == 2 {
                free
            } else if let Some(dir) = entered[n] {
                // through a junction only straight on, unless straight on is only another
                // arrowhead: two heads at the ends of a T's bar are two arrows out of its
                // stem, not one arrow with two heads
                let cos = |e: usize| {
                    let other = other_end(&edges[e], n);
                    let v = (nodes[other].0 - nodes[n].0, nodes[other].1 - nodes[n].1);
                    let len = (v.0 * v.0 + v.1 * v.1).sqrt().max(1e-3);
                    (v.0 * dir.0 + v.1 * dir.1) / len
                };
                let straight = free.iter().copied().find(|e| cos(*e) < -0.9);
                // only the stem of a T: a line crossing the arrow has a side on either hand
                let stem = Some(free.iter().copied().filter(|e| edges[*e].0 != BRIDGE && cos(*e).abs() < 0.1).collect::<Vec<_>>())
                    .filter(|s| around.len() == 3 && s.len() == 1)
                    .map(|s| s[0]);
                match (straight, stem) {
                    (Some(s), Some(t)) if runs_to_tip(&edges, &incident, &tips, n, s) => vec![t],
                    (Some(s), _) => vec![s],
                    _ => vec![],
                }
            } else {
                vec![]
            };
            for e in next {
                toward[e] = Some(n);
                let from = other_end(&edges[e], n);
                let far = from_tip[n] + length(e);
                routes[r].length = routes[r].length.max(far);
                if tips.contains(&from) {
                    if route_of[from].is_none() {
                        route_of[from] = Some(r);
                        routes[r].alternate = true;
                        routes[r].heads.extend(
                            heads.get(&from).cloned().unwrap_or_default(),
                        );
                    }
                    continue;
                }
                if entered[from].is_none() {
                    let v = (
                        nodes[n].0 - nodes[from].0,
                        nodes[n].1 - nodes[from].1,
                    );
                    let len = (v.0 * v.0 + v.1 * v.1).sqrt().max(1e-3);
                    entered[from] = Some((v.0 / len, v.1 / len));
                    from_tip[from] = far;
                    route_of[from] = Some(r);
                    queue.push(from);
                }
            }
        }
    }

    let mut legs: BTreeMap<usize, Leg> = BTreeMap::new();
    for (e, (i, a, b)) in edges.iter().enumerate() {
        let (Some(n), true) = (toward[e], *i != BRIDGE) else {
            continue;
        };
        let Some(route) = route_of[n] else { continue };
        let near = from_tip[n];
        let far = near + items[*i].longest;
        let (start, end) = if n == *b { (far, near) } else { (near, far) };
        let _ = a;
        legs.insert(
            *i,
            Leg {
                route,
                start,
                end,
                dashed: dashed.contains(i),
            },
        );
    }
    // a colored copy moves with the line under it
    for (shadow, owners) in &shadows {
        let item = &items[*shadow];
        let v = (item.end().0 - item.start().0, item.end().1 - item.start().1);
        // a colored arrowhead lies over the shaft's end too, but is no part of the line
        // the owner it lies along, not one it only touches at an end
        let off = |o: usize| {
            let (s, e) = (items[o].start(), items[o].end());
            (dist(s, item.start()) + dist(e, item.end()))
                .min(dist(s, item.end()) + dist(e, item.start()))
        };
        if let Some((o, leg)) = owners
            .iter()
            .filter(|o| items[**o].tag == item.tag)
            .min_by(|x, y| off(**x).total_cmp(&off(**y)))
            .and_then(|o| legs.get(o).map(|l| (*o, *l)))
        {
            let owner = &items[o];
            let w = (
                owner.end().0 - owner.start().0,
                owner.end().1 - owner.start().1,
            );
            let same = v.0 * w.0 + v.1 * w.1 >= 0.0;
            let leg = if same {
                leg
            } else {
                Leg {
                    start: leg.end,
                    end: leg.start,
                    ..leg
                }
            };
            legs.insert(*shadow, leg);
        }
    }
    (routes, legs)
}

/// Whether the edge `e`, leaving node `n`, leads to an arrowhead without a junction between.
fn runs_to_tip(
    edges: &[(usize, usize, usize)],
    incident: &BTreeMap<usize, Vec<usize>>,
    tips: &[usize],
    n: usize,
    e: usize,
) -> bool {
    let (mut at, mut e) = (n, e);
    for _ in 0..edges.len() {
        let next = other_end(&edges[e], at);
        if tips.contains(&next) {
            return true;
        }
        match incident.get(&next).map(Vec::as_slice) {
            Some([a, b]) => {
                e = if *a == e { *b } else { *a };
                at = next;
            }
            _ => return false,
        }
    }
    false
}

/// The pieces of one line, as `(line, line, point, point, is a dash)`: the points to join.
///
/// `- - ->` draws every `-` as a line of its own, and a label splits the line it sits on.
/// Two straight lines continue each other when they lie on one line and between them is
/// one empty cell, when one of them is a single dash, or text.
/// A line whose every pass runs close along the chord of its first one: a straight line,
/// or one drawn by hand.
fn straight_line(item: &Item, geo: &Scale) -> bool {
    let (a, b) = (item.start(), item.end());
    let len = dist(a, b);
    len > 1e-3
        && item.lines.iter().flatten().all(|r| {
            ((r.0 - a.0) * (b.1 - a.1) - (r.1 - a.1) * (b.0 - a.0)).abs() / len
                <= geo.near
        })
}

fn bridges(
    items: &[Item],
    lines: &[usize],
    geo: &Scale,
) -> Vec<(usize, usize, P, P, bool)> {
    let straight: Vec<(usize, &Item)> = lines
        .iter()
        .map(|i| (*i, &items[*i]))
        .filter(|(_, it)| straight_line(it, geo))
        .collect();
    let texts: Vec<&Item> =
        items.iter().filter(|it| it.kind == Kind::Text).collect();
    let dir = |it: &Item| {
        let (a, b) = (it.start(), it.end());
        let len = dist(a, b).max(1e-3);
        ((b.0 - a.0) / len, (b.1 - a.1) / len)
    };
    let mut found = vec![];
    for (k, (xi, x)) in straight.iter().enumerate() {
        for (yi, y) in &straight[k + 1..] {
            let dx = dir(x);
            let (p, q) = [
                (x.start(), y.start()),
                (x.start(), y.end()),
                (x.end(), y.start()),
                (x.end(), y.end()),
            ]
            .into_iter()
            .min_by(|a, b| dist(a.0, a.1).total_cmp(&dist(b.0, b.1)))
            .expect("four pairs");
            let gap = dist(p, q);
            if gap <= end_reach(x, geo).min(end_reach(y, geo)) {
                continue;
            }
            // hand-drawn dashes wobble too much for their angles to compare, so all
            // four ends have to lie along the line through the outer two
            let other = |it: &Item, r: P| {
                if it.start() == r {
                    it.end()
                } else {
                    it.start()
                }
            };
            let (u, v) = (other(x, p), other(y, q));
            let span = dist(u, v).max(1e-3);
            let off = |r: P| {
                ((r.0 - u.0) * (v.1 - u.1) - (r.1 - u.1) * (v.0 - u.0)).abs()
                    / span
            };
            if [x.start(), x.end(), y.start(), y.end()]
                .into_iter()
                .any(|r| off(r) > geo.near)
            {
                continue;
            }
            let between = |r: P| {
                let t = ((r.0 - p.0) * (q.0 - p.0) + (r.1 - p.1) * (q.1 - p.1))
                    / (gap * gap);
                t > 0.0 && t < 1.0 && off(r) <= geo.near
            };
            // the cell a vertical gap spans is twice as high as it is wide
            // and a hand-drawn dash may overshoot its cell or stop short of it
            let slack = geo.near - geo.cell * 0.25;
            let reach = geo.cell * (1.05 + (v.1 - u.1).abs() / span) + slack;
            let dash = x.longest.min(y.longest) <= geo.cell * 1.05 + slack
                && gap <= reach;
            let labelled = (q.1 - p.1).abs() <= geo.near
                && (v.1 - u.1).abs() / span < 0.05
                && !straight.iter().any(|(zi, z)| {
                    zi != xi
                        && zi != yi
                        && (between(z.start()) || between(z.end()))
                })
                && texts.iter().any(|t| {
                    let (lo, hi) = (p.0.min(q.0), p.0.max(q.0));
                    let mid = (t.bbox.0 .1 + t.bbox.1 .1) / 2.0;
                    t.bbox.0 .0 >= lo
                        && t.bbox.1 .0 <= hi
                        && (mid - p.1).abs() <= geo.cell
                        && gap - (t.bbox.1 .0 - t.bbox.0 .0) <= geo.cell * 6.0
                });
            if dash || labelled {
                found.push((*xi, *yi, p, q, dash));
            }
        }
    }
    found
}

fn other_end(edge: &(usize, usize, usize), n: usize) -> usize {
    if edge.1 == n {
        edge.2
    } else {
        edge.1
    }
}

/// What each element does: the diagram's animation on its arrows, or `reveal` on all of
/// it, and a legend class's own `animate:` on what the class is on, which wins. An arrow
/// with one line in such a class moves as that class says; a shape in it takes the fill
/// and text inside along.
fn plan(
    items: &[Item],
    geo: &Scale,
    global: Animation,
    classes: &[(String, Animation)],
) -> (Vec<Option<Mark>>, String) {
    let own = |i: usize| {
        items[i]
            .color_classes()
            // the last entry of a class wins, as in the css
            .find_map(|c| {
                classes.iter().rev().find(|(k, _)| k == c).map(|(_, a)| *a)
            })
    };
    let mut css = Rules::default();
    let mut marks: Vec<Option<Mark>> = match global {
        Animation::Reveal { seconds } => {
            css.reveal = true;
            reveal(items, geo, seconds)
        }
        _ => (0..items.len()).map(|_| None).collect(),
    };
    let looping = !matches!(global, Animation::None | Animation::Reveal { .. });
    let (routes, legs) = arrows(items, geo);
    let mut taken = vec![false; items.len()];
    for (r, route) in routes.iter().enumerate() {
        let members: Vec<usize> = legs
            .iter()
            .filter(|(_, leg)| leg.route == r)
            .map(|(i, _)| *i)
            .chain(route.heads.iter().copied())
            .collect();
        let chosen = members.iter().find_map(|i| own(*i));
        let Some(animation) = chosen.or(looping.then_some(global)) else {
            continue;
        };
        for i in members {
            taken[i] = true;
            marks[i] = match legs.get(&i) {
                Some(leg) => {
                    arrow_mark(animation, items, i, leg, route, geo, &mut css)
                }
                None => head_mark(animation, &mut css),
            };
        }
    }
    let mut shape: Vec<Option<Animation>> = (0..items.len())
        .map(|i| if taken[i] { None } else { own(i) })
        .collect();
    // a colored stroke is drawn over a plain one, which has to go along
    let shadows = shadows(items, geo);
    for (colored, owners) in &shadows {
        if let Some(animation) = shape[*colored] {
            for owner in owners.iter().filter(|o| !taken[**o]) {
                shape[*owner] = Some(animation);
            }
        }
    }
    let mut inside = vec![false; items.len()];
    // fills, then text: a box of four lines holds nothing, its fill holds the text
    for kind in [Kind::Fill, Kind::Text] {
        let around: Vec<(usize, Animation)> = (0..items.len())
            .filter_map(|i| Some((i, shape[i]?)))
            .filter(|(i, _)| items[*i].kind != Kind::Text)
            .collect();
        for i in 0..items.len() {
            if taken[i] || shape[i].is_some() || items[i].kind != kind {
                continue;
            }
            let c = center(&items[i]);
            inside[i] = true;
            shape[i] = around
                .iter()
                .find(|(o, _)| *o != i && encloses(&items[*o], c))
                .map(|(_, a)| *a);
        }
    }
    let windows = draw_windows(items, &shape, &shadows, geo);
    for (i, animation) in shape.into_iter().enumerate() {
        if let Some(animation) = animation {
            marks[i] = shape_mark(
                animation, &items[i], inside[i], windows[i], &mut css,
            );
        }
    }
    (marks, css.render(geo))
}

/// The css the marks need: shared keyframes and rules once, a line's own `draw`
/// keyframes once for all the lines that lie alike.
#[derive(Default)]
struct Rules {
    reveal: bool,
    flow: bool,
    pulse: bool,
    /// a `draw` that runs one time
    once: bool,
    draw: bool,
    /// keyframes body to name
    frames: BTreeMap<String, String>,
}

impl Rules {
    fn draw_frames(&mut self, body: String) -> String {
        self.draw = true;
        let count = self.frames.len();
        self.frames
            .entry(body)
            .or_insert_with(|| format!("bob-draw-{count}"))
            .clone()
    }

    fn render(&self, geo: &Scale) -> String {
        let mut css = vec![];
        if self.reveal {
            css.push(reveal_css());
        }
        if self.flow {
            css.push(flow_css(geo));
        }
        if self.pulse {
            css.push(
                "@keyframes bob-pulse { 50% { opacity: 0.25; } }\n\
                 .svgbob .bob-pulse { animation: bob-pulse var(--c) cubic-bezier(0.4, 0, 0.6, 1) infinite; }"
                    .to_string(),
            );
        }
        if self.draw {
            let pct = |t: f32| format!("{}%", short(t * 100.0));
            css.push(format!(
                "@keyframes bob-head {{ 0%, {} {{ opacity: 0; }} {}, 100% {{ opacity: 1; }} }}",
                pct(DRAW_SHARE - 0.001),
                pct(DRAW_SHARE)
            ));
            css.extend(
                self.frames.iter().map(|(body, name)| {
                    format!("@keyframes {name} {{ {body} }}")
                }),
            );
            css.push(
                ".svgbob .bob-draw { animation-duration: var(--c); animation-timing-function: linear; animation-iteration-count: infinite; }"
                    .to_string(),
            );
            if self.once {
                css.push(".svgbob .bob-draw.bob-once { animation-iteration-count: 1; }".to_string());
            }
        }
        css.join("\n")
    }
}

/// the flow pattern of a solid line: a cell of dash, a little over half of gap
fn flow_pattern(geo: &Scale) -> (f32, f32) {
    (geo.cell.max(1.0), (geo.cell * 0.6).max(1.0))
}

/// the length a sliding dash moves: a dash and a gap of a dashed line
fn slide_slot(geo: &Scale) -> f32 {
    2.0 * geo.cell
}

/// `flow`: dashes march along each arrow, towards its head; an arrow with a head at both
/// ends marches three dashes out and back. The dashes of a dashed line are dashes already:
/// dashing them again only switches them on and off, so they slide along the line
/// instead, one dash and gap per cycle.
///
/// `draw`: each arrow draws itself from its far end to its head, its heads appear when it
/// is whole, it holds, and starts again. An arrow with a head at both ends starts in its
/// middle and grows towards both heads at once. A line draws while the front passes over
/// it, so it gets keyframes of its own.
///
/// `pulse`: each arrow fades out and in.
fn arrow_mark(
    animation: Animation,
    items: &[Item],
    i: usize,
    leg: &Leg,
    route: &Route,
    geo: &Scale,
    css: &mut Rules,
) -> Option<Mark> {
    let item = &items[i];
    match animation {
        Animation::Flow { seconds } => {
            css.flow = true;
            let mut class = String::from("bob-flow");
            let style = if leg.dashed {
                class.push_str(" bob-slide");
                let (a, b) = if leg.forward() {
                    (item.start(), item.end())
                } else {
                    (item.end(), item.start())
                };
                let len = dist(a, b).max(1e-3);
                let slot = slide_slot(geo);
                format!(
                    "--x:{}px;--y:{}px",
                    short((b.0 - a.0) / len * slot),
                    short((b.1 - a.1) / len * slot)
                )
            } else {
                let (dash, gap) = flow_pattern(geo);
                let (o, s) = if leg.forward() {
                    (-leg.start, 1)
                } else {
                    (leg.start + dash, -1)
                };
                format!("--o:{}px;--s:{s}", short(o.rem_euclid(dash + gap)))
            };
            if route.alternate {
                class.push_str(" bob-alternate");
            }
            Some(Mark {
                class,
                style: format!("{style};--c:{}", secs(seconds)),
                path_length: None,
            })
        }
        Animation::Draw { seconds, once } => {
            let markers = item.classes.iter().any(|c| c.contains("_marked_"));
            let name = css.draw_frames(keyframe_stops(
                &reveal_stops(leg, route),
                markers,
                item,
            ));
            Some(draw_mark(&name, seconds, once, Some(item), css))
        }
        Animation::Pulse { seconds } => Some(pulse_mark(seconds, css)),
        Animation::None | Animation::Reveal { .. } => None,
    }
}

/// An arrowhead shows once its arrow is drawn and fades with it; dashes do not flow on it.
fn head_mark(animation: Animation, css: &mut Rules) -> Option<Mark> {
    match animation {
        Animation::Draw { seconds, once } => {
            css.draw = true;
            Some(draw_mark("bob-head", seconds, once, None, css))
        }
        Animation::Pulse { seconds } => Some(pulse_mark(seconds, css)),
        _ => None,
    }
}

/// A shape in a class with an animation of its own: its outline marches, draws itself or
/// fades as an arrow does; what has no length to draw shows when the outline is whole,
/// and text tagged on its own fades in place of flowing.
fn shape_mark(
    animation: Animation,
    item: &Item,
    inside: bool,
    window: Option<Window>,
    css: &mut Rules,
) -> Option<Mark> {
    let stroke = item.kind == Kind::Stroke && item.tag != "polygon";
    match animation {
        Animation::Flow { seconds } if stroke => {
            css.flow = true;
            Some(Mark {
                class: "bob-flow".to_string(),
                style: format!("--o:0px;--s:1;--c:{}", secs(seconds)),
                path_length: None,
            })
        }
        // text tagged on its own; in a box it stays, as the fill does
        Animation::Flow { seconds } if item.kind == Kind::Text && !inside => {
            Some(pulse_mark(seconds, css))
        }
        Animation::Draw { seconds, once }
            if stroke && !matches!(window, Some(Window::Whole)) =>
        {
            let markers = item.classes.iter().any(|c| c.contains("_marked_"));
            let (from, to, reversed) = match window {
                Some(Window::Stroke { from, to, reversed }) => {
                    (from, to, reversed)
                }
                _ => (0.0, DRAW_SHARE, false),
            };
            // nothing yet, at the end the pen enters
            let empty = if reversed { 1.0 } else { 0.0 };
            let mut stops = vec![];
            if from > 0.0 {
                stops.push((0.0, empty, empty));
            }
            stops.extend([
                (from, empty, empty),
                (to, 0.0, 1.0),
                (1.0, 0.0, 1.0),
            ]);
            let name = css.draw_frames(keyframe_stops(&stops, markers, item));
            Some(draw_mark(&name, seconds, once, Some(item), css))
        }
        Animation::Draw { seconds, once } => {
            css.draw = true;
            Some(draw_mark("bob-head", seconds, once, None, css))
        }
        Animation::Pulse { seconds } => Some(pulse_mark(seconds, css)),
        _ => None,
    }
}

/// When a stroke of a shape that `draw`s itself draws.
#[derive(Debug, Clone, Copy)]
enum Window {
    /// over this share of the cycle; `reversed` from its end
    Stroke { from: f32, to: f32, reversed: bool },
    /// once the shape is whole: a plain stroke under a colored one, which would run
    /// ahead of it where one colored stroke covers several plain ones
    Whole,
}

/// The strokes that touch go one after the other, as one pen stroke, like `reveal` does,
/// done by the time an arrow is.
fn draw_windows(
    items: &[Item],
    shape: &[Option<Animation>],
    shadows: &BTreeMap<usize, Vec<usize>>,
    geo: &Scale,
) -> Vec<Option<Window>> {
    let drawn = |i: usize| {
        matches!(shape[i], Some(Animation::Draw { .. }))
            && items[i].kind == Kind::Stroke
            && items[i].tag != "polygon"
    };
    let mut windows = vec![None; items.len()];
    for (colored, owners) in shadows {
        if drawn(*colored) {
            for o in owners.iter().filter(|o| drawn(**o)) {
                windows[*o] = Some(Window::Whole);
            }
        }
    }
    let strokes: Vec<usize> = (0..items.len())
        .filter(|i| drawn(*i) && windows[*i].is_none())
        .collect();
    let mut done = vec![false; items.len()];
    for first in &strokes {
        if done[*first] {
            continue;
        }
        // the strokes that touch it, of the same animation
        let mut group = vec![*first];
        done[*first] = true;
        let mut k = 0;
        while k < group.len() {
            let at = group[k];
            for s in &strokes {
                if !done[*s]
                    && shape[*s] == shape[at]
                    && touch(&items[at], &items[*s], geo.near)
                {
                    done[*s] = true;
                    group.push(*s);
                }
            }
            k += 1;
        }
        let order = drawing_order(items, &group, geo);
        let weight = |i: usize| items[i].longest.max(geo.cell);
        let total: f32 = order.iter().map(|i| weight(*i)).sum::<f32>().max(1.0);
        let mut clock = 0.0;
        // the pen goes on from where it is: a stroke whose end is nearer draws backwards
        let mut pen: Option<P> = None;
        for i in order {
            let next = clock + weight(i) / total * DRAW_SHARE;
            let (a, b) = (items[i].start(), items[i].end());
            let reversed = pen.is_some_and(|p| dist(p, b) < dist(p, a));
            windows[i] = Some(Window::Stroke {
                from: clock,
                to: next,
                reversed,
            });
            pen = Some(if reversed { a } else { b });
            clock = next;
        }
    }
    windows
}

/// `line` draws along its path; without one the element shows at once when its name says
fn draw_mark(name: &str, seconds: f32, once: bool, line: Option<&Item>, css: &mut Rules) -> Mark {
    css.once |= once;
    Mark {
        class: if once { "bob-draw bob-once" } else { "bob-draw" }.to_string(),
        style: format!("animation-name:{name};--c:{}", secs(seconds)),
        path_length: line.map(|item| {
            if item.longest > 0.0 {
                item.length / item.longest
            } else {
                1.0
            }
        }),
    }
}

fn pulse_mark(seconds: f32, css: &mut Rules) -> Mark {
    css.pulse = true;
    Mark {
        class: "bob-pulse".to_string(),
        style: format!("--c:{}", secs(seconds)),
        path_length: None,
    }
}

fn flow_css(geo: &Scale) -> String {
    let (dash, gap) = flow_pattern(geo);
    let period = dash + gap;
    let pattern = format!("stroke-dasharray: {} {};", short(dash), short(gap));
    let march = |name: &str, periods: f32| {
        format!(
            "@keyframes {name} {{ from {{ {pattern} stroke-dashoffset: calc(var(--o) + var(--s) * {}px); }} \
             to {{ {pattern} stroke-dashoffset: var(--o); }} }}",
            short(period * periods)
        )
    };
    let slide = |name: &str, from: f32, to: f32| {
        let at = |k: f32| {
            format!("transform: translate(calc({k} * var(--x)), calc({k} * var(--y)));")
        };
        format!(
            "@keyframes {name} {{ from {{ {} }} to {{ {} }} }}",
            at(from),
            at(to)
        )
    };
    // `alternate` runs three periods out and back, as Excalidraw Animate does; a sliding
    // dash goes one slot out and back, so it stays clear of its neighbours' places
    [
        march("bob-flow", 1.0),
        march("bob-flow-alternate", 3.0),
        slide("bob-slide", 0.0, 1.0),
        slide("bob-slide-alternate", -0.5, 0.5),
        ".svgbob .bob-flow { animation: bob-flow var(--c) linear infinite; }\n\
         .svgbob .bob-flow.bob-alternate { animation: bob-flow-alternate calc(var(--c) * 3) linear infinite alternate; }\n\
         .svgbob .bob-flow.bob-slide { animation: bob-slide var(--c) linear infinite; }\n\
         .svgbob .bob-flow.bob-slide.bob-alternate { animation: bob-slide-alternate var(--c) ease-in-out infinite alternate; }"
            .to_string(),
    ]
    .join("\n")
}

/// share of a `draw` cycle the arrow takes to draw itself; the rest it holds
const DRAW_SHARE: f32 = 0.7;

/// How much of a line shows over a `draw` cycle: `(time, from, to)`, the part of its path
/// between the fractions `from` and `to`. An empty part has `from == to` at the point
/// where the line starts to show.
fn reveal_stops(leg: &Leg, route: &Route) -> Vec<(f32, f32, f32)> {
    let length = route.length.max(1e-3);
    let (near, far) = (leg.near(), leg.far());
    let span = (far - near).max(1e-3);
    // where a distance from the arrowhead lies on the path, as a fraction
    let at = |d: f32| {
        let f = ((d - near) / span).clamp(0.0, 1.0);
        if leg.forward() {
            1.0 - f
        } else {
            f
        }
    };
    // the drawing grows from `origin`, the far end or the middle, and reaches every
    // point of the arrow when the radius is `total`
    let origin = if route.alternate {
        length / 2.0
    } else {
        length
    };
    let total = if route.alternate {
        length / 2.0
    } else {
        length
    };
    let entry = if (near..=far).contains(&origin) {
        origin
    } else if (origin - far).abs() < (origin - near).abs() {
        far
    } else {
        near
    };
    let mut radii = vec![0.0, total];
    for d in [near, far] {
        radii.push((origin - d).abs());
    }
    radii.retain(|r| (0.0..=total).contains(r));
    radii.sort_by(f32::total_cmp);
    radii.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let mut stops: Vec<(f32, f32, f32)> = radii
        .into_iter()
        .map(|r| {
            let lo = (origin - r).max(near);
            let hi =
                (if route.alternate { origin + r } else { length }).min(far);
            let t = r / total * DRAW_SHARE;
            if hi - lo > 1e-4 {
                let (a, b) = (at(lo), at(hi));
                (t, a.min(b), a.max(b))
            } else {
                (t, at(entry), at(entry))
            }
        })
        .collect();
    stops.push((1.0, 0.0, 1.0));
    stops
}

/// The stops of a line's `draw` keyframes. The part `from..to` of the path shows as one
/// dash of a pattern longer than the path. Lines have round caps, so even a zero-length
/// dash shows as a dot: until its turn, a line's dash waits off the path, and it jumps to
/// the point where the line starts just before it grows. The markers show once the arrow
/// is whole; a discrete property flips halfway between two stops, so every flip gets two
/// stops close together.
fn keyframe_stops(
    stops: &[(f32, f32, f32)],
    markers: bool,
    item: &Item,
) -> String {
    const STEP: f32 = 0.001;
    let hidden = (0.0001, 1.5);
    // (time, dash, offset) as css interpolates them, linearly in between
    let mut frames: Vec<(f32, f32, f32)> = vec![];
    for (k, &(t, from, to)) in stops.iter().enumerate() {
        if to > from {
            frames.push((t, to - from, -from));
            continue;
        }
        let grows_next = stops.get(k + 1).is_some_and(|n| n.2 > n.1);
        if grows_next {
            if t >= STEP {
                frames.push((t - STEP, hidden.0, hidden.1));
            }
            frames.push((t, hidden.0, -from));
        } else {
            frames.push((t, hidden.0, hidden.1));
        }
    }
    let at = |t: f32, frames: &[(f32, f32, f32)]| {
        let k = frames.iter().rposition(|f| f.0 <= t).unwrap_or(0);
        match frames.get(k + 1) {
            Some(n) if n.0 > frames[k].0 => {
                let f = (t - frames[k].0) / (n.0 - frames[k].0);
                (
                    t,
                    frames[k].1 + (n.1 - frames[k].1) * f,
                    frames[k].2 + (n.2 - frames[k].2) * f,
                )
            }
            _ => (t, frames[k].1, frames[k].2),
        }
    };
    if markers {
        let extra = [at(DRAW_SHARE - STEP, &frames), at(DRAW_SHARE, &frames)];
        frames.extend(extra);
    }
    frames.sort_by(|a, b| a.0.total_cmp(&b.0));
    frames.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-5);
    let markers_on: String = item
        .classes
        .iter()
        .filter_map(|c| {
            let (end, name) = c.split_once("_marked_")?;
            Some(format!("marker-{end}: url(#{name});"))
        })
        .collect::<Vec<_>>()
        .join(" ");
    frames
        .into_iter()
        .map(|(t, dash, offset)| {
            let marker = match (markers, t >= DRAW_SHARE) {
                (false, _) => "",
                (true, true) => markers_on.as_str(),
                (true, false) => MARKERS_OFF,
            };
            format!(
                "{}% {{ stroke-dasharray: {} 3; stroke-dashoffset: {}; {marker} }}",
                short(t * 100.0),
                if dash < 0.001 { "0.0001".to_string() } else { short(dash) },
                short(offset)
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_runs_once_when_asked() {
        assert_eq!("draw once".parse(), Ok(Animation::Draw { seconds: 2.0, once: true }));
        assert_eq!("draw 3s once".parse(), Ok(Animation::Draw { seconds: 3.0, once: true }));
        assert_eq!("draw 3s once".parse::<Animation>().unwrap().to_string(), "draw 3s once");
        for value in ["flow once", "pulse 2s once", "reveal once", "once", "draw once 3s"] {
            assert!(value.parse::<Animation>().is_err(), "{value}");
        }
        let art = ".-.    .-.\n| |--->| |\n'-'    '-'\n";
        let once = render(art, "draw 3s once", 0.0);
        assert!(once.contains(".bob-draw.bob-once { animation-iteration-count: 1; }"), "{once}");
        let marked: Vec<&str> = once.lines().filter(|l| l.trim_start().starts_with("<") && l.contains("bob-draw")).collect();
        assert!(!marked.is_empty() && marked.iter().all(|l| l.contains("bob-once")), "{once}");
        assert!(!render(art, "draw 3s", 0.0).contains("bob-once"));
        let legend = crate::to_svg(&format!("{art}{{a}}\n\n# Legend:\na = red/animate: draw 3s once\n"));
        assert!(legend.contains("bob-once"), "{legend}");
    }

    #[test]
    fn parses_the_documented_values() {
        assert_eq!("none".parse(), Ok(Animation::None));
        assert_eq!("flow".parse(), Ok(Animation::Flow { seconds: 1.0 }));
        assert_eq!(" Draw ".parse(), Ok(Animation::Draw { seconds: 2.0, once: false }));
        assert_eq!("pulse".parse(), Ok(Animation::Pulse { seconds: 1.5 }));
        assert_eq!("reveal".parse(), Ok(Animation::Reveal { seconds: 3.0 }));
        assert_eq!("draw 4s".parse(), Ok(Animation::Draw { seconds: 4.0, once: false }));
        assert_eq!("flow 0.5".parse(), Ok(Animation::Flow { seconds: 0.5 }));
        for value in ["none", "flow 1s", "draw 4s", "pulse 2.5s", "reveal 2.5s"]
        {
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
        assert!(err("draw 100s").contains("between 0.1s and 20s"));
        assert!(err("reveal 100s").contains("between 0.5s and 30s"));
        assert!(err("none 2s").contains("unknown animation"));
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
            style: Some(if sloppiness > 0.0 {
                crate::Style::Sketch
            } else {
                crate::Style::Precise
            }),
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
        for word in [
            "@keyframes",
            "bob-draw",
            "bob-flow",
            "bob-pulse",
            "pathLength",
            "--t:",
        ] {
            assert!(!plain.contains(word), "{word}");
        }
    }

    #[test]
    fn legend_animate_applies_unless_an_option_is_given() {
        let art = "+--+   +--+\n|  |-->|  |\n+--+   +--+\n\n# Legend:\nanimate: flow\n";
        assert!(crate::to_svg(art).contains("bob-flow"));
        let none = Settings {
            animation: Some(Animation::None),
            ..Settings::default()
        };
        assert!(!crate::to_svg_with_settings(art, &none).contains("@keyframes"));
        let pulse = Settings {
            animation: Some(Animation::Pulse { seconds: 2.0 }),
            ..Settings::default()
        };
        let svg = crate::to_svg_with_settings(art, &pulse);
        assert!(svg.contains("bob-pulse") && !svg.contains("bob-flow"));
    }

    #[test]
    fn reveal_delays_follow_reading_order() {
        for sloppiness in [0.0, 1.0] {
            let svg = render(STACK, "reveal", sloppiness);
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
        let svg = render(STACK, "reveal", 0.0);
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
        for animation in ["reveal", "draw", "flow", "pulse"] {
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

    /// the lines of row `y1`, and the `--s` each one flows with
    fn row(svg: &str, y: &str) -> Vec<String> {
        svg.lines()
            .map(str::trim)
            .filter(|l| {
                l.starts_with("<line") && l.contains(&format!("y1=\"{y}\""))
            })
            .map(String::from)
            .collect()
    }

    fn x(line: &str, key: &str) -> f32 {
        line.split(&format!("{key}=\""))
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .parse()
            .unwrap()
    }

    #[test]
    fn a_two_headed_dashed_arrow_flows_back_and_forth_across_its_label() {
        let svg = render("|<- - - - -  data  - - - - ->|\n", "flow", 0.0);
        let dashes = row(&svg, "8");
        assert!(dashes.len() >= 8, "{svg}");
        for dash in &dashes {
            assert!(
                dash.contains("bob-flow bob-slide bob-alternate"),
                "{dash}"
            );
        }
        // one pattern along the whole arrow: on each side of the label the dashes run
        // the same way
        let runs = |left: bool| {
            dashes
                .iter()
                .filter(|d| (x(d, "x1") < 112.0) == left)
                .map(|d| d.contains("--x:16px"))
                .collect::<Vec<_>>()
        };
        for side in [runs(true), runs(false)] {
            assert!(side.windows(2).all(|w| w[0] == w[1]), "{side:?}");
        }
        assert!(
            svg.contains(
                "animation: bob-flow-alternate calc(var(--c) * 3) linear infinite alternate"
            ),
            "{svg}"
        );
        assert!(dashes.iter().all(|d| d.contains("--c:1s")), "{dashes:?}");
    }

    #[test]
    fn arrows_on_one_row_stay_apart() {
        let svg = render(
            "+-+     +-+     +-+\n|A|---->|B|---->|C|\n+-+     +-+     +-+\n",
            "flow",
            0.0,
        );
        let lines: Vec<String> = row(&svg, "24")
            .into_iter()
            .filter(|l| l.contains("bob-flow"))
            .collect();
        assert_eq!(lines.len(), 2, "{svg}");
        assert!(
            lines.iter().all(|l| !l.contains("bob-alternate")),
            "{lines:?}"
        );
    }

    #[test]
    fn draw_loops_each_arrow_and_shows_its_head_when_whole() {
        let svg = render(
            "+--+      +--+\n|  |----->|  |\n+--+      +--+\n",
            "draw",
            0.0,
        );
        let line = row(&svg, "24")
            .into_iter()
            .find(|l| l.contains("bob-draw"))
            .expect("draws");
        assert!(line.contains("pathLength=\"1\""), "{line}");
        assert!(line.contains("animation-name:bob-draw-0"), "{line}");
        assert!(svg.contains("@keyframes bob-draw-0 { 0% {"), "{svg}");
        assert!(
            svg.contains(
                "0% { stroke-dasharray: 0.0001 3; stroke-dashoffset: 0;"
            ),
            "{svg}"
        );
        assert!(
            svg.contains("70% { stroke-dasharray: 1 3; stroke-dashoffset: 0;"),
            "{svg}"
        );
        assert!(svg.contains("animation-name:bob-head;--c:2s\""), "{svg}");
        assert!(svg.contains("animation-iteration-count: infinite"));
        // two heads: from the middle towards both
        let both = render(
            "+--+      +--+\n|  |<---->|  |\n+--+      +--+\n",
            "draw",
            0.0,
        );
        assert!(
            both.contains(
                "{ 0% { stroke-dasharray: 0.0001 3; stroke-dashoffset: -0.5;"
            ),
            "{both}"
        );
    }

    #[test]
    fn pulse_fades_arrows_and_their_heads() {
        let svg = render(
            "+--+      +--+\n|  |----->|  |\n+--+      +--+\n",
            "pulse",
            0.0,
        );
        let pulsing: Vec<&str> = svg
            .lines()
            .filter(|l| l.contains("class=\"") && l.contains("bob-pulse"))
            .collect();
        assert_eq!(pulsing.len(), 2, "{svg}");
        assert!(pulsing
            .iter()
            .any(|l| l.trim_start().starts_with("<polygon")));
        assert!(
            pulsing.iter().all(|l| l.contains("--c:1.5s")),
            "{pulsing:?}"
        );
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
        assert!(flowing[0].contains("--s:1"), "{}", flowing[0]);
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
        assert_eq!(line.contains("--s:-1"), x1 < x2, "{line}");
    }

    #[test]
    fn hand_drawn_dashes_around_a_label_are_one_arrow() {
        for style in [crate::Style::Sketch, crate::Style::Comic] {
            let settings = Settings {
                animation: Some("flow".parse().unwrap()),
                style: Some(style),
                ..Settings::default()
            };
            let art = "+--+                +--+\n|  |<- - - data - ->|  |\n+--+                +--+\n";
            let svg = crate::to_svg_with_settings(art, &settings);
            // `<-`, three dashes and `->`, all going both ways
            assert_eq!(
                svg.matches("bob-alternate\"").count(),
                5,
                "{style:?} {svg}"
            );
        }
    }

    fn plain(art: &str) -> String {
        crate::to_svg_with_settings(art, &Settings::default())
    }

    fn element_lines<'a>(svg: &'a str, class: &str) -> Vec<&'a str> {
        svg.lines()
            .filter(|l| {
                let l = l.trim_start();
                l.starts_with('<')
                    && !l.starts_with("<style")
                    && l.contains(class)
            })
            .collect()
    }

    #[test]
    fn a_class_animation_wins_over_the_diagram_on_its_arrow() {
        let svg = plain(
            "+---+         +---+\n\
             | A |---{d}-->| B |\n\
             +---+         +---+\n\
             \n\
             +---+         +---+\n\
             | C |-------->| D |\n\
             +---+         +---+\n\
             \n\
             # Legend:\n\
             animate: flow\n\
             d = crimson/animate: pulse 2s\n",
        );
        // the tagged arrow pulses, the other one flows; the boxes stay still
        let pulsing = element_lines(&svg, "bob-pulse");
        assert!(
            !pulsing.is_empty()
                && pulsing
                    .iter()
                    .all(|l| l.contains("y1=\"24\"") || l.contains("<polygon")),
            "{svg}"
        );
        assert!(pulsing.iter().all(|l| l.contains("--c:2s")), "{pulsing:?}");
        let flowing = element_lines(&svg, "bob-flow");
        assert!(
            !flowing.is_empty()
                && flowing.iter().all(|l| l.contains("y1=\"88\"")),
            "{svg}"
        );
    }

    #[test]
    fn a_class_animation_plays_without_one_for_the_diagram() {
        let svg = plain(
            "+-----+\n\
             | API |{c}\n\
             +-----+\n\
             \n\
             # Legend:\n\
             c = royalblue/lavender/animate: draw 3s\n",
        );
        // the outline draws, its fill and the text in it show when it is whole
        assert!(
            element_lines(&svg, "animation-name:bob-draw-")
                .iter()
                .any(|l| l.contains("bob-outline")),
            "{svg}"
        );
        let shown = element_lines(&svg, "animation-name:bob-head;--c:3s");
        assert!(shown.iter().any(|l| l.contains("bob-fill")), "{svg}");
        assert!(shown.iter().any(|l| l.contains(">API<")), "{svg}");
        assert!(svg.contains("@keyframes bob-head"), "{svg}");
    }

    #[test]
    fn a_class_with_animate_none_keeps_its_arrow_still() {
        let svg = plain(
            "+---+         +---+\n\
             | A |---{s}-->| B |\n\
             +---+         +---+\n\
             \n\
             # Legend:\n\
             animate: flow\n\
             s = gray/animate: none\n",
        );
        assert!(
            !svg.contains("class=\"bob-flow") && !svg.contains(" bob-flow"),
            "{svg}"
        );
    }

    #[test]
    fn one_tagged_line_moves_its_whole_arrow() {
        let svg = plain(
            "+---+\n\
             | A |---+\n\
             +---+   |{c}\n\
             \x20       |\n\
             \x20       v\n\
             \x20     +---+\n\
             \x20     | B |\n\
             \x20     +---+\n\
             \n\
             # Legend:\n\
             c = teal/animate: pulse\n",
        );
        // the horizontal piece is untagged and pulses with the tagged vertical one
        let pulsing = element_lines(&svg, "bob-pulse");
        assert!(
            pulsing
                .iter()
                .any(|l| l.contains("y1=\"24\"") && l.contains("y2=\"24\"")),
            "{svg}"
        );
        assert!(pulsing.iter().any(|l| l.contains("<polygon")), "{svg}");
    }

    #[test]
    fn a_bad_class_animation_is_ignored_with_a_warning() {
        for (value, says) in
            [("reveal", "whole diagram"), ("spin", "unknown animation")]
        {
            let art = format!("{{c}}+--+\n|  |\n+--+\n\n# Legend:\nc = red/animate: {value}\n");
            let warnings = crate::color_warnings(&art);
            assert!(
                warnings.iter().any(|w| w.contains("legend entry `c`") && w.contains(says)),
                "{value}: {warnings:?}"
            );
            assert!(!plain(&art).contains("@keyframes"), "{value}");
        }
    }

    #[test]
    fn the_last_entry_of_a_class_wins() {
        let svg = plain(
            "+---+         +---+\n\
             | A |---{d}-->| B |\n\
             +---+         +---+\n\
             \n\
             # Legend:\n\
             d = crimson/animate: pulse\n\
             d = teal/animate: draw\n",
        );
        assert!(
            svg.contains("bob-draw") && !svg.contains("class=\"bob-pulse"),
            "{svg}"
        );
        assert!(
            !element_lines(&svg, "bob-pulse")
                .iter()
                .any(|l| l.contains("--c")),
            "{svg}"
        );
    }

    fn heads(svg: &str) -> Vec<&str> {
        svg.lines()
            .map(str::trim_start)
            .filter(|l| l.starts_with("<polygon") && l.contains("filled"))
            .collect()
    }

    #[test]
    fn an_arrow_into_a_box_reaches_its_edge() {
        let down = plain(".-----.\n| a   |\n'--+--'\n   |\n   v\n.-----.\n| b   |\n'-----'\n");
        assert!(down.contains(r#"<rect x="4" y="88""#), "{down}");
        assert_eq!(
            heads(&down),
            [
                r#"<polygon points="24,72 32,72 28,84" class="filled"></polygon>"#
            ]
        );
        let up = plain(".-----.\n| b   |\n'-----'\n   ^\n   |\n.--+--.\n| a   |\n'-----'\n");
        assert!(
            up.contains(r#"<rect x="4" y="8" width="48" height="32""#),
            "{up}"
        );
        assert_eq!(
            heads(&up),
            [
                r#"<polygon points="24,56 28,44 32,56" class="filled"></polygon>"#
            ]
        );
        // and leaves the box it starts from past the box's stroke, without redrawing its side
        for (svg, shaft, box_top) in [(&down, r#"y1="42""#, 8), (&up, r#"y2="86""#, 88)] {
            assert!(svg.contains(&format!(r#"<rect x="4" y="{box_top}" width="48" height="32""#)), "{svg}");
            let lines: Vec<&str> = svg.lines().filter(|l| l.trim_start().starts_with("<line")).collect();
            assert_eq!(lines.len(), 1, "{svg}");
            assert!(lines[0].contains(shaft), "{svg}");
        }
        let free = plain("  |\n  v\n");
        assert_eq!(
            heads(&free),
            [
                r#"<polygon points="16,20 24,20 20,32" class="filled"></polygon>"#
            ]
        );
    }

    #[test]
    fn an_arrow_crossing_a_line_keeps_both_heads() {
        // "4 user signs in, consents" has a head at each end and hops over a lifeline
        let art = include_str!("../../../site/static/examples/oauth2-code-flow.bob");
        for style in crate::Style::ALL {
            let settings = Settings { style: Some(style), ..Settings::default() };
            let svg = crate::to_svg_with_settings(art, &settings);
            let both = svg.lines().filter(|l| l.contains("bob-stroke b") && l.contains("bob-alternate"));
            assert!(both.count() > 10, "{style:?}");
        }
    }

    #[test]
    fn a_fork_flows_from_its_stem_into_both_branches() {
        let art = "\
                         .---.
                    .--->| a |
  .---.             |    '---'
  | x |---{e}-------+
  '---'             |    .---.
                    '--->| b |
                         '---'

# Legend:
e = blue
";
        let svg = render(art, "flow", 0.0);
        let lines: Vec<&str> = svg.lines().filter(|l| l.trim_start().starts_with("<line")).collect();
        // one arrow with a head at each end would run back and forth
        assert!(lines.iter().all(|l| !l.contains("bob-alternate")), "{svg}");
        // the stem, in color and under it, flows into the branches
        assert!(
            lines.iter().filter(|l| l.contains(r#"x1="52" y1="56" x2="164""#)).all(|l| l.contains("bob-flow")),
            "{svg}"
        );
        // and the static drawing keeps the bar whole
        let still = render(art, "none", 0.0);
        assert!(still.contains(r#"<line x1="164" y1="28" x2="164" y2="84""#), "{still}");
        assert!(svg.contains(r#"<line x1="164" y1="28" x2="164" y2="56""#), "{svg}");
    }

    #[test]
    fn a_colored_arrowhead_does_not_flow_with_its_shaft() {
        let svg = render(
            ".-----.\n| a   |\n'--+--'\n   |\n  {v}\n   v\n.-----.\n| b   |\n'-----'\n\n# Legend:\nv = red\n",
            "flow",
            0.0,
        );
        let heads: Vec<&str> = svg.lines().filter(|l| l.contains("<polygon") && l.contains("filled")).collect();
        assert_eq!(heads.len(), 2, "{svg}");
        assert!(heads.iter().all(|l| !l.contains("bob-flow")), "{svg}");
    }

    #[test]
    fn a_colored_arrow_does_not_color_the_edge_it_points_at() {
        let svg = plain(
            ".-----.\n| a   |\n'--+--'\n   |\n  {v}\n   v\n.-----.\n| b   |\n'-----'\n\n# Legend:\nv = red\n",
        );
        let colored = element_lines(&svg, "bob-stroke v");
        assert!(!colored.is_empty(), "{svg}");
        assert!(
            colored
                .iter()
                .all(|l| !l.contains(r#"y1="104" x2"#)
                    || l.contains(r#"x1="28""#)),
            "{svg}"
        );
        assert!(
            colored
                .iter()
                .all(|l| !l.contains("<line") || l.contains(r#"x1="28" "#)),
            "{svg}"
        );
    }

    #[test]
    fn hand_drawn_arrowheads_bow_and_still_animate() {
        let svg = render("o---->\n", "draw", 1.0);
        let head = heads(&svg);
        assert_eq!(head.len(), 1, "{svg}");
        assert!(
            head[0].contains("arrowhead") && head[0].contains("bob-head"),
            "{svg}"
        );
        let points = head[0]
            .split("points=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        assert_eq!(points.split(' ').count(), 9, "{points}");
    }
}
