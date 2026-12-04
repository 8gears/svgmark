//! Output formats: the svg itself, or the svg rasterised with resvg.

use resvg::{tiny_skia, usvg};
use std::str::FromStr;
use std::sync::Arc;
use svgmark_core::{Settings, EXCALIFONT};

/// the family name svgmark-core gives an embedded font in its `@font-face` rule
const EMBEDDED_FAMILY: &str = "svgbob-embedded";

/// generic `monospace` resolves to the first of these that is installed
const MONOSPACE: &[&str] = &[
    "Iosevka Fixed",
    "DejaVu Sans Mono",
    "Menlo",
    "Consolas",
    "Liberation Mono",
    "Courier New",
];
const SANS_SERIF: &[&str] = &["DejaVu Sans", "Helvetica", "Arial", "Liberation Sans"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Svg,
    Png,
    Jpeg,
    Webp,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Svg, Format::Png, Format::Jpeg, Format::Webp];

    pub fn name(self) -> &'static str {
        match self {
            Format::Svg => "svg",
            Format::Png => "png",
            Format::Jpeg => "jpeg",
            Format::Webp => "webp",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Format::Svg => "image/svg+xml",
            Format::Png => "image/png",
            Format::Jpeg => "image/jpeg",
            Format::Webp => "image/webp",
        }
    }

    pub fn from_mime(mime: &str) -> Option<Format> {
        Format::ALL
            .into_iter()
            .find(|f| f.mime().eq_ignore_ascii_case(mime))
    }

    /// The format a file name asks for by its extension.
    pub fn from_path(path: &std::path::Path) -> Option<Format> {
        path.extension()?.to_str()?.parse().ok()
    }
}

impl FromStr for Format {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "svg" => Ok(Format::Svg),
            "png" => Ok(Format::Png),
            "jpeg" | "jpg" => Ok(Format::Jpeg),
            "webp" => Ok(Format::Webp),
            _ => Err(format!(
                "unsupported output format {s:?}, use svg, png, jpeg or webp"
            )),
        }
    }
}

/// The svg, the warnings, and the settings with the legend's applied, which rasterising
/// needs; parses the diagram once. The svg is what `svgmark_core::to_svg_with_settings`
/// returns.
pub fn svg(text: &str, settings: &Settings) -> (String, Vec<String>, Settings) {
    let cb = svgmark_core::CellBuffer::from(text);
    let settings = cb.resolve_settings(settings);
    let (node, _, _): (svgmark_core::Node<()>, f32, f32) = cb.get_node_with_size(&settings);
    let mut svg = String::new();
    node.render(&mut svg).expect("rendering to a String");
    (svg, cb.warnings().to_vec(), settings)
}

/// Renders a diagram in `format`. Raster images are `raster_scale` times the svg's size.
pub fn render(
    text: &str,
    settings: &Settings,
    format: Format,
    raster_scale: f32,
    max_pixels: Option<u64>,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let (svg, warnings, settings) = svg(text, &still(settings, format));
    let bytes = match format {
        Format::Svg => svg.into_bytes(),
        _ => rasterize(&svg, &settings, format, raster_scale, max_pixels)?,
    };
    Ok((bytes, warnings))
}

/// The settings for `format`: images other than svg cannot animate.
pub fn still(settings: &Settings, format: Format) -> std::borrow::Cow<'_, Settings> {
    if format == Format::Svg {
        return std::borrow::Cow::Borrowed(settings);
    }
    std::borrow::Cow::Owned(Settings {
        animation: Some(svgmark_core::Animation::None),
        ..settings.clone()
    })
}

pub fn rasterize(
    svg: &str,
    settings: &Settings,
    format: Format,
    raster_scale: f32,
    max_pixels: Option<u64>,
) -> Result<Vec<u8>, String> {
    let (fontdb, embedded_family) = fontdb(settings.embedded_font.as_deref());
    // usvg does not load @font-face, so the embedded font is in the fontdb under its own name
    let svg = match &embedded_family {
        Some(family) => svg.replace(EMBEDDED_FAMILY, &format!("\"{family}\"")),
        None => svg.to_string(),
    };
    let options = usvg::Options {
        fontdb: Arc::new(fontdb),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&svg, &options).map_err(|e| format!("svg: {e}"))?;
    let size = tree
        .size()
        .to_int_size()
        .scale_by(raster_scale)
        .ok_or("raster size is zero")?;
    let pixels = size.width() as u64 * size.height() as u64;
    if let Some(max) = max_pixels.filter(|max| pixels > *max) {
        return Err(format!(
            "image would be {} x {} pixels, the limit is {max} pixels",
            size.width(),
            size.height()
        ));
    }
    let mut pixmap =
        tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("image too large to allocate")?;
    if format == Format::Jpeg {
        // jpeg has no alpha: paint the background colour first, over white if it is translucent
        pixmap.fill(opaque(&settings.background));
    }
    let transform = tiny_skia::Transform::from_scale(raster_scale, raster_scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let (w, h) = (size.width(), size.height());
    match format {
        Format::Svg => unreachable!("svg is not rasterised"),
        Format::Png => pixmap.encode_png().map_err(|e| format!("png: {e}")),
        Format::Jpeg => {
            let w16 = u16::try_from(w).map_err(|_| "jpeg is limited to 65535 pixels wide")?;
            let h16 = u16::try_from(h).map_err(|_| "jpeg is limited to 65535 pixels high")?;
            let rgb: Vec<u8> = pixmap
                .pixels()
                .iter()
                .flat_map(|p| [p.red(), p.green(), p.blue()])
                .collect();
            let mut out = Vec::new();
            jpeg_encoder::Encoder::new(&mut out, 90)
                .encode(&rgb, w16, h16, jpeg_encoder::ColorType::Rgb)
                .map_err(|e| format!("jpeg: {e}"))?;
            Ok(out)
        }
        Format::Webp => {
            // demultiplied in place: a second rgba copy would double the peak memory
            for px in pixmap.data_mut().chunks_exact_mut(4) {
                let Some(p) =
                    tiny_skia::PremultipliedColorU8::from_rgba(px[0], px[1], px[2], px[3])
                else {
                    continue;
                };
                let c = p.demultiply();
                px.copy_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
            }
            let mut out = Vec::new();
            image_webp::WebPEncoder::new(&mut out)
                .encode(pixmap.data(), w, h, image_webp::ColorType::Rgba8)
                .map_err(|e| format!("webp: {e}"))?;
            Ok(out)
        }
    }
}

fn opaque(css: &str) -> tiny_skia::Color {
    let c = svgtypes::Color::from_str(css).unwrap_or_else(|_| svgtypes::Color::white());
    let a = c.alpha as u32;
    let over_white = |v: u8| ((v as u32 * a + 255 * (255 - a)) / 255) as u8;
    tiny_skia::Color::from_rgba8(
        over_white(c.red),
        over_white(c.green),
        over_white(c.blue),
        255,
    )
}

/// System fonts, the bundled Excalifont and the embedded font. Returns the family name of
/// the embedded font.
fn fontdb(embedded: Option<&[u8]>) -> (usvg::fontdb::Database, Option<String>) {
    let mut db = usvg::fontdb::Database::new();
    db.load_system_fonts();
    if let Some(ttf) = sfnt(EXCALIFONT) {
        db.load_font_data(ttf);
    }
    let embedded_family = embedded.and_then(sfnt).and_then(|ttf| {
        let ids = db.load_font_source(usvg::fontdb::Source::Binary(Arc::new(ttf)));
        let face = db.face(*ids.first()?)?;
        Some(face.families.first()?.0.replace('"', ""))
    });
    let installed = |db: &usvg::fontdb::Database, list: &[&str]| {
        list.iter()
            .find(|name| {
                db.faces()
                    .any(|f| f.families.iter().any(|(n, _)| n == *name))
            })
            .map(|s| s.to_string())
    };
    if let Some(family) = installed(&db, MONOSPACE) {
        db.set_monospace_family(family);
    }
    if let Some(family) = installed(&db, SANS_SERIF) {
        db.set_sans_serif_family(family.clone());
        db.set_serif_family(family);
    }
    db.set_cursive_family("Excalifont");
    (db, embedded_family)
}

/// fontdb reads TrueType and OpenType only
fn sfnt(font: &[u8]) -> Option<Vec<u8>> {
    match font.get(..4) {
        Some(b"wOF2") => wuff::decompress_woff2(font).ok(),
        Some(b"wOFF") => wuff::decompress_woff1(font).ok(),
        _ => Some(font.to_vec()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_parse_from_names_paths_and_mimes() {
        assert_eq!("JPG".parse::<Format>(), Ok(Format::Jpeg));
        assert_eq!(Format::from_path("a/b.webp".as_ref()), Some(Format::Webp));
        assert_eq!(Format::from_path("a/b.bob".as_ref()), None);
        assert_eq!(Format::from_mime("image/png"), Some(Format::Png));
        assert!("pdf".parse::<Format>().is_err());
    }

    #[test]
    fn bundled_excalifont_decodes() {
        let ttf = sfnt(EXCALIFONT).unwrap();
        let mut db = usvg::fontdb::Database::new();
        db.load_font_data(ttf);
        assert_eq!(db.faces().next().unwrap().families[0].0, "Excalifont");
    }

    #[test]
    fn rasters_have_their_magic_and_size() {
        let s = Settings::default();
        let magic: [(Format, &[u8]); 3] = [
            (Format::Png, b"\x89PNG"),
            (Format::Jpeg, b"\xff\xd8\xff"),
            (Format::Webp, b"RIFF"),
        ];
        for (format, head) in magic {
            let (bytes, _) = render("o-->", &s, format, 2.0, None).unwrap();
            assert!(bytes.starts_with(head), "{format:?}");
        }
        let err = render("o-->", &s, Format::Png, 2.0, Some(100)).unwrap_err();
        assert!(err.contains("the limit is 100 pixels"), "{err}");
    }

    /// how many channel values of two pngs differ, and the largest difference
    fn pixel_diff(a: &[u8], b: &[u8]) -> (usize, u8) {
        let (a, b) = (tiny_skia::Pixmap::decode_png(a).unwrap(), tiny_skia::Pixmap::decode_png(b).unwrap());
        assert_eq!((a.width(), a.height()), (b.width(), b.height()));
        a.data().iter().zip(b.data()).filter(|(x, y)| x != y).fold((0, 0), |(n, m), (x, y)| (n + 1, m.max(x.abs_diff(*y))))
    }

    #[test]
    fn animated_svg_rasterizes_to_the_static_drawing() {
        let bob = include_str!("../../../examples/colors/harbor-architecture.bob");
        for sloppiness in [0.0, 1.0] {
            let style = if sloppiness > 0.0 { svgmark_core::Style::Sketch } else { svgmark_core::Style::Precise };
            let still = Settings { style: Some(style), ..Settings::default() };
            let png = |settings: &Settings| {
                let (svg, ..) = svg(bob, settings);
                rasterize(&svg, settings, Format::Png, 1.0, None).unwrap()
            };
            let expected = png(&still);
            for animation in ["reveal", "draw", "flow", "pulse"] {
                let animated = Settings { animation: Some(animation.parse().unwrap()), ..still.clone() };
                assert!(svg(bob, &animated).0.contains("@keyframes"));
                let (count, most) = pixel_diff(&png(&animated), &expected);
                // a line cut in two for the animation draws its antialiased edge twice where
                // the halves meet; anything left hidden would differ by far more
                assert!(count <= 64 && most <= 48, "{animation} at sloppiness {sloppiness}: {count} differ, by up to {most}");
            }
        }
    }

    #[test]
    fn raster_formats_drop_the_animation() {
        let s = Settings { animation: Some(svgmark_core::Animation::Flow { seconds: 1.0 }), ..Settings::default() };
        assert_eq!(still(&s, Format::Svg).animation, Some(svgmark_core::Animation::Flow { seconds: 1.0 }));
        assert_eq!(still(&s, Format::Png).animation, Some(svgmark_core::Animation::None));
    }

    #[test]
    fn jpeg_background_is_opaque() {
        assert_eq!(opaque("white"), tiny_skia::Color::WHITE);
        assert_eq!(opaque("transparent"), tiny_skia::Color::WHITE);
        assert_eq!(opaque("#000000").red(), 0.0);
    }
}
