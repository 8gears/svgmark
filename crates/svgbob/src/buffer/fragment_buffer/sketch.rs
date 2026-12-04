//! Hand-drawn rendering of fragments: a port of the line, ellipse and arc routines of
//! rough.js, which Excalidraw draws with.
//!
//! Every stroke is drawn twice as a quick, nearly straight curve with a slight bow, the
//! second pass close to the first. The ends of each stroke are thrown independently, so
//! the sides of a box cross and overshoot at its corners. The randomness is seeded from
//! the fragment's own coordinates, so a diagram renders the same way every time.
use crate::{
    fragment::{Arc, Circle, Line, MarkerLine, Polygon, Rect},
    Fragment, Point, Settings,
};
use sauron::{
    html::attributes::{attr, class, classes_flag},
    svg::{attributes::d, path},
    Node,
};
use std::f32::consts::{PI, TAU};

type P = (f32, f32);

/// rough.js defaults
const MAX_RANDOMNESS_OFFSET: f32 = 2.0;
const BOWING: f32 = 1.0;
const CURVE_STEP_COUNT: f32 = 9.0;
const CURVE_FITTING: f32 = 0.95;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Sketch {
    roughness: f32,
    font_size: f32,
}

impl Sketch {
    pub(crate) fn from_settings(settings: &Settings) -> Option<Self> {
        let roughness = settings.sloppiness();
        let font_size = settings.font_size as f32;
        (roughness > 0.0).then_some(Sketch { roughness, font_size })
    }

    /// the fragment drawn by hand, for a fragment that is already scaled
    pub(crate) fn node<MSG>(&self, frag: &Fragment) -> Node<MSG> {
        match frag {
            Fragment::Line(line) => self.line(line),
            Fragment::MarkerLine(ml) => self.marker_line(ml),
            Fragment::Arc(arc) => self.arc(arc),
            Fragment::Circle(circle) => self.circle(circle),
            Fragment::Rect(rect) => self.rect(rect),
            Fragment::Polygon(polygon) => self.polygon(polygon),
            // the hand-drawn styles use proportional fonts, which the grid does not fit
            Fragment::Text(text) => text.proportional_node(self.font_size),
            other => other.clone().into(),
        }
    }

    fn pen(&self, seed_points: &[P], roughness: f32) -> Pen {
        let seed = seed_points.iter().fold(0x9e37_79b9_7f4a_7c15_u64, |h, (x, y)| {
            let h = (h ^ (x.to_bits() as u64)).wrapping_mul(0x100_0000_01b3);
            (h ^ (y.to_bits() as u64)).wrapping_mul(0x100_0000_01b3)
        });
        Pen { rng: seed | 1, roughness }
    }

    /// Excalidraw tones roughness down for small shapes, which would otherwise be lost in it
    fn roughness_for(&self, width: f32, height: f32) -> f32 {
        let (max, min) = (width.max(height), width.min(height));
        if min >= 20.0 && max >= 50.0 {
            self.roughness
        } else {
            (self.roughness / if max < 10.0 { 3.0 } else { 2.0 }).min(2.5)
        }
    }

    fn line<MSG>(&self, line: &Line) -> Node<MSG> {
        let (a, b) = (pt(&line.start), pt(&line.end));
        let mut pen = self.pen(&[a, b], self.roughness);
        path(
            [
                d(pen.line(a, b, !line.is_broken)),
                attr("style", "fill:none;"),
                classes_flag([("broken", line.is_broken), ("solid", !line.is_broken)]),
            ],
            [],
        )
    }

    fn marker_line<MSG>(&self, ml: &MarkerLine) -> Node<MSG> {
        let mut attrs = vec![];
        if let Some(m) = &ml.start_marker {
            attrs.push(class(format!("start_marked_{m}")));
        }
        if let Some(m) = &ml.end_marker {
            attrs.push(class(format!("end_marked_{m}")));
        }
        let (a, b) = (pt(&ml.line.start), pt(&ml.line.end));
        let mut pen = self.pen(&[a, b], self.roughness);
        attrs.push(d(pen.line(a, b, !ml.line.is_broken)));
        attrs.push(attr("style", "fill:none;"));
        attrs.push(classes_flag([("broken", ml.line.is_broken), ("solid", !ml.line.is_broken)]));
        path(attrs, [])
    }

    fn arc<MSG>(&self, arc: &Arc) -> Node<MSG> {
        let (s, e) = (pt(&arc.start), pt(&arc.end));
        // an elliptical arc is a circular one with y scaled by `y_scale`
        let y_scale = arc.ry.map_or(1.0, |ry| ry / arc.radius);
        let (cs, ce) = ((s.0, s.1 / y_scale), (e.0, e.1 / y_scale));
        let Some((center, a0, sweep)) = arc_geometry(cs, ce, arc.radius, arc.sweep_flag, arc.major_flag)
        else {
            return arc.clone().into();
        };
        let size = 2.0 * arc.radius;
        let mut pen = self.pen(&[s, e], self.roughness_for(size, size));
        let (from, to) = if sweep >= 0.0 { (a0, a0 + sweep) } else { (a0 + sweep, a0) };
        let dv = pen.arc(center, arc.radius, from, to, y_scale);
        path([d(dv), attr("style", "fill:none;")], [])
    }

    fn circle<MSG>(&self, c: &Circle) -> Node<MSG> {
        let center = pt(&c.center);
        let size = 2.0 * c.radius;
        let mut pen = self.pen(&[center, (c.radius, 0.0)], self.roughness_for(size, size));
        if c.is_filled || c.radius < 3.0 {
            // dots and markers stay round, only slightly displaced
            let jitter = pen.offset(0.5);
            let moved = Point::new(center.0 + jitter, center.1 + pen.offset(0.5));
            return Circle { center: moved, ..c.clone() }.into();
        }
        path(
            [d(pen.ellipse(center, c.radius)), classes_flag([("filled", false), ("nofill", true)])],
            [],
        )
    }

    fn rect<MSG>(&self, r: &Rect) -> Node<MSG> {
        let (x0, y0) = (r.start.x.min(r.end.x), r.start.y.min(r.end.y));
        let (x1, y1) = (r.start.x.max(r.end.x), r.start.y.max(r.end.y));
        let mut pen = self.pen(&[(x0, y0), (x1, y1)], self.roughness_for(x1 - x0, y1 - y0));
        let radius = r.radius.unwrap_or(0.0).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        let double = !r.is_broken;
        // the fill under the strokes: the outline with its corners moved a little
        let wobble = |pen: &mut Pen, p: P| (p.0 + pen.offset(1.0), p.1 + pen.offset(1.0));
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        let moved: Vec<P> = corners.iter().map(|c| wobble(&mut pen, *c)).collect();
        let fill = format!(
            "M{} L{} L{} L{} Z",
            fmt(moved[0]),
            fmt(moved[1]),
            fmt(moved[2]),
            fmt(moved[3])
        );
        let mut strokes = vec![
            pen.line((x0 + radius, y0), (x1 - radius, y0), double),
            pen.line((x1, y0 + radius), (x1, y1 - radius), double),
            pen.line((x1 - radius, y1), (x0 + radius, y1), double),
            pen.line((x0, y1 - radius), (x0, y0 + radius), double),
        ];
        if radius > 0.5 {
            let centers = [
                (x1 - radius, y0 + radius, -PI / 2.0),
                (x1 - radius, y1 - radius, 0.0),
                (x0 + radius, y1 - radius, PI / 2.0),
                (x0 + radius, y0 + radius, PI),
            ];
            for (cx, cy, from) in centers {
                strokes.push(pen.arc((cx, cy), radius, from, from + PI / 2.0, 1.0));
            }
        }
        // the fill must not be stroked and the strokes, which cross at the corners, must
        // not be filled, so they are two paths; `merge_attributes` passes the classes on
        let flags = classes_flag([
            ("broken", r.is_broken),
            ("solid", !r.is_broken),
            ("filled", r.is_filled),
            ("nofill", !r.is_filled),
        ]);
        sauron::svg::g(
            [],
            [
                path([d(fill), flags.clone(), attr("style", "stroke:none;")], []),
                path([d(strokes.join(" ")), flags, attr("style", "fill:none;")], []),
            ],
        )
    }

    fn polygon<MSG>(&self, pl: &Polygon) -> Node<MSG> {
        let corners: Vec<P> = pl.points.iter().map(pt).collect();
        let mut pen = self.pen(&corners, self.roughness);
        let is_head = corners.len() == 3 && pl.tags.iter().any(|t| t.direction().is_some());
        // the tip stays put: it is placed to end flush with what the arrow points at
        let tip = is_head.then(|| {
            (0..3).min_by(|&i, &k| {
                let side = |v: usize| dist(corners[(v + 1) % 3], corners[(v + 2) % 3]);
                side(i).total_cmp(&side(k))
            })
        });
        let moved: Vec<P> = corners
            .iter()
            .enumerate()
            .map(|(i, (x, y))| {
                let (dx, dy) = (pen.offset(0.4), pen.offset(0.4));
                if tip == Some(Some(i)) { (*x, *y) } else { (x + dx, y + dy) }
            })
            .collect();
        if !is_head {
            let points = moved.iter().map(|(x, y)| Point::new(*x, *y)).collect();
            return Polygon { points, ..pl.clone() }.into();
        }
        // an arrowhead drawn by hand: each side bows a little and wobbles
        let mut points = vec![];
        for (k, a) in moved.iter().enumerate() {
            let b = moved[(k + 1) % moved.len()];
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let length = dist(*a, b).max(f32::EPSILON);
            let (nx, ny) = (-dy / length, dx / length);
            let bow = pen.offset(0.35) * length / 10.0;
            points.push(Point::new(a.0, a.1));
            for t in [0.33, 0.67] {
                let lift = bow * 4.0 * t * (1.0 - t) + pen.offset(0.15);
                points.push(Point::new(a.0 + dx * t + nx * lift, a.1 + dy * t + ny * lift));
            }
        }
        let node: Node<MSG> = Polygon { points, ..pl.clone() }.into();
        // the bows can narrow the tip below the default miter limit of 4, which would bevel it
        // off and leave a gap before the edge it points at
        merge_attributes(node, vec![class("arrowhead"), attr("stroke-miterlimit", 10)])
    }
}

/// a seeded hand: rough.js's drawing routines over a small deterministic random source
struct Pen {
    rng: u64,
    roughness: f32,
}

impl Pen {
    /// in `0.0..1.0`, xorshift
    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// rough.js `_offsetOpt`: uniform in `-x..x`, scaled by roughness
    fn offset(&mut self, x: f32) -> f32 {
        self.offset_gain(x, 1.0)
    }

    /// rough.js `_offset`: uniform in `min..max`, scaled by roughness
    fn between(&mut self, min: f32, max: f32) -> f32 {
        self.roughness * (self.random() * (max - min) + min)
    }

    fn offset_gain(&mut self, x: f32, gain: f32) -> f32 {
        self.roughness * gain * (self.random() * 2.0 * x - x)
    }

    /// rough.js `_doubleLine`, or a single stroke
    fn line(&mut self, a: P, b: P, double: bool) -> String {
        let first = self.single_line(a, b, false);
        if double {
            format!("{first} {}", self.single_line(a, b, true))
        } else {
            first
        }
    }

    /// rough.js `_line`: a bowed cubic from near `a` to near `b`; the `overlay` pass, drawn
    /// over the first, strays half as far
    fn single_line(&mut self, a: P, b: P, overlay: bool) -> String {
        let length = dist(a, b);
        let gain = if length < 200.0 {
            1.0
        } else if length > 500.0 {
            0.4
        } else {
            -0.001_666_8 * length + 1.233_334
        };
        let mut offset = MAX_RANDOMNESS_OFFSET;
        if offset * offset * 100.0 > length * length {
            offset = length / 10.0;
        }
        let half = offset / 2.0;
        let diverge = 0.2 + self.random() * 0.2;
        let mid_x = self.offset_gain(BOWING * MAX_RANDOMNESS_OFFSET * (b.1 - a.1) / 200.0, gain);
        let mid_y = self.offset_gain(BOWING * MAX_RANDOMNESS_OFFSET * (a.0 - b.0) / 200.0, gain);
        let spread = if overlay { half } else { offset };
        let mut r = |pen: &mut Pen| pen.offset_gain(spread, gain);
        let start = (a.0 + r(self), a.1 + r(self));
        let c1 = (
            mid_x + a.0 + (b.0 - a.0) * diverge + r(self),
            mid_y + a.1 + (b.1 - a.1) * diverge + r(self),
        );
        let c2 = (
            mid_x + a.0 + 2.0 * (b.0 - a.0) * diverge + r(self),
            mid_y + a.1 + 2.0 * (b.1 - a.1) * diverge + r(self),
        );
        let end = (b.0 + r(self), b.1 + r(self));
        format!("M{} C{} {} {}", fmt(start), fmt(c1), fmt(c2), fmt(end))
    }

    fn steps(&self, radius: f32) -> (f32, f32) {
        let psq = (TAU * radius).sqrt();
        let count = CURVE_STEP_COUNT.max(CURVE_STEP_COUNT / 200f32.sqrt() * psq).ceil();
        (count, TAU / count)
    }

    /// rough.js `ellipse`, for a circle: two closed passes that overlap where they meet
    fn ellipse(&mut self, center: P, radius: f32) -> String {
        let (_, increment) = self.steps(radius);
        let fit = 1.0 - CURVE_FITTING;
        let r = radius + self.offset(radius * fit);
        // rough.js: increment * _offset(0.1, _offset(0.4, 1))
        let reach = self.between(0.4, 1.0);
        let overlap = increment * self.between(0.1, reach);
        let first = self.ellipse_points(increment, center, r, 1.0, overlap);
        let second = self.ellipse_points(increment, center, r, 1.5, 0.0);
        format!("{} {}", curve(&first), curve(&second))
    }

    /// rough.js `_computeEllipsePoints`
    fn ellipse_points(&mut self, increment: f32, c: P, r: f32, spread: f32, overlap: f32) -> Vec<P> {
        let rad_offset = self.offset(0.5) - PI / 2.0;
        let mut points = vec![self.around(c, 0.9 * r, rad_offset - increment, spread)];
        let mut angle = rad_offset;
        while angle < TAU + rad_offset - 0.01 {
            points.push(self.around(c, r, angle, spread));
            angle += increment;
        }
        points.push(self.around(c, r, rad_offset + TAU + overlap * 0.5, spread));
        points.push(self.around(c, 0.98 * r, rad_offset + overlap, spread));
        points.push(self.around(c, 0.9 * r, rad_offset + overlap * 0.5, spread));
        points
    }

    fn around(&mut self, c: P, r: f32, angle: f32, spread: f32) -> P {
        (
            self.offset(spread) + c.0 + r * angle.cos(),
            self.offset(spread) + c.1 + r * angle.sin(),
        )
    }

    /// rough.js `arc`, unclosed: two passes from angle `from` to `to`
    fn arc(&mut self, c: P, radius: f32, from: f32, to: f32, y_scale: f32) -> String {
        let (_, increment) = self.steps(radius);
        let fit = 1.0 - CURVE_FITTING;
        let r = radius + self.offset(radius * fit);
        let scale_y = |points: Vec<P>| points.into_iter().map(|(x, y)| (x, y * y_scale)).collect::<Vec<_>>();
        let first = scale_y(self.arc_points(increment, c, r, from, to, 1.0));
        let second = scale_y(self.arc_points(increment, c, r, from, to, 1.5));
        format!("{} {}", curve(&first), curve(&second))
    }

    /// rough.js `_arc`
    fn arc_points(&mut self, increment: f32, c: P, r: f32, from: f32, to: f32, spread: f32) -> Vec<P> {
        let increment = increment.min((to - from) / 2.0).max(0.05);
        let rad_offset = from + self.offset(0.1);
        let mut points = vec![self.around(c, 0.9 * r, rad_offset - increment, spread)];
        let mut angle = rad_offset;
        while angle <= to {
            points.push(self.around(c, r, angle, spread));
            angle += increment;
        }
        let end = (c.0 + r * to.cos(), c.1 + r * to.sin());
        points.push(end);
        points.push(end);
        points
    }
}

/// rough.js `_curve`: a Catmull-Rom spline through the points, from the second point on,
/// the first only steering how it starts
fn curve(points: &[P]) -> String {
    if points.len() < 4 {
        let start = points.first().copied().unwrap_or((0.0, 0.0));
        let end = points.last().copied().unwrap_or(start);
        return format!("M{} L{}", fmt(start), fmt(end));
    }
    let mut out = format!("M{}", fmt(points[1]));
    let mut i = 1;
    while i + 2 < points.len() {
        let (p0, p1, p2, p3) = (points[i - 1], points[i], points[i + 1], points[i + 2]);
        let b1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let b2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        out.push_str(&format!(" C{} {} {}", fmt(b1), fmt(b2), fmt(p2)));
        i += 1;
    }
    out
}

/// Adds attributes to a node made by `to_node`. A hand-drawn rect is a group of a fill
/// and a stroke path, and the classes and styles meant for it go on both, since the
/// stylesheet colors paths directly and nothing would reach them through the group.
pub(crate) fn merge_attributes<MSG>(
    mut node: Node<MSG>,
    attrs: Vec<sauron::Attribute<MSG>>,
) -> Node<MSG> {
    if node.tag() == Some(&"g") {
        if let Some(children) = node.children_mut() {
            for child in children.iter_mut() {
                *child = child.clone().merge_attributes(attrs.clone());
            }
        }
        node
    } else {
        node.merge_attributes(attrs)
    }
}

/// the svg node of a scaled fragment, hand-drawn when a sketch is asked for
pub(crate) fn to_node<MSG>(frag: Fragment, sketch: Option<Sketch>) -> Node<MSG> {
    match sketch {
        Some(sketch) => sketch.node(&frag),
        None => frag.into(),
    }
}

/// center, start angle and signed sweep of an svg arc, `None` if it is degenerate
fn arc_geometry(s: P, e: P, radius: f32, sweep_flag: bool, major: bool) -> Option<(P, f32, f32)> {
    let half = dist(s, e) / 2.0;
    if half < f32::EPSILON || radius < f32::EPSILON {
        return None;
    }
    let h = (radius * radius - half * half).max(0.0).sqrt();
    let mid = ((s.0 + e.0) / 2.0, (s.1 + e.1) / 2.0);
    let normal = ((s.1 - e.1) / (2.0 * half), (e.0 - s.0) / (2.0 * half));
    [1.0, -1.0].into_iter().find_map(|side| {
        let c = (mid.0 + normal.0 * h * side, mid.1 + normal.1 * h * side);
        let a0 = (s.1 - c.1).atan2(s.0 - c.0);
        let a1 = (e.1 - c.1).atan2(e.0 - c.0);
        // svg y points down, so a positive sweep (`sweep_flag`) turns clockwise on screen
        let mut sweep = a1 - a0;
        if sweep_flag {
            while sweep <= 0.0 {
                sweep += TAU;
            }
        } else {
            while sweep >= 0.0 {
                sweep -= TAU;
            }
        }
        (major == (sweep.abs() > PI + 1e-3)).then_some((c, a0, sweep))
    })
}

fn pt(p: &Point) -> P {
    (p.x, p.y)
}

fn dist(a: P, b: P) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn fmt(p: P) -> String {
    format!("{:.2},{:.2}", p.0, p.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_geometry_matches_the_end_points() {
        let (c, a0, sweep) = arc_geometry((0.0, 0.0), (10.0, 0.0), 5.0, true, false).unwrap();
        let end = (c.0 + 5.0 * (a0 + sweep).cos(), c.1 + 5.0 * (a0 + sweep).sin());
        assert!(dist(end, (10.0, 0.0)) < 1e-3, "{end:?}");
        assert!(sweep > 0.0 && sweep.abs() <= PI + 1e-3);
    }

    #[test]
    fn strokes_stay_near_their_line() {
        let mut pen = Sketch { roughness: 2.0, font_size: 14.0 }.pen(&[(0.0, 0.0)], 2.0);
        for _ in 0..50 {
            let d = pen.single_line((0.0, 0.0), (100.0, 0.0), false);
            let ys = d
                .split(|c: char| c == ' ' || c == 'M' || c == 'C')
                .filter_map(|p| p.split_once(','))
                .map(|(_, y)| y.parse::<f32>().unwrap());
            assert!(ys.into_iter().all(|y| y.abs() <= 6.0), "{d}");
        }
    }

    #[test]
    fn same_input_same_drawing() {
        let sketch = Sketch { roughness: 1.0, font_size: 14.0 };
        let line = crate::fragment::line(Point::new(0.0, 0.0), Point::new(40.0, 0.0));
        let a: Node<()> = sketch.node(&line);
        let b: Node<()> = sketch.node(&line);
        assert_eq!(a, b);
    }
}
