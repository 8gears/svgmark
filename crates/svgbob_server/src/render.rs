use crate::config::Limits;
use serde::Deserialize;
use std::collections::BTreeMap;
use svgbob::Settings;

/// Query parameters, named like the CLI flags. Unknown ones are an error so a typo does
/// not silently render with defaults.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub sloppiness: Option<f32>,
    #[serde(alias = "stroke-width")]
    pub stroke_width: Option<f32>,
    #[serde(alias = "font-family")]
    pub font_family: Option<String>,
    #[serde(alias = "font-size")]
    pub font_size: Option<usize>,
    pub scale: Option<f32>,
    pub background: Option<String>,
    #[serde(alias = "stroke-color")]
    pub stroke_color: Option<String>,
    #[serde(alias = "fill-color")]
    pub fill_color: Option<String>,
    #[serde(alias = "embed-font")]
    pub embed_font: Option<String>,
    pub strict: Option<String>,
}

impl Options {
    pub fn strict(&self) -> bool {
        matches!(self.strict.as_deref(), Some("" | "1" | "true" | "yes"))
    }

    /// Builds the settings the CLI builds for the same flags, so the output is identical.
    pub fn settings(&self, fonts: &BTreeMap<String, Vec<u8>>) -> Result<Settings, String> {
        let mut s = Settings::default();
        if let Some(v) = &self.background {
            s.background = color("background", v)?;
        }
        if let Some(v) = &self.fill_color {
            s.fill_color = color("fill_color", v)?;
        }
        if let Some(v) = &self.stroke_color {
            s.stroke_color = color("stroke_color", v)?;
        }
        if let Some(v) = &self.font_family {
            let ok = v.len() <= 200
                && v.chars().all(|c| c.is_ascii_alphanumeric() || " ,'\"-_.".contains(c));
            if !ok {
                return Err("font_family: letters, digits, spaces and , ' \" - _ . only".into());
            }
            s.font_family = v.clone();
        }
        if let Some(v) = self.font_size {
            s.font_size = in_range("font_size", v, 1, 200)?;
        }
        if let Some(v) = self.stroke_width {
            s.stroke_width = in_range("stroke_width", v, 0.0, 20.0)?;
        }
        if let Some(v) = self.sloppiness {
            s.sloppiness = in_range("sloppiness", v, 0.0, 3.0)?;
            if v > 0.0 && self.font_family.is_none() {
                s.font_family = Settings::HAND_DRAWN_FONT_FAMILY.to_string();
            }
        }
        if let Some(v) = self.scale {
            s.scale *= in_range("scale", v, 0.1, 10.0)?;
        }
        if let Some(name) = &self.embed_font {
            let font = fonts.get(name.as_str()).ok_or_else(|| {
                let names: Vec<&str> = fonts.keys().map(String::as_str).collect();
                format!("embed_font: {name:?} is not available, use one of {names:?}")
            })?;
            s.embedded_font = Some(font.clone());
        }
        Ok(s)
    }
}

/// Values end up in the svg's css; without `;{}<>` they cannot leave their declaration.
fn color(name: &str, v: &str) -> Result<String, String> {
    let ok = !v.is_empty()
        && v.len() <= 64
        && v.chars().all(|c| c.is_ascii_alphanumeric() || "#(),.% ".contains(c));
    ok.then(|| v.to_string())
        .ok_or_else(|| format!("{name}: a css color such as #2563eb, rgb(1,2,3) or navy"))
}

fn in_range<T: PartialOrd + std::fmt::Display + Copy>(
    name: &str,
    v: T,
    lo: T,
    hi: T,
) -> Result<T, String> {
    // `!(..)` also rejects NaN
    if !(v >= lo && v <= hi) {
        return Err(format!("{name}: must be between {lo} and {hi}"));
    }
    Ok(v)
}

#[derive(Debug, Default, PartialEq)]
pub struct Size {
    pub rows: usize,
    pub cols: usize,
    pub ink: usize,
    pub tags: usize,
}

impl Size {
    /// Cheap upper bounds of the work, computed before parsing.
    pub fn of(text: &str) -> Self {
        let mut size = Size::default();
        for line in text.lines() {
            size.rows += 1;
            let chars: Vec<char> = line.chars().collect();
            size.cols = size.cols.max(chars.len());
            size.ink += chars.iter().filter(|c| !c.is_whitespace()).count();
            size.tags += count_tags(&chars);
        }
        size
    }

    pub fn check(&self, l: &Limits) -> Result<(), String> {
        let checks = [
            (self.rows, l.max_rows, "rows"),
            (self.cols, l.max_cols, "columns"),
            (self.ink, l.max_ink, "non-blank characters"),
            (self.tags, l.max_tags, "{tags}"),
        ];
        for (n, max, what) in checks {
            if n > max {
                return Err(format!("{n} {what}, the limit is {max}"));
            }
        }
        if self.tags > 0 && self.rows * self.cols > l.max_tagged_area {
            return Err(format!(
                "{} x {} cells with {{tags}}, the limit is {} cells",
                self.rows, self.cols, l.max_tagged_area
            ));
        }
        Ok(())
    }
}

/// the tags svgbob's color layer would act on: `{a}` or `{a,b}` with identifier names
fn count_tags(chars: &[char]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            if let Some(len) = chars[i + 1..].iter().position(|c| *c == '}') {
                let inner: String = chars[i + 1..i + 1 + len].iter().collect();
                let ident = |c: &str| {
                    let c = c.trim();
                    c.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
                        && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                };
                if inner.split(',').all(ident) {
                    n += 1;
                    i += len + 2;
                    continue;
                }
            }
        }
        i += 1;
    }
    n
}

pub struct Rendered {
    pub svg: String,
    pub warnings: Vec<String>,
}

/// The same steps as `svgbob::to_svg_with_settings` plus `color_warnings`, parsing once.
pub fn render(text: &str, settings: &Settings) -> Rendered {
    let cb = svgbob::CellBuffer::from(text);
    let (node, _, _): (svgbob::Node<()>, f32, f32) = cb.get_node_with_size(settings);
    let mut svg = String::new();
    node.render(&mut svg).expect("rendering to a String");
    Rendered { svg, warnings: cb.warnings().to_vec() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_real_tags() {
        assert_eq!(count_tags(&"--{a}--> {a,b} {x y} {} { fill: red; } {_1}".chars().collect::<Vec<_>>()), 3);
    }

    #[test]
    fn size_and_limits() {
        let s = Size::of("+--+ {a}\n|  |\n+--+\n");
        assert_eq!(s, Size { rows: 3, cols: 8, ink: 13, tags: 1 });
        let l = Limits { max_tagged_area: 20, ..Default::default() };
        assert!(s.check(&l).unwrap_err().contains("cells with {tags}"));
        assert!(s.check(&Limits::default()).is_ok());
    }

    #[test]
    fn settings_mirror_the_cli() {
        let o = Options { sloppiness: Some(1.0), scale: Some(2.0), ..Default::default() };
        let s = o.settings(&BTreeMap::new()).unwrap();
        assert_eq!(s.font_family, Settings::HAND_DRAWN_FONT_FAMILY);
        assert_eq!(s.scale, 16.0);
    }

    #[test]
    fn rejects_css_injection_and_bad_numbers() {
        let fonts = BTreeMap::new();
        let bad = [
            Options { background: Some("red;} svg{display:none".into()), ..Default::default() },
            Options { font_family: Some("x</style>".into()), ..Default::default() },
            Options { sloppiness: Some(f32::NAN), ..Default::default() },
            Options { scale: Some(1000.0), ..Default::default() },
            Options { embed_font: Some("/etc/passwd".into()), ..Default::default() },
        ];
        for o in bad {
            assert!(o.settings(&fonts).is_err(), "{o:?}");
        }
    }
}
