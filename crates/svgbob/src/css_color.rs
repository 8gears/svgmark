//! Colors of the `# Legend:` shorthand (`a = teal`, `a = blue/blue(95%)`).
//!
//! A color token is a CSS named color, `#hex`, `rgb()`, `hsl()` or `oklch()`, optionally
//! followed by a lightness override, `blue(90%)`. Every token is converted to OKLCH and
//! the variants (fill tint, readable text) are derived there by changing the lightness,
//! which keeps the hue. The SVG gets sRGB hex: resvg, behind the png/jpeg/webp output,
//! does not parse `oklch()`.

/// A color in OKLCH: lightness 0..1, chroma 0..~0.4, hue in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

/// Lightness and maximum chroma of the fill derived from a single color. A tint like
/// Campfire's `--lch-blue-light: 95% 0.03 255`: dark diagram text stays readable on it.
const TINT: (f64, f64) = (0.94, 0.04);
/// The same for a diagram whose text is light (`--stroke-color white`).
const SHADE: (f64, f64) = (0.30, 0.05);

/// WCAG 2 minimum contrast for graphics (an outline against its fill) and for text.
pub(crate) const MIN_OUTLINE_CONTRAST: f64 = 3.0;
pub(crate) const MIN_TEXT_CONTRAST: f64 = 4.5;

/// Characters a color token can contain. The token is never copied into the SVG, only
/// the hex computed from it, so this is a second line of defence for the `<style>`.
pub(crate) fn has_color_chars(token: &str) -> bool {
    !token.is_empty()
        && token
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "#(),.%+-/ ".contains(ch))
}

/// Parses a color token, see the module documentation.
pub(crate) fn parse(token: &str) -> Result<Oklch, String> {
    let token = token.trim();
    if !has_color_chars(token) {
        return Err(format!(
            "`{token}` contains a character a color cannot have"
        ));
    }
    let lower = token.to_ascii_lowercase();
    let (base, lightness) = split_lightness(&lower)?;
    let color =
        parse_base(base).ok_or_else(|| format!("`{token}` is not a color"))?;
    Ok(match lightness {
        Some(l) => color.with_l(l),
        None => color,
    })
}

/// `blue(90%)` into `blue` and 0.9; `rgb(1,2,3)` stays whole
fn split_lightness(token: &str) -> Result<(&str, Option<f64>), String> {
    let Some(open) = token.rfind('(') else {
        return Ok((token, None));
    };
    let base = &token[..open];
    if FUNCTIONS.contains(&base) || base.is_empty() {
        return Ok((token, None));
    }
    let arg = token[open + 1..]
        .strip_suffix(')')
        .ok_or_else(|| format!("`{token}`: missing `)`"))?;
    let l = percent_or_number(arg.trim(), 1.0)
        .filter(|l| (0.0..=1.0).contains(l))
        .ok_or_else(|| {
            format!("`{token}`: the lightness in `(...)` must be 0% to 100%")
        })?;
    Ok((base, Some(l)))
}

const FUNCTIONS: &[&str] = &["rgb", "rgba", "hsl", "hsla", "oklch"];

fn parse_base(token: &str) -> Option<Oklch> {
    let rgb = if let Some(hex) = token.strip_prefix('#') {
        parse_hex(hex)?
    } else if let Some((name, args)) =
        token.strip_suffix(')').and_then(|t| t.split_once('('))
    {
        let (args, alpha) = arguments(args)?;
        if !alpha.is_none_or(|a| (a - 1.0).abs() < 1e-6) {
            return None;
        }
        match (name.trim(), args.as_slice()) {
            ("rgb" | "rgba", [r, g, b]) => {
                [rgb_channel(r)?, rgb_channel(g)?, rgb_channel(b)?]
            }
            ("hsl" | "hsla", [h, s, l]) => hsl_to_rgb(
                angle(h)?,
                percent_or_number(s, 100.0)?,
                percent_or_number(l, 100.0)?,
            ),
            ("oklch", [l, c, h]) => {
                let color = Oklch {
                    l: percent_or_number(l, 1.0)?,
                    c: percent_or_number(c, 0.4)?,
                    h: angle(h)?,
                };
                return (color.l >= 0.0 && color.c >= 0.0).then_some(color);
            }
            _ => return None,
        }
    } else {
        let at = NAMED.binary_search_by(|(name, _)| name.cmp(&token)).ok()?;
        let v = NAMED[at].1;
        [(v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff].map(|x| x as f64 / 255.0)
    };
    Some(rgb_to_oklch(rgb))
}

fn parse_hex(hex: &str) -> Option<[f64; 3]> {
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let digits: Vec<u32> = hex.chars().filter_map(|c| c.to_digit(16)).collect();
    let channels: Vec<u32> = match digits.len() {
        3 | 4 => digits.iter().map(|d| d * 17).collect(),
        6 | 8 => digits.chunks(2).map(|p| p[0] * 16 + p[1]).collect(),
        _ => return None,
    };
    if channels.len() == 4 && channels[3] != 255 {
        return None;
    }
    Some([0, 1, 2].map(|i| channels[i] as f64 / 255.0))
}

/// The components of `rgb(1, 2, 3)`, `rgb(1 2 3 / 50%)` or `rgba(1,2,3,0.5)`, and the alpha
fn arguments(args: &str) -> Option<(Vec<&str>, Option<f64>)> {
    let (main, alpha) = match args.split_once('/') {
        Some((main, alpha)) => (main, Some(alpha.trim())),
        None => (args, None),
    };
    let mut parts: Vec<&str> =
        main.split([',', ' ']).filter(|s| !s.is_empty()).collect();
    let alpha = match (alpha, parts.len()) {
        (Some(a), 3) => Some(a),
        (None, 4) => parts.pop(),
        (None, 3) => None,
        _ => return None,
    };
    let alpha = match alpha {
        Some(a) => Some(percent_or_number(a, 1.0)?),
        None => None,
    };
    Some((parts, alpha))
}

/// `50%` is half of `full`; a plain number is taken as is
fn percent_or_number(s: &str, full: f64) -> Option<f64> {
    let v = match s.strip_suffix('%') {
        Some(p) => p.parse::<f64>().ok()? / 100.0 * full,
        None => s.parse::<f64>().ok()?,
    };
    v.is_finite().then_some(v)
}

fn angle(s: &str) -> Option<f64> {
    let v: f64 = s.strip_suffix("deg").unwrap_or(s).parse().ok()?;
    v.is_finite().then_some(v.rem_euclid(360.0))
}

fn rgb_channel(s: &str) -> Option<f64> {
    Some((percent_or_number(s, 255.0)? / 255.0).clamp(0.0, 1.0))
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [f64; 3] {
    let (s, l) = (s.clamp(0.0, 100.0) / 100.0, l.clamp(0.0, 100.0) / 100.0);
    let f = |n: f64| {
        let k = (n + h / 30.0) % 12.0;
        let a = s * l.min(1.0 - l);
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0)]
}

fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(c: f64) -> f64 {
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// sRGB (0..1, gamma encoded) to OKLCH, with Björn Ottosson's OKLab matrices
pub(crate) fn rgb_to_oklch(rgb: [f64; 3]) -> Oklch {
    let [r, g, b] = rgb.map(to_linear);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    Oklch {
        l: lightness,
        c: a.hypot(bb),
        h: bb.atan2(a).to_degrees().rem_euclid(360.0),
    }
}

/// OKLCH to sRGB without gamut mapping; channels may fall outside 0..1
fn oklch_to_rgb_unclipped(color: Oklch) -> [f64; 3] {
    let (a, b) = (
        color.c * color.h.to_radians().cos(),
        color.c * color.h.to_radians().sin(),
    );
    let l = (color.l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (color.l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (color.l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
    .map(from_linear)
}

fn in_gamut(rgb: [f64; 3]) -> bool {
    rgb.iter().all(|c| (-1e-4..=1.0 + 1e-4).contains(c))
}

impl Oklch {
    /// The color with its chroma reduced until it fits sRGB, keeping lightness and hue,
    /// which is what makes `blue(95%)` still look blue.
    pub(crate) fn gamut_mapped(self) -> Oklch {
        let color = Oklch {
            l: self.l.clamp(0.0, 1.0),
            ..self
        };
        if in_gamut(oklch_to_rgb_unclipped(color)) {
            return color;
        }
        let (mut lo, mut hi) = (0.0, color.c);
        for _ in 0..30 {
            let mid = (lo + hi) / 2.0;
            if in_gamut(oklch_to_rgb_unclipped(Oklch { c: mid, ..color })) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Oklch { c: lo, ..color }
    }

    /// sRGB 0..1 after gamut mapping
    pub(crate) fn to_rgb(self) -> [f64; 3] {
        oklch_to_rgb_unclipped(self.gamut_mapped()).map(|c| c.clamp(0.0, 1.0))
    }

    /// `#rrggbb`, the only form the SVG gets
    pub(crate) fn to_hex(self) -> String {
        let [r, g, b] = self.to_rgb().map(|c| (c * 255.0).round() as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// WCAG 2 relative luminance, of the sRGB the hex will carry
    pub(crate) fn luminance(self) -> f64 {
        let [r, g, b] = self
            .to_rgb()
            .map(|c| to_linear((c * 255.0).round() / 255.0));
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// WCAG 2 contrast ratio, 1 to 21
    pub(crate) fn contrast(self, other: Oklch) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The color at lightness `l`, as `blue(90%)` means it: mixed with white or black in
    /// OKLab, so the chroma shrinks with the distance left to the end of the lightness
    /// axis and the hue stays. Keeping the chroma instead and only gamut mapping gives
    /// the most saturated color sRGB has at that lightness: `seagreen(98%)` turns mint.
    pub(crate) fn with_l(self, l: f64) -> Oklch {
        let l = l.clamp(0.0, 1.0);
        let c = if l >= self.l {
            if self.l < 1.0 {
                self.c * (1.0 - l) / (1.0 - self.l)
            } else {
                0.0
            }
        } else {
            self.c * l / self.l
        };
        Oklch { l, c, h: self.h }.gamut_mapped()
    }

    /// The fill of a legend entry given only one color: its hue at a fixed lightness, with
    /// a third of its chroma up to a cap, as Tailwind's 100 shades have about a third of
    /// their 600's. Light behind dark text, dark behind light text.
    pub(crate) fn tint(self, text: Oklch) -> Oklch {
        let (l, c) = if text.l < 0.6 { TINT } else { SHADE };
        Oklch {
            l,
            c: (self.c / 3.0).min(c),
            h: self.h,
        }
        .gamut_mapped()
    }

    /// This color, or the closest lightness of its hue that reaches `min` contrast
    /// against `background`: moved away from the background's lightness.
    pub(crate) fn readable_on(self, background: Oklch, min: f64) -> Oklch {
        let step = if background.luminance() > 0.18 {
            -0.005
        } else {
            0.005
        };
        let mut color = self.gamut_mapped();
        while color.contrast(background) < min
            && (0.0..=1.0).contains(&(color.l + step))
        {
            color = self.with_l(color.l + step);
        }
        color
    }

    /// The lightness, in whole 5 % steps, closest to this color's own at which it has
    /// `min` contrast against `fill`: darker on a light fill, lighter on a dark one.
    pub(crate) fn passing_lightness(
        self,
        fill: Oklch,
        min: f64,
    ) -> Option<u32> {
        (0..=20u32)
            .map(|p| p * 5)
            .filter(|&p| self.with_l(p as f64 / 100.0).contrast(fill) >= min)
            .min_by(|&a, &b| {
                let off = |p: u32| (p as f64 / 100.0 - self.l).abs();
                off(a).total_cmp(&off(b))
            })
    }
}

/// What a `name = stroke[/fill]` legend entry resolves to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Swatch {
    pub stroke: Oklch,
    /// `None`: derived from the stroke, see `Oklch::tint`
    pub fill: Option<Oklch>,
}

pub(crate) fn swatch(
    stroke: &str,
    fill: Option<&str>,
) -> Result<Swatch, String> {
    Ok(Swatch {
        stroke: parse(stroke)?,
        fill: fill.map(parse).transpose()?,
    })
}

impl Swatch {
    pub(crate) fn fill(&self, text: Oklch) -> Oklch {
        self.fill.unwrap_or_else(|| self.stroke.tint(text))
    }

    /// Readability problems of an explicit fill, with the diagram's `text` color, which
    /// the text inside a filled shape keeps: an outline that vanishes into the fill, text
    /// lost on it. The colors are used anyway; these only warn. A derived fill is a light
    /// tint by construction, and a light outline is as faint on it as on the background.
    pub(crate) fn problems(
        &self,
        stroke_token: &str,
        text: Oklch,
    ) -> Vec<String> {
        let Some(fill) = self.fill else {
            return vec![];
        };
        let mut problems = vec![];
        let outline = self.stroke.contrast(fill);
        if outline < MIN_OUTLINE_CONTRAST {
            let hint = match self
                .stroke
                .passing_lightness(fill, MIN_OUTLINE_CONTRAST)
            {
                Some(p) => format!("; try `{}({p}%)`", base_name(stroke_token)),
                None => String::new(),
            };
            problems.push(format!(
                "outline `{stroke_token}` against its fill has contrast {outline:.1}:1, \
                 below {MIN_OUTLINE_CONTRAST}:1{hint}"
            ));
        }
        let on_fill = text.contrast(fill);
        if on_fill < MIN_TEXT_CONTRAST {
            problems.push(format!(
                "text {} on the fill {} has contrast {on_fill:.1}:1, below {MIN_TEXT_CONTRAST}:1",
                text.to_hex(),
                fill.to_hex()
            ));
        }
        problems
    }
}

/// `blue` from `blue(80%)`, for suggesting a lightness override
fn base_name(token: &str) -> &str {
    match token.rfind('(') {
        Some(at)
            if !FUNCTIONS.contains(&&token[..at])
                && !token[..at].is_empty() =>
        {
            &token[..at]
        }
        _ => token,
    }
}

/// The 148 CSS named colors (CSS Color 4), sorted for binary search
const NAMED: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn oklch(token: &str) -> Oklch {
        parse(token).unwrap_or_else(|e| panic!("{e}"))
    }

    fn close(a: Oklch, l: f64, c: f64, h: f64) {
        let ok = (a.l - l).abs() < 0.002
            && (a.c - c).abs() < 0.002
            && (c < 0.002 || (a.h - h).abs() < 0.2);
        assert!(ok, "{a:?} is not oklch({l} {c} {h})");
    }

    #[test]
    fn named_table_is_complete_and_sorted() {
        assert_eq!(NAMED.len(), 148);
        assert!(NAMED.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(oklch("steelblue").to_hex(), "#4682b4");
        assert_eq!(oklch("Tomato").to_hex(), "#ff6347");
        assert_eq!(oklch("rebeccapurple").to_hex(), "#663399");
        assert!(parse("transparent").is_err());
        assert!(parse("notacolor").is_err());
    }

    #[test]
    fn named_colors_match_css_color_4_reference_values() {
        // OKLCH values from CSS Color 4's sample code / Ottosson's reference implementation
        close(oklch("red"), 0.62796, 0.25768, 29.234);
        close(oklch("lime"), 0.86644, 0.29483, 142.495);
        close(oklch("blue"), 0.45201, 0.31321, 264.052);
        close(oklch("white"), 1.0, 0.0, 0.0);
        close(oklch("black"), 0.0, 0.0, 0.0);
    }

    #[test]
    fn round_trips_through_oklch() {
        for (name, v) in NAMED {
            let hex = format!("#{v:06x}");
            assert_eq!(oklch(name).to_hex(), hex, "{name}");
        }
    }

    #[test]
    fn parses_every_notation() {
        let teal = oklch("teal").to_hex();
        assert_eq!(teal, "#008080");
        for token in [
            "#008080",
            "#008080ff",
            "rgb(0, 128, 128)",
            "rgb(0 128 128)",
            "rgba(0,128,128,1)",
            "rgb(0% 50.2% 50.2% / 100%)",
            "hsl(180, 100%, 25.1%)",
            "hsl(180deg 100 25.1)",
            "oklch(0.5431 0.0927 194.77)",
            "oklch(54.31% 23.17% 194.77deg)",
        ] {
            assert_eq!(oklch(token).to_hex(), teal, "{token}");
        }
        assert_eq!(oklch("#0f0").to_hex(), "#00ff00");
    }

    #[test]
    fn refuses_what_a_color_cannot_be() {
        for token in [
            "#12345",
            "#ggg",
            "rgb(1,2)",
            "rgb(1,2,3,4,5)",
            "rgb(0 0 0 / 0.5)",
            "#0008",
            "hsl(x,1%,1%)",
            "oklch(nan 0 0)",
            "oklch(inf 0 0)",
            "blue(150%)",
            "blue(",
            "lab(1 2 3)",
            "red;}</style><script>",
            "red&amp",
            "",
            "url(#x)",
        ] {
            assert!(parse(token).is_err(), "{token}");
        }
    }

    #[test]
    fn lightness_override_keeps_the_hue() {
        let blue = oklch("blue");
        let light = oklch("blue(95%)");
        // mixed with white, 0.05/0.548 of blue's 0.313 chroma is 0.029, and sRGB has only
        // 0.024 at this lightness and hue; Campfire's light blue is `95% 0.03 255`
        close(light, 0.95, 0.0237, blue.h);
        close(rgb_to_oklch(light.to_rgb()), 0.95, 0.0237, blue.h);
        assert_eq!(oklch("BLUE(0.95)").to_hex(), light.to_hex());
        assert_eq!(oklch("#0000ff(95%)").to_hex(), light.to_hex());
        let dark = oklch("gold(30%)");
        let gold = oklch("gold");
        close(dark, 0.30, gold.c * 0.30 / gold.l, gold.h);
        assert!(oklch("white(50%)").c < 1e-6);
        assert_eq!(oklch("black(50%)").l, 0.5);
    }

    #[test]
    fn gamut_mapping_reduces_only_chroma() {
        let wild = Oklch {
            l: 0.7,
            c: 0.4,
            h: 150.0,
        };
        assert!(!in_gamut(oklch_to_rgb_unclipped(wild)));
        let mapped = wild.gamut_mapped();
        assert!(in_gamut(oklch_to_rgb_unclipped(mapped)));
        assert_eq!((mapped.l, mapped.h), (0.7, 150.0));
        assert!(mapped.c < 0.4 && mapped.c > 0.1);
        let inside = Oklch {
            l: 0.7,
            c: 0.05,
            h: 150.0,
        };
        assert_eq!(inside.gamut_mapped(), inside);
    }

    #[test]
    fn contrast_matches_wcag() {
        assert!((oklch("black").contrast(oklch("white")) - 21.0).abs() < 1e-9);
        assert!((oklch("#777").contrast(oklch("white")) - 4.48).abs() < 0.01);
    }

    #[test]
    fn single_color_gets_a_readable_tint() {
        let black = oklch("black");
        for name in [
            "teal",
            "blue",
            "red",
            "gold",
            "steelblue",
            "navy",
            "slategray",
        ] {
            let s = swatch(name, None).unwrap();
            let fill = s.fill(black);
            close(rgb_to_oklch(fill.to_rgb()), TINT.0, fill.c, fill.h);
            assert!(black.contrast(fill) >= MIN_TEXT_CONTRAST * 3.0, "{name}");
        }
        let teal = oklch("teal");
        assert!((oklch("teal").tint(black).h - teal.h).abs() < 1e-9);
        let dark = oklch("teal").tint(oklch("white"));
        assert!(oklch("white").contrast(dark) >= MIN_TEXT_CONTRAST * 2.0);
    }

    #[test]
    fn text_color_is_darkened_or_lightened_until_readable() {
        let white = oklch("white");
        let gold = oklch("gold");
        let text = gold.readable_on(white, MIN_TEXT_CONTRAST);
        assert!(text.contrast(white) >= MIN_TEXT_CONTRAST);
        assert!(text.l < gold.l && (text.h - gold.h).abs() < 1e-9);
        let navy = oklch("navy");
        assert_eq!(navy.readable_on(white, MIN_TEXT_CONTRAST), navy);
        let on_black = navy.readable_on(oklch("black"), MIN_TEXT_CONTRAST);
        assert!(
            on_black.contrast(oklch("black")) >= MIN_TEXT_CONTRAST
                && on_black.l > navy.l
        );
    }

    #[test]
    fn low_contrast_overrides_warn_but_good_ones_do_not() {
        let black = oklch("black");
        let problems = |stroke: &str, fill: Option<&str>| {
            swatch(stroke, fill).unwrap().problems(stroke, black)
        };
        assert!(problems("teal", None).is_empty());
        assert!(
            problems("gold", None).is_empty(),
            "a derived fill never warns"
        );
        assert!(problems("blue", Some("blue(95%)")).is_empty());
        assert!(problems("#2563eb", Some("#dbeafe")).is_empty());
        let gold = problems("gold", Some("lightyellow"));
        assert_eq!(gold.len(), 1, "{gold:?}");
        assert!(gold[0].contains("try `gold("), "{gold:?}");
        let fix = gold[0].split("try `").nth(1).unwrap().trim_end_matches('`');
        assert!(problems(fix, Some("lightyellow")).is_empty(), "{fix}");
        let dark = problems("navy", Some("midnightblue"));
        assert_eq!(dark.len(), 2, "{dark:?}");
        assert!(dark[1].contains("text #000000 on the fill"));
        let lighter =
            dark[0].split("try `").nth(1).unwrap().trim_end_matches('`');
        assert_eq!(
            problems(lighter, Some("midnightblue")).len(),
            1,
            "{lighter} fixes the outline"
        );
        assert!(oklch(lighter).l > oklch("navy").l);
    }
}
