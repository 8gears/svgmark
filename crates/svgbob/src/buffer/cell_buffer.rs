use crate::buffer::fragment_buffer::sketch::{self, Sketch};
use crate::{
    css_color,
    buffer::{
        fragment_buffer::{FragmentSpan, FragmentTree},
        Fragment, StringBuffer,
    },
    fragment::{CellText, Rect},
    util::parser::{self, LegendValue},
    Animation, LegendSettings, Merge, Settings,
};
pub use cell::{Cell, CellGrid};
pub use color::ColorLayer;
pub(crate) use color::OUTLINE_ROLE;
pub use contacts::Contacts;
pub use endorse::Endorse;
use itertools::Itertools;
use sauron::{
    html,
    html::attributes::{class, id},
    html::*,
    svg::{attributes::*, *},
    Node,
};
pub use span::Span;
use std::{
    collections::BTreeMap,
    fmt,
    ops::{Deref, DerefMut},
};
use unicode_width::UnicodeWidthStr;

mod cell;
mod color;
mod contacts;
mod endorse;
mod span;

/// The simplest buffer.
/// This is maps which char belong to which cell skipping the whitespaces
#[derive(Debug, Default, Clone)]
pub struct CellBuffer {
    map: BTreeMap<Cell, char>,
    /// class, <style>
    /// assemble into
    ///
    /// ```css
    /// .class { styles }
    /// ```
    css_styles: Vec<(String, LegendValue)>,
    legend_settings: LegendSettings,
    escaped_text: Vec<(Cell, String)>,
    color_layer: ColorLayer,
}

impl Deref for CellBuffer {
    type Target = BTreeMap<Cell, char>;

    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl DerefMut for CellBuffer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.map
    }
}

impl CellBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_css_styles(&mut self, css_styles: Vec<(String, LegendValue)>) {
        self.css_styles.extend(css_styles);
    }

    pub fn color_layer(&self) -> &ColorLayer {
        &self.color_layer
    }

    /// the `key: value` settings of the `# Legend:`
    pub fn legend_settings(&self) -> &LegendSettings {
        &self.legend_settings
    }

    /// `settings` with the legend's settings filled in, as the diagram is rendered with
    /// the legend classes with an `animate:` of their own
    fn class_animations(&self) -> Vec<(String, Animation)> {
        self.css_styles
            .iter()
            .filter_map(|(class, value)| match value {
                LegendValue::Color { animate: Some(a), .. } => {
                    Some((class.clone(), class_animation(a).ok()?))
                }
                _ => None,
            })
            .collect()
    }

    pub fn resolve_settings(&self, settings: &Settings) -> Settings {
        settings.resolve(&self.legend_settings)
    }

    /// problems found while applying `{tag}`s and the legend's settings
    pub fn warnings(&self) -> &[String] {
        &self.color_layer.warnings
    }

    pub fn bounds(&self) -> Option<(Cell, Cell)> {
        // colored words are taken out of the map, but still take up room
        // so is quoted text, quotes included
        let quoted = || {
            self.escaped_text.iter().flat_map(|(cell, text)| {
                [Cell::new(cell.x - 1, cell.y), Cell::new(cell.x + text.width() as i32, cell.y)]
            })
        };
        let cells = || {
            self.keys()
                .copied()
                .chain(self.color_layer.text_cells())
                .chain(quoted())
        };
        let xlimits = cells().map(|cell| cell.x).minmax().into_option();
        let ylimits = cells().map(|cell| cell.y).minmax().into_option();
        match (xlimits, ylimits) {
            (Some((min_x, max_x)), Some((min_y, max_y))) => {
                Some((Cell::new(min_x, min_y), Cell::new(max_x, max_y)))
            }
            _ => None,
        }
    }

    /// get the svg node of this cell buffer, using the default settings for the sizes
    pub fn get_node<MSG>(&self) -> Node<MSG> {
        let (node, _w, _h) = self.get_node_with_size(&Settings::default());
        node
    }

    /// calculate the appropriate size (w,h) in pixels for the whole cell buffer to fit
    /// appropriately
    pub(crate) fn get_size(&self, settings: &Settings) -> (f32, f32) {
        let (_top_left, bottom_right) =
            self.bounds().unwrap_or((Cell::new(0, 0), Cell::new(0, 0)));
        let w = settings.scale * (bottom_right.x + 2) as f32 * Cell::width();
        let h = settings.scale * (bottom_right.y + 2) as f32 * Cell::height();
        (w, h)
    }

    /// get all nodes of this cell buffer
    pub fn get_node_with_size<MSG>(
        &self,
        settings: &Settings,
    ) -> (Node<MSG>, f32, f32) {
        let (w, h) = self.get_size(settings);
        let svg_node = self.get_node_override_size(settings, w, h);
        (svg_node, w, h)
    }

    /// get all nodes and use the size supplied
    pub fn get_node_override_size<MSG>(
        &self,
        settings: &Settings,
        w: f32,
        h: f32,
    ) -> Node<MSG> {
        let settings = &self.resolve_settings(settings);
        let legend_css = self.legend_css(settings);
        let (group_nodes, mut fragments) = self.group_nodes_and_fragments(settings);
        if Sketch::from_settings(settings).is_some() {
            fragments.retain(|span| !self.color_layer.covers(&span.fragment));
        }

        let mut svg = Self::fragments_to_node_layered(
            fragments,
            legend_css,
            settings,
            w,
            h,
            self.color_layer.under_nodes(settings),
            &self.color_layer.shape_tags(settings),
        )
        .with_children(group_nodes)
        .with_children(self.color_layer.over_nodes(settings));
        crate::animation::apply(&mut svg, settings, &self.class_animations());
        svg
    }

    /// return the fragments that are (close objects, touching grouped fragments)
    pub fn get_fragment_spans(&self) -> (Vec<FragmentSpan>, Vec<Span>) {
        let escaped_text = self.escaped_text_nodes();

        let group_adjacents = Vec::<Span>::from(self);
        let (endorsed_fragments, vec_spans): (
            Vec<Vec<FragmentSpan>>,
            Vec<Vec<Span>>,
        ) = group_adjacents
            .into_iter()
            .map(|span| span.endorse())
            .map(|endorse| (endorse.accepted, endorse.rejects))
            .unzip();

        let mut accepted: Vec<FragmentSpan> =
            endorsed_fragments.into_iter().flatten().collect();

        let rejects: Vec<Span> = vec_spans.into_iter().flatten().collect();

        accepted.extend(escaped_text);

        (accepted, rejects)
    }

    /// return fragments that are Rect, Circle,
    pub(crate) fn into_shapes_fragment(&self) -> Vec<FragmentSpan> {
        let endorse = self.endorse_to_fragment_spans();
        endorse
            .accepted
            .into_iter()
            .filter(|frag| frag.fragment.is_rect() || frag.fragment.is_circle())
            .collect()
    }

    /// returns (single_member, grouped,  rest of the fragments
    fn endorse_to_fragment_spans(
        &self,
    ) -> Endorse<FragmentSpan, Vec<FragmentSpan>> {
        // endorsed_fragments are the fragment result of successful endorsement
        //
        // vec_groups are not endorsed, but are still touching, these will be grouped together in
        // the svg node
        let group_adjacents: Vec<Span> = self.into();
        let (endorsed_fragments, vec_contacts): (
            Vec<Vec<FragmentSpan>>,
            Vec<Vec<Contacts>>,
        ) = group_adjacents
            .into_iter()
            .map(|span| (span.clone(), span.endorse()))
            .map(|(context, endorse)| {
                (
                    endorse.accepted,
                    endorse
                        .rejects
                        .into_iter()
                        .flat_map(|span| span.contacts_in(&context))
                        .collect::<Vec<Contacts>>(),
                )
            })
            .unzip();

        // partition the vec_groups into groups that is alone and the group
        // that is contacting their parts
        let (single_member, vec_groups): (Vec<Contacts>, Vec<Contacts>) =
            vec_contacts
                .into_iter()
                .flatten()
                .partition(move |contacts| contacts.0.len() == 1);

        let endorsed_fragments: Vec<FragmentSpan> = endorsed_fragments.into_iter().flatten().collect();
        // a junction cell left over beside a rect, such as the `+` an arrow leaves the rect
        // from, is parsed again with its neighbours and draws a piece of the rect's side twice
        let rects: Vec<&Rect> = endorsed_fragments
            .iter()
            .filter_map(|fs| match &fs.fragment {
                Fragment::Rect(rect) => Some(rect),
                _ => None,
            })
            .collect();
        let not_on_a_rect = |fs: &FragmentSpan| match &fs.fragment {
            Fragment::Line(line) => !rects.iter().any(|rect| rect.has_on_side(line)),
            _ => true,
        };

        let single_member_fragments: Vec<FragmentSpan> = single_member
            .into_iter()
            .flat_map(|contact| contact.as_ref().to_vec())
            .filter(not_on_a_rect)
            .collect();

        let rejects: Vec<Vec<FragmentSpan>> = vec_groups
            .into_iter()
            .map(|contact| contact.as_ref().iter().filter(|fs| not_on_a_rect(fs)).cloned().collect())
            .filter(|group: &Vec<FragmentSpan>| !group.is_empty())
            .collect();

        let accepted: Vec<FragmentSpan> = endorsed_fragments
            .iter()
            .cloned()
            .chain(single_member_fragments.into_iter())
            .collect();
        Endorse { accepted, rejects }
    }

    /// group nodes that can be group and the rest will be fragments
    /// Note: The grouped fragments is scaled here
    fn group_nodes_and_fragments<MSG>(
        &self,
        settings: &Settings,
    ) -> (Vec<Node<MSG>>, Vec<FragmentSpan>) {
        let escaped_text_nodes = self.escaped_text_nodes();
        let Endorse { accepted, rejects } = self.endorse_to_fragment_spans();

        // grouped fragments will be rendered as svg groups
        let group_nodes: Vec<Node<MSG>> = rejects
            .into_iter()
            .map(move |fragments| {
                let sketched = Sketch::from_settings(settings).is_some();
                let group_members = fragments
                    .iter()
                    .filter(|gfrag| !(sketched && self.color_layer.covers(&gfrag.fragment)))
                    .map(move |gfrag| {
                        let scaled = gfrag.scale(settings.scale);
                        let node: Node<MSG> = sketch::to_node(scaled.fragment, Sketch::from_settings(settings));
                        node
                    })
                    .collect::<Vec<Node<MSG>>>();
                g([], group_members)
            })
            .collect();

        let mut fragments: Vec<FragmentSpan> = accepted;

        fragments.extend(escaped_text_nodes);

        (group_nodes, fragments)
    }

    fn escaped_text_nodes(&self) -> Vec<FragmentSpan> {
        self.escaped_text
            .iter()
            .map(|(cell, text)| CellText::new(*cell, text.clone()).into())
            .collect()
    }

    /// construct the css from the # Legend: of the diagram
    fn legend_css(&self, settings: &Settings) -> String {
        let classes = self.css_styles.iter().map(|(class, value)| match value {
            LegendValue::Css(styles) => {
                format!(".svgbob .{}{{ {} }}", class, styles)
            }
            LegendValue::Color { stroke, fill, .. } => {
                let Ok(swatch) = css_color::swatch(stroke, fill.as_deref()) else {
                    return String::new();
                };
                let text = css_color::parse(&settings.stroke_color).unwrap_or(BLACK);
                let background = css_color::parse(&settings.background).unwrap_or(WHITE);
                let label = swatch.stroke.readable_on(background, css_color::MIN_TEXT_CONTRAST);
                format!(
                    ".svgbob .bob-stroke.{c}, .svgbob .bob-outline.{c}{{ stroke: {stroke}; }}\n\
                     .svgbob polygon.bob-stroke.{c}, .svgbob circle.bob-stroke.filled.{c}{{ fill: {stroke}; }}\n\
                     .svgbob text.{c}{{ fill: {label}; }}\n\
                     .svgbob .bob-fill.{c}{{ fill: {fill}; }}",
                    c = class,
                    stroke = swatch.stroke.to_hex(),
                    label = label.to_hex(),
                    fill = swatch.fill(text).to_hex(),
                )
            }
        });
        std::iter::once(self.color_layer.base_css(settings))
            .chain(classes)
            .collect::<Vec<String>>()
            .join("\n")
    }

    fn style<MSG>(settings: &Settings, legend_css: String) -> Node<MSG> {
        use sauron::html::units::px;

        let stroke_color = settings.stroke_color.to_owned();
        let stroke_width = settings.stroke_width.to_owned();
        let background = settings.background.to_owned();
        let fill_color = settings.fill_color.to_owned();
        let (font_face, font_family) = settings.font_face();
        let font_size = settings.font_size.to_owned();

        // we put a .svgbob class in order to avoid clashing with other svg in the document
        // since the style element in this svg also affects the other svg element in the whole
        // document
        let element_styles = sauron::jss! {
                ".svgbob line, .svgbob path, .svgbob circle, .svgbob rect, .svgbob polygon": {
                      stroke: stroke_color.clone(),
                      stroke_width: stroke_width,
                      stroke_opacity: 1,
                      fill_opacity: 1,
                      stroke_linecap: "round",
                      stroke_linejoin: "miter",
                },

                ".svgbob text": {
                    /* This fix the spacing bug in svg text*/
                    white_space: "pre",
                    fill: stroke_color,
                    font_family: font_family,
                    font_size: px(font_size),
                },

                ".svgbob rect.backdrop":{
                    stroke: "none",
                    fill: background.clone(),
                },

                ".svgbob .broken":{
                    stroke_dasharray: 8,
                },

                ".svgbob .filled":{
                    fill: fill_color,
                },

                ".svgbob .bg_filled":{
                    fill: background.clone(),
                    stroke_width: 1,
                },

                ".svgbob .nofill":{
                    fill: background,
                },

                ".svgbob .end_marked_arrow":{
                    marker_end: "url(#arrow)",
                },

                ".svgbob .start_marked_arrow":{
                    marker_start: "url(#arrow)",
                },

                ".svgbob .end_marked_diamond":{
                    marker_end: "url(#diamond)",
                },
                ".svgbob .start_marked_diamond":{
                    marker_start: "url(#diamond)",
                },

                ".svgbob .end_marked_circle":{
                    marker_end: "url(#circle)",
                },

                ".svgbob .start_marked_circle":{
                    marker_start: "url(#circle)",
                },

                ".svgbob .end_marked_open_circle":{
                    marker_end: "url(#open_circle)",
                },

                ".svgbob .start_marked_open_circle":{
                    marker_start: "url(#open_circle)",
                },

                ".svgbob .end_marked_big_open_circle":{
                    marker_end: "url(#big_open_circle)",
                },

                ".svgbob .start_marked_big_open_circle": {
                    marker_start: "url(#big_open_circle)",
                }
        };

        // Combine the css, so as not to have a <!-- separator --> comment which
        // was intended only for text node added after a previous text node.
        let css = font_face.into_iter().chain([element_styles, legend_css]).collect::<Vec<_>>().join("\n");
        html::tags::style([], [text(css)])
    }

    /// convert the fragments into svg nodes using the supplied settings, with size for the
    /// dimension
    pub fn fragments_to_node<MSG>(
        fragments: Vec<FragmentSpan>,
        legend_css: String,
        settings: &Settings,
        w: f32,
        h: f32,
    ) -> Node<MSG> {
        Self::fragments_to_node_layered(
            fragments,
            legend_css,
            settings,
            w,
            h,
            vec![],
            &[],
        )
    }

    /// `under` is drawn between the backdrop and the diagram
    fn fragments_to_node_layered<MSG>(
        fragments: Vec<FragmentSpan>,
        legend_css: String,
        settings: &Settings,
        w: f32,
        h: f32,
        under: Vec<Node<MSG>>,
        shape_tags: &[(Fragment, Vec<String>)],
    ) -> Node<MSG> {
        let fragments_scaled: Vec<FragmentSpan> = fragments
            .into_iter()
            .map(|frag| frag.scale(settings.scale))
            .collect();
        let fragment_nodes: Vec<Node<MSG>> =
            FragmentTree::fragments_to_node_tagged(fragments_scaled, shape_tags, Sketch::from_settings(settings));

        let mut children = vec![];
        if settings.include_styles {
            children.push(Self::style(settings, legend_css));
        }
        if settings.include_defs {
            children.push(Self::get_defs());
        }

        // backdrop needs to appear first before the fragment nodes
        // otherwise it will cover the other elements
        // in accordance to how z-index works
        if settings.include_backdrop {
            children.push(rect(
                [class("backdrop"), x(0), y(0), width(w), height(h)],
                [],
            ));
        }

        children.extend(under);
        children.extend(fragment_nodes);

        svg(
            [
                xmlns("http://www.w3.org/2000/svg"),
                width(w),
                height(h),
                class("svgbob"),
            ],
            children,
        )
    }

    fn get_defs<MSG>() -> Node<MSG> {
        defs(
            [],
            [
                Self::arrow_marker(),
                Self::diamond_marker(),
                Self::circle_marker(),
                Self::open_circle_marker(),
                Self::big_open_circle_marker(),
            ],
        )
    }

    fn arrow_marker<MSG>() -> Node<MSG> {
        marker(
            [
                id("arrow"),
                view_box("-2 -2 8 8"),
                ref_x(4),
                ref_y(2),
                marker_width(7),
                marker_height(7),
                orient("auto-start-reverse"),
            ],
            [polygon([points("0,0 0,4 4,2 0,0")], [])],
        )
    }

    fn diamond_marker<MSG>() -> Node<MSG> {
        marker(
            [
                id("diamond"),
                view_box("-2 -2 8 8"),
                ref_x(4),
                ref_y(2),
                marker_width(7),
                marker_height(7),
                orient("auto-start-reverse"),
            ],
            [polygon([points("0,2 2,0 4,2 2,4 0,2")], [])],
        )
    }

    fn open_circle_marker<MSG>() -> Node<MSG> {
        marker(
            [
                id("open_circle"),
                view_box("0 0 8 8"),
                ref_x(4),
                ref_y(4),
                marker_width(7),
                marker_height(7),
                orient("auto-start-reverse"),
            ],
            [circle(
                [cx(4), cy(4), r(2), html::attributes::class("bg_filled")],
                [],
            )],
        )
    }

    fn circle_marker<MSG>() -> Node<MSG> {
        marker(
            [
                id("circle"),
                view_box("0 0 8 8"),
                ref_x(4),
                ref_y(4),
                marker_width(7),
                marker_height(7),
                orient("auto-start-reverse"),
            ],
            [circle(
                [cx(4), cy(4), r(2), html::attributes::class("filled")],
                [],
            )],
        )
    }

    fn big_open_circle_marker<MSG>() -> Node<MSG> {
        marker(
            [
                id("big_open_circle"),
                view_box("0 0 8 8"),
                ref_x(4),
                ref_y(4),
                marker_width(7),
                marker_height(7),
                orient("auto-start-reverse"),
            ],
            [circle(
                [cx(4), cy(4), r(3), html::attributes::class("bg_filled")],
                [],
            )],
        )
    }

    /// returns a (Cell, escaped string), and the strings that are not part of the escape string
    fn escape_line(line: usize, raw: &str) -> (Vec<(Cell, String)>, String) {
        let mut no_escaped_text = String::new();

        let mut index = 0;
        let mut escaped_text = vec![];
        let input_chars: Vec<char> = raw.chars().collect();
        let char_locs = parser::line_parse()
            .parse(&input_chars)
            .expect("should parse");
        if char_locs.is_empty() {
            no_escaped_text = raw.to_string();
        } else {
            for (start, end) in char_locs.iter() {
                let escaped = input_chars[*start + 1..*end].iter().fold(
                    String::new(),
                    |mut acc, c| {
                        acc.push(*c);
                        acc
                    },
                );
                let escaped_unicode_width = escaped.width();
                // the text starts after the opening quote
                let cell = Cell::new(*start as i32 + 1, line as i32);
                escaped_text.push((cell, escaped));
                no_escaped_text += &input_chars[index..*start].iter().fold(
                    String::new(),
                    |mut acc, c| {
                        acc.push(*c);
                        acc
                    },
                );

                // we add 2 to account for the double quotes on end of the escaped string
                no_escaped_text += &" ".repeat(escaped_unicode_width + 2);
                index = end + 1;
            }
            // include the rest of the text
            no_escaped_text += &input_chars[index..].iter().fold(
                String::new(),
                |mut acc, c| {
                    acc.push(*c);
                    acc
                },
            );
        }
        (escaped_text, no_escaped_text)
    }
}

impl fmt::Display for CellBuffer {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "CellBuffer dump..")?;
        for (cell, ch) in self.iter() {
            writeln!(f, "{} {}", cell, ch)?;
        }
        Ok(())
    }
}

/// byte offset of the line that starts with `header`, ignoring leading blanks
fn find_section(input: &str, header: &str) -> Option<usize> {
    let mut offset = 0;
    for line in input.split_inclusive('\n') {
        let trimmed = line.trim_start_matches([' ', '\t']);
        if trimmed.starts_with(header) {
            return Some(offset + line.len() - trimmed.len());
        }
        offset += line.len();
    }
    None
}

/// The legend as the parser takes it: without blank lines and without trailing
/// `# comments`, which would otherwise end the legend and drop every entry after them.
/// A comment needs a space after its `#`, so a color such as `#059669` is kept.
fn legend_source(legend: &str) -> String {
    legend
        .lines()
        .map(|line| match line.find(" # ").or_else(|| line.find("\t# ")) {
            Some(at) => line[..at].trim_end(),
            None => line.trim_end(),
        })
        .filter(|line| !line.trim().is_empty())
        .map(|line| format!("{line}\n"))
        .collect()
}

/// The `key: value` setting lines of a legend apart from the rest, which is left to the
/// class entry parser.
fn split_settings(legend: &str) -> (Vec<(String, String)>, String) {
    let mut settings = vec![];
    let mut entries = String::new();
    for line in legend.lines() {
        match parser::parse_legend_setting(line) {
            Some(setting) => settings.push(setting),
            None => {
                entries.push_str(line);
                entries.push('\n');
            }
        }
    }
    (settings, entries)
}

const BLACK: css_color::Oklch = css_color::Oklch { l: 0.0, c: 0.0, h: 0.0 };
const WHITE: css_color::Oklch = css_color::Oklch { l: 1.0, c: 0.0, h: 0.0 };

/// Why a legend entry is refused, if it is. Raw css goes into the SVG's `<style>` as is,
/// so it must not be able to close that element or break the XML. A color shorthand must
/// parse; the SVG gets the hex computed from it, never the token.
/// The animation of a legend entry's `animate:`: `reveal` draws the whole diagram once,
/// so it is not one for a class.
fn class_animation(value: &str) -> Result<Animation, String> {
    match value.parse::<Animation>() {
        Ok(Animation::Reveal { .. }) => {
            Err("`animate: reveal` is for the whole diagram, a class takes none, flow, draw or pulse".to_string())
        }
        Ok(animation) => Ok(animation),
        Err(e) => Err(format!("animate: {e}")),
    }
}

fn legend_value_problem(value: &LegendValue) -> Option<String> {
    match value {
        LegendValue::Css(css) => css
            .contains(['<', '>', '&'])
            .then(|| "contains `<`, `>` or `&`".to_string()),
        LegendValue::Color { stroke, fill, animate } => css_color::swatch(stroke, fill.as_deref())
            .err()
            .or_else(|| animate.as_deref().and_then(|a| class_animation(a).err())),
    }
}

/// Readability warnings for the color shorthand entries, for black text on white, the
/// default; the colors are used as given.
fn legend_contrast_warnings(entries: &[(String, LegendValue)]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|(name, value)| match value {
            LegendValue::Color { stroke, fill, .. } => {
                let swatch = css_color::swatch(stroke, fill.as_deref()).ok()?;
                Some(swatch.problems(stroke, BLACK).into_iter().map(move |p| format!("legend entry `{name}`: {p}")))
            }
            LegendValue::Css(_) => None,
        })
        .flatten()
        .collect()
}

/// The input without the characters XML forbids even when escaped, which would make the
/// whole SVG unreadable. Terminal color sequences go as a whole: they take up no columns
/// on screen, so what they leave behind would push the diagram out of line.
fn strip_control_chars(input: &str) -> String {
    let mut stripped = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\u{1b}' if chars.next_if_eq(&'[').is_some() => {
                while chars.next_if(|c| matches!(c, ' '..='?')).is_some() {}
                chars.next_if(|c| matches!(c, '@'..='~'));
            }
            '\t' | '\n' | '\r' => stripped.push(ch),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            _ => stripped.push(ch),
        }
    }
    stripped
}

impl From<&str> for CellBuffer {
    fn from(input: &str) -> Self {
        let input = &strip_control_chars(input);
        let mut setting_lines = vec![];
        let legend = find_section(input, "# Legend:").and_then(|loc| {
            let (settings, entries) = split_settings(&legend_source(&input[loc..]));
            setting_lines = settings;
            parser::parse_css_legend(&entries).ok().map(|css| (loc, css))
        });
        let (legend_settings, setting_warnings) = LegendSettings::parse(&setting_lines);
        let diagram_end = legend.as_ref().map_or(input.len(), |(loc, _)| *loc);

        let (css_styles, unsafe_entries): (Vec<_>, Vec<_>) = legend
            .map(|(_, css)| css)
            .unwrap_or_default()
            .into_iter()
            .map(|(name, value)| {
                let problem = legend_value_problem(&value);
                (name, value, problem)
            })
            .partition(|(_, _, problem)| problem.is_none());
        let css_styles: Vec<(String, LegendValue)> =
            css_styles.into_iter().map(|(name, value, _)| (name, value)).collect();
        let contrast_warnings = legend_contrast_warnings(&css_styles);
        let defined: Vec<String> = css_styles.iter().map(|(name, _)| name.clone()).collect();

        let mut ops = vec![];
        let mut undefined = vec![];
        let mut buffer = CellBuffer::new();
        let sb = StringBuffer::from(&input[..diagram_end]);
        for (y, line) in sb.iter().enumerate() {
            let line_str = String::from_iter(line);
            let (escaped_text, unescaped) = Self::escape_line(y, &line_str);
            buffer.escaped_text.extend(escaped_text);
            let (untagged, tag_ops) = color::extract_tags(y, &unescaped, &defined, &mut undefined);
            ops.extend(tag_ops);
            buffer.insert_line(y, &untagged);
        }

        buffer.add_css_styles(css_styles);
        buffer.legend_settings = legend_settings;
        for name in color::keep_defined_classes(&mut ops, &defined) {
            if !undefined.contains(&name) {
                undefined.push(name);
            }
        }
        buffer.color_layer = ColorLayer::build(&mut buffer, ops);
        buffer.color_layer.warnings.extend(unsafe_entries.into_iter().map(|(name, _, problem)| {
            format!("legend entry `{name}`: {}; ignored", problem.unwrap_or_default())
        }));
        buffer.color_layer.warnings.extend(setting_warnings);
        buffer.color_layer.warnings.extend(contrast_warnings);
        // an unstyled class would draw the fill in the default black
        buffer.color_layer.warnings.extend(undefined.into_iter().map(|name| {
            format!("tag class `{name}` is not defined in the `# Legend:`; ignored")
        }));
        buffer
    }
}

impl From<StringBuffer> for CellBuffer {
    fn from(sb: StringBuffer) -> Self {
        use std::iter::FromIterator;

        let mut buffer = CellBuffer::new();
        for (y, line) in sb.iter().enumerate() {
            let line_str = String::from_iter(line);
            let (escaped_text, unescaped) = Self::escape_line(y, &line_str);
            buffer.escaped_text.extend(escaped_text);
            buffer.insert_line(y, &unescaped);
        }
        buffer
    }
}

impl CellBuffer {
    fn insert_line(&mut self, y: usize, line: &str) {
        for (x, ch) in line.chars().enumerate() {
            if ch != '\0' && !ch.is_whitespace() {
                self.insert(Cell::new(x as i32, y as i32), ch);
            }
        }
    }
}

/// Groups cell that are adjacents (cells that are next to each other, horizontally or
/// vertically)
/// Note: using .rev() since this has a high change that the last cell is adjacent with the
/// current cell tested
impl From<&CellBuffer> for Vec<Span> {
    fn from(cb: &CellBuffer) -> Vec<Span> {
        let spans: Vec<Span> =
            cb.iter().map(|(cell, ch)| Span::new(*cell, *ch)).collect();
        Span::merge_recursive(spans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_do_not_reach_the_svg() {
        let dirty = "+--+\r\n|\u{1b}[1;31mhi\u{1b}[0m|\n+--+\n\u{1}x \"q\u{2}\" \u{ffff}\u{1b}\n# Legend:\na = {fill:\u{3}red}\n";
        let clean = "+--+\r\n|hi|\n+--+\nx \"q\" \n# Legend:\na = {fill:red}\n";
        assert_eq!(crate::to_svg(dirty), crate::to_svg(clean));
        assert_eq!(strip_control_chars("a\tb\u{1b}[31"), "a\tb");
    }

    #[test]
    fn test_escape_line() {
        let raw = r#"The "qu/i/ck" brown "fox\"s" jumps over the lazy "do|g""#;
        let ex2 = r#"The           brown          jumps over the lazy       "#;
        let (escaped, unescaped) = CellBuffer::escape_line(0, raw);
        println!("escaped: {:#?}", escaped);
        println!("unescaped: {}", unescaped);
        assert_eq!(
            vec![
                (Cell::new(5, 0), "qu/i/ck".to_string()),
                (Cell::new(21, 0), r#"fox\"s"#.to_string()),
                (Cell::new(50, 0), "do|g".to_string())
            ],
            escaped
        );
        assert_eq!(ex2, unescaped);
    }

    #[test]
    fn test_escape_line2() {
        let raw = r#"The quick brown fox jumps over the "lazy" dog"#;
        let ex2 = r#"The quick brown fox jumps over the        dog"#;
        let (escaped, unescaped) = CellBuffer::escape_line(0, raw);
        println!("escaped: {:#?}", escaped);
        println!("unescaped: {}", unescaped);
        assert_eq!(vec![(Cell::new(36, 0), "lazy".to_string())], escaped);
        assert_eq!(ex2, unescaped);
    }

    #[test]
    fn test_escape_line3() {
        let raw = r#" in between "|      |" these "#;
        let ex2 = r#" in between            these "#;
        let (escaped, unescaped) = CellBuffer::escape_line(0, raw);
        println!("escaped: {:#?}", escaped);
        println!("unescaped: {}", unescaped);
        assert_eq!(vec![(Cell::new(13, 0), "|      |".to_string())], escaped);
        assert_eq!(ex2, unescaped);
    }

    #[test]
    fn test_issue38_escaped_german_umlauts() {
        let raw = r#"This is some german character "ÖÄÜ" and was escaped"#;
        let ex2 = r#"This is some german character       and was escaped"#;
        let (escaped, unescaped) = CellBuffer::escape_line(0, raw);
        println!("escaped: {:#?}", escaped);
        println!("unescaped: {}", unescaped);
        assert_eq!(vec![(Cell::new(31, 0), "ÖÄÜ".to_string())], escaped);
        assert_eq!(ex2, unescaped);
    }

    #[test]
    fn test_issue38_escape_cjk() {
        let raw = r#"This is some CJK "一" and was escaped"#;
        let ex2 = r#"This is some CJK      and was escaped"#;
        let (escaped, unescaped) = CellBuffer::escape_line(0, raw);
        println!("escaped: {:#?}", escaped);
        println!("unescaped: {}", unescaped);
        assert_eq!(vec![(Cell::new(18, 0), r#"一"#.to_string())], escaped);
        assert_eq!(ex2, unescaped);
    }

    #[test]
    fn test_simple_adjacents() {
        let art = r#"
..     ._.
''    (   )
       `-'

.--------.
|________|
    "#;
        let buffer = CellBuffer::from(art);
        let adjacents: Vec<Span> = (&buffer).into();
        for (i, span) in adjacents.iter().enumerate() {
            println!("span: {}", i);
            println!("{}\n\n", span);
        }
        assert_eq!(adjacents.len(), 3);
    }

    #[test]
    fn test_shapes_fragment() {
        let art = r#"

            +-------+
 *----->    |       |
            +-------+

This is a text

            ,-.
           (   )
            `-'

    "#;
        let buffer = CellBuffer::from(art);
        let shapes = buffer.into_shapes_fragment();
        println!("shapes: {:#?}", shapes);
        assert_eq!(2, shapes.len());
    }

    #[test]
    fn test_shapes_fragment_intersecting() {
        let art = r#"
            +-------+
            |       |
            +-------+

    "#;
        let buffer = CellBuffer::from(art);
        let shapes = buffer.into_shapes_fragment();
        println!("shapes: {:#?}", shapes);
        assert_eq!(1, shapes.len());
        assert!(shapes[0]
            .fragment
            .hit(Cell::new(15, 1).a(), Cell::new(15, 1).y()));
    }

    /// The . in .-/
    /// will create a new contacts even since it is not adjacent to /
    /// so it needs a second_pass to merge it
    #[test]
    fn test_one_big() {
        let art = r#"

       .---.
      /-o-/--
   .-/ / /->
  ( *  \/
   '-.  \
      \ /
       '
    "#;
        let buffer = CellBuffer::from(art);
        let adjacents: Vec<Span> = (&buffer).into();
        for (i, span) in adjacents.iter().enumerate() {
            println!("span: {}", i);
            println!("{}\n\n", span);
        }
        assert_eq!(adjacents.len(), 1);
    }

    #[test]
    fn test_one_bigger() {
        let art = r#"

                                       .------------>---------------.
           ┌-------------┐  .-.   .-.  |  ┌------┐  .-.   ┌-----┐   |    .-.   ┌------┐
      O____| struct_name |_( : )_( | )_◞__| name |_( : )__| tpe |___◟___( | )__| body |______O
        ◝  └-------------┘  `-'   `-'   ◜ └------┘  `-'   └-----┘  ◝     `-'   └------┘  ◜
        |                               |                    .-.   |                     |
        |                               `------------<------( , )--'                     |
        |                                                    `-'                         |
        `--------------------------------------------------------------------------------'

    "#;
        let buffer = CellBuffer::from(art);
        let adjacents: Vec<Span> = (&buffer).into();
        for (i, span) in adjacents.iter().enumerate() {
            println!("span: {}", i);
            println!("{}\n\n", span);
        }
        assert_eq!(adjacents.len(), 1);
    }
}

#[cfg(test)]
mod legend_tests {
    use super::*;

    #[test]
    fn legend_comments_and_blank_lines_do_not_end_it() {
        let input = "+--+\n|{b}|\n+--+\n\n# Legend:\na = #059669   # outline\n\nb = #2563eb/#dbeafe\n";
        let buffer = CellBuffer::from(input);
        let names: Vec<&str> = buffer.css_styles.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
    }

    #[test]
    fn tag_with_an_undefined_class_warns_and_draws_nothing() {
        let input = "  .--.\n (  {z} )\n  `--'\n\n# Legend:\na = #059669\n";
        let buffer = CellBuffer::from(input);
        assert_eq!(buffer.warnings().len(), 1, "{:?}", buffer.warnings());
        assert!(buffer.warnings()[0].contains("`z`"));
        assert!(buffer.color_layer.is_empty());
    }

    #[test]
    fn header_only_legend_is_still_a_legend() {
        for legend in ["# Legend:", "# Legend:\n", "# Legend:  # colors\n"] {
            let buffer = CellBuffer::from(format!("+--+\n|  |\n+--+\n\n{legend}").as_str());
            let (_, bottom_right) = buffer.bounds().unwrap();
            assert_eq!(bottom_right.y, 2, "{legend:?} was drawn as text");
        }
    }

    #[test]
    fn legend_values_cannot_leave_the_style_element() {
        let input = "+--+\n|{a}|\n+--+\n\n# Legend:\n\
                     a = { </style><script>x</script><style> }\n\
                     b = red</style><x\n\
                     c = rgb(1,2,3)/#dbeafe\n";
        let buffer = CellBuffer::from(input);
        let names: Vec<&str> = buffer.css_styles.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["c"]);
        assert!(buffer.warnings().iter().any(|w| w.contains("legend entry `a`")));
        assert!(buffer.warnings().iter().any(|w| w.contains("legend entry `b`")));
    }

    #[test]
    fn legend_settings_sit_between_the_class_entries() {
        let input = "+------+\n| {db} |\n+------+\n\n# Legend:\n\
                     style: sketch   # hand-drawn\n\
                     db = #2563eb/#dbeafe\n\
                     \n\
                     font: Virgil, cursive\n\
                     animate: draw 4s\n\
                     a = { fill: red; }\n";
        let buffer = CellBuffer::from(input);
        assert!(buffer.warnings().is_empty(), "{:?}", buffer.warnings());
        assert_eq!(
            buffer.legend_settings(),
            &LegendSettings {
                style: Some(crate::Style::Sketch),
                font: Some("Virgil, cursive".into()),
                animate: Some(crate::Animation::Draw { seconds: 4.0, once: false }),
            }
        );
        let names: Vec<&str> = buffer.css_styles.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["db", "a"]);
    }

    #[test]
    fn settings_only_legend_is_not_drawn() {
        let buffer = CellBuffer::from("+--+\n|  |\n+--+\n\n# Legend:\nstyle: comic\n");
        assert_eq!(buffer.bounds().unwrap().1.y, 2);
        assert_eq!(buffer.legend_settings().style, Some(crate::Style::Comic));
    }

    #[test]
    fn bad_legend_settings_warn() {
        let input = "+--+\n\n# Legend:\nstyle: wobbly\nfont: x</style><script>\ncolour: red\n";
        let buffer = CellBuffer::from(input);
        assert_eq!(buffer.legend_settings(), &LegendSettings::default());
        assert_eq!(buffer.warnings().len(), 3, "{:?}", buffer.warnings());
        let svg = crate::to_svg(input);
        assert!(!svg.contains("<script>"));
    }

    #[test]
    fn legend_settings_apply_to_the_svg_unless_set_explicitly() {
        let input = "+--+\n\n# Legend:\nstyle: sketch\n";
        let svg = |settings: &Settings| crate::to_svg_with_settings(input, settings);
        let from_legend = svg(&Settings::default());
        assert!(from_legend.contains("font-family: svgbob-embedded, Excalifont"), "{from_legend}");
        assert!(from_legend.contains("<path"), "drawn by hand");
        let precise = svg(&Settings { style: Some(crate::Style::Precise), ..Default::default() });
        assert!(precise.contains("Iosevka Fixed") && !precise.contains("@font-face"));
        let font = svg(&Settings { font_family: Some("serif".into()), ..Default::default() });
        assert!(font.contains("font-family: serif") && !font.contains("@font-face"));
    }

    #[test]
    fn color_tokens_reach_the_style_only_as_hex() {
        let input = "+--+\n|{a}|\n+--+\n\n# Legend:\n\
                     a = teal\n\
                     b = rgb(0 0 255)/blue(95%)\n\
                     c = gold\n\
                     d = expression(alert)\n\
                     e = red/url(#x)\n";
        let buffer = CellBuffer::from(input);
        let names: Vec<&str> = buffer.css_styles.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
        for name in ["d", "e"] {
            let refused = format!("legend entry `{name}`: ");
            assert!(buffer.warnings().iter().any(|w| w.starts_with(&refused) && w.ends_with("; ignored")));
        }
        let css = buffer.legend_css(&Settings::default());
        assert!(css.contains(".svgbob .bob-stroke.a, .svgbob .bob-outline.a{ stroke: #008080; }"), "{css}");
        assert!(!css.contains("fill-opacity") && !css.contains("teal") && !css.contains("rgb("), "{css}");
        let fill_of = |class: &str| {
            let rule = format!(".svgbob .bob-fill.{class}{{ fill: ");
            let at = css.find(&rule).unwrap() + rule.len();
            css[at..at + 7].to_string()
        };
        let teal_tint = css_color::parse(&fill_of("a")).unwrap();
        assert!((teal_tint.l - 0.94).abs() < 0.005 && (teal_tint.h - 194.8).abs() < 2.0, "{teal_tint:?}");
        assert_eq!(fill_of("b"), css_color::parse("blue(95%)").unwrap().to_hex());
        let gold_text = css.split(".svgbob text.c{ fill: ").nth(1).unwrap()[..7].to_string();
        let gold_text = css_color::parse(&gold_text).unwrap();
        assert!(gold_text.contrast(WHITE) >= css_color::MIN_TEXT_CONTRAST, "{css}");
    }

    #[test]
    fn unreadable_explicit_fill_warns_and_is_still_used() {
        let input = "+--+\n|{a}|\n+--+\n\n# Legend:\na = navy/midnightblue\nb = blue/blue(95%)\n";
        let buffer = CellBuffer::from(input);
        let warnings: Vec<&String> = buffer.warnings().iter().filter(|w| w.contains("contrast")).collect();
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().all(|w| w.starts_with("legend entry `a`: ")));
        assert!(buffer.legend_css(&Settings::default()).contains("fill: #191970;"));
    }

    #[test]
    fn quoted_text_sits_where_it_was_typed_and_counts_toward_the_size() {
        let buffer = CellBuffer::from("  label \"end-->\"\n");
        assert_eq!(buffer.escaped_text, vec![(Cell::new(9, 0), "end-->".to_string())]);
        let (_, bottom_right) = buffer.bounds().unwrap();
        assert_eq!(bottom_right.x, 15);
    }
}
