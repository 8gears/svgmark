use super::config::Limits;
use std::collections::BTreeMap;
use svgmark_core::Settings;

/// Diagram options, named like the CLI flags. Keys are normalised to kebab-case, so
/// `stroke_width`, `stroke-width` and the header `Kroki-Diagram-Options-Stroke-Width` are
/// the same option. Unknown options are ignored, as kroki does.
#[derive(Debug, Default, Clone)]
pub struct Options(BTreeMap<String, String>);

impl Options {
    pub fn key(name: &str) -> String {
        name.trim().to_ascii_lowercase().replace('_', "-")
    }

    /// Adds options that are not set yet, so options added first take precedence.
    pub fn add_missing<K: AsRef<str>, V: Into<String>>(
        &mut self,
        options: impl IntoIterator<Item = (K, V)>,
    ) {
        for (k, v) in options {
            self.0
                .entry(Self::key(k.as_ref()))
                .or_insert_with(|| v.into());
        }
    }

    pub fn into_pairs(self) -> impl Iterator<Item = (String, String)> {
        self.0.into_iter()
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    pub fn strict(&self) -> bool {
        matches!(self.get("strict"), Some("" | "1" | "true" | "yes"))
    }

    pub fn raster_scale(&self) -> Result<f32, String> {
        Ok(parse(self, "raster-scale", 0.1, 8.0)?.unwrap_or(1.0))
    }

    /// Builds the settings the CLI builds for the same flags, so the output is identical.
    pub fn settings(&self, fonts: &BTreeMap<String, Vec<u8>>) -> Result<Settings, String> {
        let mut s = Settings::default();
        if let Some(v) = self.get("background") {
            s.background = color("background", v)?;
        }
        if let Some(v) = self.get("fill-color") {
            s.fill_color = color("fill-color", v)?;
        }
        if let Some(v) = self.get("stroke-color") {
            s.stroke_color = color("stroke-color", v)?;
        }
        let font_family = self.get("font-family");
        if let Some(v) = font_family {
            let ok = v.len() <= 200
                && v.chars()
                    .all(|c| c.is_ascii_alphanumeric() || " ,'\"-_.".contains(c));
            if !ok {
                return Err(illegal(
                    "font-family",
                    "letters, digits, spaces and , ' \" - _ . only",
                ));
            }
            s.font_family = v.to_string();
        }
        if let Some(v) = parse(self, "font-size", 1, 200)? {
            s.font_size = v;
        }
        if let Some(v) = parse(self, "stroke-width", 0.0, 20.0)? {
            s.stroke_width = v;
        }
        if let Some(v) = parse(self, "sloppiness", 0.0, 3.0)? {
            s.sloppiness = v;
            if v > 0.0 && font_family.is_none() {
                s.font_family = Settings::HAND_DRAWN_FONT_FAMILY.to_string();
            }
        }
        if let Some(v) = parse(self, "scale", 0.1, 10.0)? {
            s.scale *= v;
        }
        if let Some(v) = self.get("animate") {
            s.animation = v.parse().map_err(|e: String| illegal("animate", &e))?;
        }
        if let Some(name) = self.get("embed-font") {
            let font = fonts.get(&name.to_ascii_lowercase()).ok_or_else(|| {
                let names: Vec<&str> = fonts.keys().map(String::as_str).collect();
                illegal(
                    "embed-font",
                    &format!("{name:?} is not available, use one of {names:?}"),
                )
            })?;
            s.embedded_font = Some(font.clone());
        }
        Ok(s)
    }
}

/// kroki's wording for a bad option value
fn illegal(name: &str, why: &str) -> String {
    format!("Illegal value for argument {name}: {why}")
}

fn parse<T>(o: &Options, name: &str, lo: T, hi: T) -> Result<Option<T>, String>
where
    T: std::str::FromStr + PartialOrd + std::fmt::Display + Copy,
    T::Err: std::fmt::Display,
{
    let Some(raw) = o.get(name) else {
        return Ok(None);
    };
    let v: T = raw
        .trim()
        .parse()
        .map_err(|e: T::Err| illegal(name, &e.to_string()))?;
    // `!(..)` also rejects NaN
    if !(v >= lo && v <= hi) {
        return Err(illegal(name, &format!("must be between {lo} and {hi}")));
    }
    Ok(Some(v))
}

/// Values end up in the svg's css; without `;{}<>` they cannot leave their declaration.
fn color(name: &str, v: &str) -> Result<String, String> {
    let ok = !v.is_empty()
        && v.len() <= 64
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || "#(),.% ".contains(c));
    ok.then(|| v.to_string())
        .ok_or_else(|| illegal(name, "a css color such as #2563eb, rgb(1,2,3) or navy"))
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
            size.cols = size.cols.max(chars.iter().map(|c| cells(*c)).sum());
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

/// Grid cells a char takes, as svgmark-core's `StringBuffer` lays it out: wide (CJK) chars
/// take two, everything else one.
fn cells(c: char) -> usize {
    use unicode_width::UnicodeWidthChar;
    c.width().unwrap_or(1).max(1)
}

/// the tags svgmark's color layer would act on: `{a}` or `{a,b}` with identifier names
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

#[cfg(test)]
mod tests {
    use super::*;

    fn options(pairs: &[(&str, &str)]) -> Options {
        let mut o = Options::default();
        o.add_missing(pairs.iter().copied());
        o
    }

    #[test]
    fn counts_only_real_tags() {
        let line: Vec<char> = "--{a}--> {a,b} {x y} {} { fill: red; } {_1}"
            .chars()
            .collect();
        assert_eq!(count_tags(&line), 3);
    }

    #[test]
    fn wide_chars_take_two_columns() {
        let s = Size::of("漢字ab\n");
        assert_eq!((s.cols, s.ink), (6, 4));
        let l = Limits {
            max_cols: 5,
            ..Default::default()
        };
        assert_eq!(s.check(&l).unwrap_err(), "6 columns, the limit is 5");
    }

    #[test]
    fn size_and_limits() {
        let s = Size::of("+--+ {a}\n|  |\n+--+\n");
        assert_eq!(
            s,
            Size {
                rows: 3,
                cols: 8,
                ink: 13,
                tags: 1
            }
        );
        let l = Limits {
            max_tagged_area: 20,
            ..Default::default()
        };
        assert!(s.check(&l).unwrap_err().contains("cells with {tags}"));
        assert!(s.check(&Limits::default()).is_ok());
    }

    #[test]
    fn settings_mirror_the_cli() {
        let s = options(&[("sloppiness", "1"), ("scale", "2")])
            .settings(&BTreeMap::new())
            .unwrap();
        assert_eq!(s.font_family, Settings::HAND_DRAWN_FONT_FAMILY);
        assert_eq!(s.scale, 16.0);
    }

    #[test]
    fn animate_parses_like_the_cli() {
        let s = options(&[("animate", "draw 4s")]).settings(&BTreeMap::new()).unwrap();
        assert_eq!(s.animation, svgmark_core::Animation::Draw { seconds: 4.0 });
    }

    #[test]
    fn keys_are_normalised_and_first_wins() {
        let mut o = options(&[("Stroke_Width", "3")]);
        o.add_missing([("stroke-width", "5"), ("nosuch", "1")]);
        assert_eq!(o.settings(&BTreeMap::new()).unwrap().stroke_width, 3.0);
    }

    #[test]
    fn rejects_css_injection_and_bad_numbers() {
        let bad = [
            ("background", "red;} svg{display:none"),
            ("font-family", "x</style>"),
            ("sloppiness", "NaN"),
            ("scale", "1000"),
            ("stroke-width", "abc"),
            ("embed-font", "/etc/passwd"),
            ("animate", "bounce"),
            ("animate", "draw 99s"),
        ];
        for (k, v) in bad {
            let err = options(&[(k, v)]).settings(&BTreeMap::new()).unwrap_err();
            assert!(
                err.starts_with(&format!("Illegal value for argument {k}: ")),
                "{err}"
            );
        }
    }
}
