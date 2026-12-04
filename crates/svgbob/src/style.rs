use std::fmt;
use std::str::FromStr;

/// Excalifont's Latin subset, as Excalidraw ships it; see fonts/Excalifont-LICENSE.txt
pub const EXCALIFONT: &[u8] =
    include_bytes!("../fonts/Excalifont-Regular.woff2");

/// How a diagram is drawn: the hand-drawn look of the strokes and the default font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// exact lines, monospace text
    #[default]
    Precise,
    /// hand-drawn like Excalidraw, with Excalifont embedded
    Sketch,
    /// looser strokes than sketch, Comic Sans
    Comic,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Precise, Style::Sketch, Style::Comic];

    pub fn name(self) -> &'static str {
        match self {
            Style::Precise => "precise",
            Style::Sketch => "sketch",
            Style::Comic => "comic",
        }
    }

    /// rough.js roughness of the strokes, as Excalidraw's sloppiness; 0 draws exact lines
    pub fn sloppiness(self) -> f32 {
        match self {
            Style::Precise => 0.0,
            Style::Sketch => 1.0,
            Style::Comic => 2.5,
        }
    }

    /// the text font when none is chosen
    pub fn font_family(self) -> &'static str {
        match self {
            Style::Precise => "Iosevka Fixed, monospace",
            Style::Sketch => "Excalifont, Virgil, cursive",
            Style::Comic => {
                "'Comic Sans MS', 'Comic Neue', 'Chalkboard SE', cursive"
            }
        }
    }

    /// the font embedded in the svg when the style's own font is used
    pub fn bundled_font(self) -> Option<&'static [u8]> {
        match self {
            Style::Sketch => Some(EXCALIFONT),
            Style::Precise | Style::Comic => None,
        }
    }
}

impl fmt::Display for Style {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Style {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        Style::ALL
            .into_iter()
            .find(|style| style.name().eq_ignore_ascii_case(s))
            .ok_or_else(|| {
                format!("unknown style {s:?}, use precise, sketch or comic")
            })
    }
}

/// A font-family goes into the svg's `<style>` as is; without `;{}<>&` it cannot leave
/// its declaration.
pub fn is_safe_font_family(family: &str) -> bool {
    !family.trim().is_empty()
        && family.len() <= 200
        && family
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " ,'\"-_.".contains(c))
}

/// Diagram-wide settings written as `key: value` lines in the `# Legend:`
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LegendSettings {
    /// `style: sketch`
    pub style: Option<Style>,
    /// `font: Virgil, cursive`
    pub font: Option<String>,
    /// `animate: draw 4s`
    pub animate: Option<crate::Animation>,
}

impl LegendSettings {
    /// The settings from `(key, value)` lines, and a warning for each line that is ignored.
    pub(crate) fn parse(lines: &[(String, String)]) -> (Self, Vec<String>) {
        let mut settings = LegendSettings::default();
        let mut warnings = vec![];
        for (key, value) in lines {
            let value = value.trim();
            match key.to_ascii_lowercase().as_str() {
                "style" => match value.parse() {
                    Ok(style) => settings.style = Some(style),
                    Err(e) => warnings.push(format!("legend setting `style`: {e}; ignored")),
                },
                "font" if is_safe_font_family(value) => settings.font = Some(value.to_string()),
                "font" => warnings.push(
                    "legend setting `font` may only have letters, digits, spaces and , ' \" - _ .; ignored"
                        .to_string(),
                ),
                "animate" => match value.parse() {
                    Ok(animation) => settings.animate = Some(animation),
                    Err(e) => warnings.push(format!("legend setting `animate`: {e}; ignored")),
                },
                _ => warnings.push(format!(
                    "legend setting `{key}` is unknown, use style, font or animate; ignored"
                )),
            }
        }
        (settings, warnings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn styles_parse_by_name() {
        for style in Style::ALL {
            assert_eq!(style.name().parse::<Style>(), Ok(style));
        }
        assert_eq!(" Sketch ".parse::<Style>(), Ok(Style::Sketch));
        assert!("1".parse::<Style>().is_err());
        assert!("sloppy"
            .parse::<Style>()
            .unwrap_err()
            .contains("precise, sketch or comic"));
        assert_eq!(Style::default(), Style::Precise);
    }

    #[test]
    fn comic_is_looser_than_sketch() {
        assert!(Style::Precise.sloppiness() == 0.0);
        assert!(Style::Comic.sloppiness() > Style::Sketch.sloppiness());
        assert_eq!(Style::Sketch.bundled_font(), Some(EXCALIFONT));
        assert_eq!(Style::Comic.bundled_font(), None);
    }

    #[test]
    fn font_families_cannot_leave_the_style_element() {
        assert!(is_safe_font_family(
            "'Comic Sans MS', \"Comic Neue\", cursive"
        ));
        for bad in [
            "x</style><script>",
            "a; } svg { display: none",
            "a&amp;",
            "",
            "  ",
        ] {
            assert!(!is_safe_font_family(bad), "{bad:?}");
        }
    }

    #[test]
    fn each_key_is_parsed() {
        let (s, warnings) = LegendSettings::parse(&lines(&[
            ("style", "comic"),
            ("font", "Virgil, cursive"),
            ("animate", "draw 4s"),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            s,
            LegendSettings {
                style: Some(Style::Comic),
                font: Some("Virgil, cursive".into()),
                animate: Some(crate::Animation::Draw { seconds: 4.0, once: false }),
            }
        );
    }

    #[test]
    fn bad_lines_warn_and_are_ignored() {
        let (s, warnings) = LegendSettings::parse(&lines(&[
            ("style", "wobbly"),
            ("font", "x</style><script>alert(1)</script>"),
            ("animate", " "),
            ("colour", "red"),
        ]));
        assert_eq!(s, LegendSettings::default());
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert!(warnings[0].contains("`style`"));
        assert!(warnings[1].contains("`font`"));
        assert!(warnings[3].contains("`colour` is unknown"));
    }
}
