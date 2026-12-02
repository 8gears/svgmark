use crate::Animation;

#[derive(Debug, Clone)]
pub struct Settings {
    /// font-size of the text
    pub font_size: usize,
    /// the font used for the text
    pub font_family: String,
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
    /// how hand-drawn the strokes look, as Excalidraw's sloppiness:
    /// 0 draws exact lines, 1 like an artist, 2 like a cartoonist
    pub sloppiness: f32,
    /// a font file (ttf, otf, woff or woff2) embedded in the svg and used for the text
    /// ahead of `font_family`, so the svg looks the same where the font is not installed
    pub embedded_font: Option<Vec<u8>>,
    /// flag whether to include the big rectangle as backdrop
    /// for all of the svg shapes
    pub include_backdrop: bool,
    /// flag whether to include the svg styles and legen css styles
    pub include_styles: bool,
    /// flag whether to include the def of markers, etc in the svg
    pub include_defs: bool,
    /// how the svg animates; needs `include_styles`
    pub animation: Animation,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font_size: 14,
            font_family: "Iosevka Fixed, monospace".into(),
            fill_color: "black".into(),
            background: "white".into(),
            stroke_color: "black".into(),
            stroke_width: 2.0,
            scale: 8.0,
            sloppiness: 0.0,
            embedded_font: None,
            include_backdrop: true,
            include_styles: true,
            include_defs: true,
            animation: Animation::None,
        }
    }
}

impl Settings {
    /// the font family for hand-drawn diagrams: Excalidraw's fonts where installed
    pub const HAND_DRAWN_FONT_FAMILY: &'static str =
        "Excalifont, Virgil, 'Comic Sans MS', 'Comic Neue', cursive";

    /// the css rule that embeds `embedded_font`, and the family to use for the text
    pub(crate) fn font_face(&self) -> (Option<String>, String) {
        let Some(font) = &self.embedded_font else {
            return (None, self.font_family.clone());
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
        (Some(rule), format!("svgbob-embedded, {}", self.font_family))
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
}
