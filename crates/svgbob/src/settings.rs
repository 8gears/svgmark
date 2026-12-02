use crate::{Animation, LegendSettings, Style};

#[derive(Debug, Clone)]
pub struct Settings {
    /// font-size of the text
    pub font_size: usize,
    /// the font used for the text; `None` takes the legend's `font:`, then the style's font
    pub font_family: Option<String>,
    /// the color fill used in filled solid shape
    pub fill_color: String,
    /// the backdrop background color
    pub background: String,
    /// the stroke color of lines, and shapes
    pub stroke_color: String,
    /// the width of the stroke
    pub stroke_width: f32,
    /// the scale multiplier
    pub scale: f32,
    /// how the diagram is drawn; `None` takes the legend's `style:`, then `Style::Precise`
    pub style: Option<Style>,
    /// a font file (ttf, otf, woff or woff2) embedded in the svg and used for the text
    /// ahead of `font_family`, so the svg looks the same where the font is not installed.
    /// `None` embeds the style's bundled font when the style's own font is used.
    pub embedded_font: Option<Vec<u8>>,
    /// flag whether to include the big rectangle as backdrop
    /// for all of the svg shapes
    pub include_backdrop: bool,
    /// flag whether to include the svg styles and legen css styles
    pub include_styles: bool,
    /// flag whether to include the def of markers, etc in the svg
    pub include_defs: bool,
    /// how the svg animates; needs `include_styles`. `None` takes the legend's `animate:`
    pub animation: Option<Animation>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font_size: 14,
            font_family: None,
            fill_color: "black".into(),
            background: "white".into(),
            stroke_color: "black".into(),
            stroke_width: 2.0,
            scale: 8.0,
            style: None,
            embedded_font: None,
            include_backdrop: true,
            include_styles: true,
            include_defs: true,
            animation: None,
        }
    }
}

impl Settings {
    /// These settings for a diagram with `legend`: what is set here wins over the legend,
    /// which wins over the style's defaults. The result has `style` and `font_family` set,
    /// and the style's bundled font embedded when its own font is used.
    pub fn resolve(&self, legend: &LegendSettings) -> Settings {
        let style = self.style.or(legend.style).unwrap_or_default();
        let font_family = self.font_family.clone().or_else(|| legend.font.clone());
        let embedded_font = match (&self.embedded_font, &font_family) {
            (Some(font), _) => Some(font.clone()),
            (None, None) => style.bundled_font().map(<[u8]>::to_vec),
            (None, Some(_)) => None,
        };
        Settings {
            style: Some(style),
            font_family: Some(font_family.unwrap_or_else(|| style.font_family().to_string())),
            embedded_font,
            animation: Some(self.animation.or(legend.animate).unwrap_or(Animation::None)),
            ..self.clone()
        }
    }

    pub(crate) fn sloppiness(&self) -> f32 {
        self.style.unwrap_or_default().sloppiness()
    }

    fn font_family(&self) -> String {
        let style = self.style.unwrap_or_default();
        self.font_family.clone().unwrap_or_else(|| style.font_family().to_string())
    }

    /// the css rule that embeds `embedded_font`, and the family to use for the text
    pub(crate) fn font_face(&self) -> (Option<String>, String) {
        let Some(font) = &self.embedded_font else {
            return (None, self.font_family());
        };
        let (mime, format) = match font.get(..4) {
            Some(b"wOF2") => ("font/woff2", "woff2"),
            Some(b"wOFF") => ("font/woff", "woff"),
            Some(b"OTTO") => ("font/otf", "opentype"),
            _ => ("font/ttf", "truetype"),
        };
        let rule = format!(
            "@font-face {{ font-family: svgbob-embedded; src: url(data:{mime};base64,{}) format(\"{format}\"); }}",
            base64(font)
        );
        (Some(rule), format!("svgbob-embedded, {}", self.font_family()))
    }
    pub fn for_debug() -> Self {
        Self {
            include_backdrop: false,
            include_styles: false,
            include_defs: false,
            ..Default::default()
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            let c = ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char;
            out.push(if i <= chunk.len() { c } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc_4648() {
        for (raw, encoded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(raw.as_bytes()), encoded);
        }
    }

    #[test]
    fn embedded_font_goes_first() {
        let settings = Settings { embedded_font: Some(b"OTTOxyz".to_vec()), ..Default::default() };
        let (rule, family) = settings.font_face();
        assert!(rule.unwrap().contains(r#"url(data:font/otf;base64,T1RUT3h5eg==) format("opentype")"#));
        assert_eq!(family, "svgbob-embedded, Iosevka Fixed, monospace");
    }

    fn legend(style: Option<Style>, font: Option<&str>) -> LegendSettings {
        LegendSettings { style, font: font.map(String::from), animate: None }
    }

    #[test]
    fn options_beat_the_legend_which_beats_the_style_defaults() {
        let defaults = Settings::default().resolve(&LegendSettings::default());
        assert_eq!(defaults.style, Some(Style::Precise));
        assert_eq!(defaults.font_family.as_deref(), Some(Style::Precise.font_family()));
        assert_eq!(defaults.embedded_font, None);

        let sketch = legend(Some(Style::Sketch), None);
        let from_legend = Settings::default().resolve(&sketch);
        assert_eq!(from_legend.style, Some(Style::Sketch));
        assert_eq!(from_legend.font_family.as_deref(), Some(Style::Sketch.font_family()));

        let comic = Settings { style: Some(Style::Comic), ..Default::default() };
        assert_eq!(comic.resolve(&sketch).style, Some(Style::Comic));

        let font = legend(None, Some("Virgil, cursive"));
        assert_eq!(Settings::default().resolve(&font).font_family.as_deref(), Some("Virgil, cursive"));
        let explicit = Settings { font_family: Some("serif".into()), ..Default::default() };
        assert_eq!(explicit.resolve(&font).font_family.as_deref(), Some("serif"));
    }

    #[test]
    fn only_sketch_with_its_own_font_embeds_excalifont() {
        let embeds = |settings: Settings, legend: LegendSettings| {
            settings.resolve(&legend).embedded_font.as_deref() == Some(crate::EXCALIFONT)
        };
        let sketch = || Settings { style: Some(Style::Sketch), ..Default::default() };
        assert!(embeds(sketch(), LegendSettings::default()));
        assert!(embeds(Settings::default(), legend(Some(Style::Sketch), None)));
        assert!(!embeds(Settings::default(), LegendSettings::default()));
        assert!(!embeds(Settings { style: Some(Style::Comic), ..Default::default() }, LegendSettings::default()));
        assert!(!embeds(sketch(), legend(None, Some("Virgil, cursive"))));
        assert!(!embeds(Settings { font_family: Some("serif".into()), ..sketch() }, LegendSettings::default()));
        let own = Settings { embedded_font: Some(b"OTTO".to_vec()), ..sketch() };
        assert_eq!(own.resolve(&LegendSettings::default()).embedded_font.as_deref(), Some(&b"OTTO"[..]));
    }
}
