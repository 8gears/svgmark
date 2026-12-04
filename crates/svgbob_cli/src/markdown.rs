//! `svgmark md`: renders the svgmark diagrams in a Markdown file and puts each image after
//! its source. The source stays in the file, hidden in an HTML comment:
//!
//! ````markdown
//! <!--
//! ```svgmark
//! .---.    .---.
//! | a |--->| b |
//! '---'    '---'
//! ```
//! -->
//! ![diagram](doc-1.svg)
//! ````
//!
//! A fence that is not in a comment yet is put in one. The image line after the comment is
//! the generated one; it is replaced on every run, so running twice changes nothing.

use crate::output;
use crate::service::encoding;
use svgmark_core::Settings;

/// How the image of a diagram is attached under its source.
#[derive(Debug, Clone, PartialEq)]
pub enum Embed {
    /// an svg file next to the Markdown file, linked as an image
    File,
    /// the svg itself, as an HTML block
    Inline,
    /// a link to a kroki-compatible service: this base, then the encoded diagram
    Url(String),
}

/// A Markdown file with its diagrams rendered.
#[derive(Debug, Default)]
pub struct Rendered {
    pub text: String,
    /// for `Embed::File`: the name of each image and its svg
    pub files: Vec<(String, String)>,
    /// the line of the diagram's fence, from 1, and the warning
    pub warnings: Vec<(usize, String)>,
}

const LANGUAGES: [&str; 2] = ["svgmark", "svgbob"];
const DEFAULT_ALT: &str = "diagram";
// `-->` in a diagram would close the comment around it; with an en dash in the middle it
// does not, and it turns back into `-->` before the diagram is rendered
const COMMENT_CLOSE: &str = "-->";
const ESCAPED_CLOSE: &str = "-\u{2013}>";

/// `stem` names the image files: `stem-1.svg`, `stem-2.svg`, … in the order of the diagrams.
pub fn render(markdown: &str, stem: &str, embed: &Embed, settings: &Settings) -> Rendered {
    let lines: Vec<&str> = markdown.split_inclusive('\n').collect();
    let mut out = Rendered::default();
    let mut number = 0;
    let mut i = 0;
    while i < lines.len() {
        let Some(block) = Block::at(&lines, i) else {
            match fence(lines[i]) {
                Some(open) => {
                    // a code block that is not a diagram, such as an example of one, stays as is
                    let end = (i + 1..lines.len())
                        .find(|k| closes(lines[*k], open))
                        .map_or(lines.len(), |k| k + 1);
                    out.text.extend(lines[i..end].iter().copied());
                    i = end;
                }
                None => {
                    out.text.push_str(lines[i]);
                    i += 1;
                }
            }
            continue;
        };
        number += 1;
        let source = block.body.replace(ESCAPED_CLOSE, COMMENT_CLOSE);
        let (svg, warnings, _) = output::svg(&source, settings);
        out.warnings
            .extend(warnings.into_iter().map(|w| (block.fence_line + 1, w)));

        out.text.push_str("<!--\n");
        out.text.push_str(block.open.trim());
        out.text.push('\n');
        out.text
            .push_str(&block.body.replace(COMMENT_CLOSE, ESCAPED_CLOSE));
        out.text.push_str("```\n");
        out.text.push_str(&block.trailer);
        let alt = block.alt.as_deref().unwrap_or(DEFAULT_ALT);
        match embed {
            Embed::File => {
                let name = format!("{stem}-{number}.svg");
                out.text.push_str(&format!("![{alt}]({name})\n"));
                out.files.push((name, svg));
            }
            Embed::Url(base) => {
                let base = base.trim_end_matches('/');
                out.text
                    .push_str(&format!("![{alt}]({base}/{})\n", encoding::encode(&source)));
            }
            Embed::Inline => {
                // a blank line would end the HTML block in the middle of the svg
                for line in svg.lines().filter(|l| !l.trim().is_empty()) {
                    out.text.push_str(line);
                    out.text.push('\n');
                }
            }
        }
        i = block.end;
    }
    out
}

/// A diagram and what was generated for it, over the lines `start..end`.
struct Block<'a> {
    /// the fence's opening line, as written: ```svgmark
    open: &'a str,
    fence_line: usize,
    /// the diagram's lines, each with its line end
    body: String,
    /// the rest of the comment after the closing fence, up to and with `-->`
    trailer: String,
    /// the alt text of the image generated last time
    alt: Option<String>,
    end: usize,
}

impl<'a> Block<'a> {
    fn at(lines: &[&'a str], start: usize) -> Option<Self> {
        let first = lines[start].trim();
        // the comment opens on the fence's line, `<!-- ```svgmark`, or on the line above it
        let (commented, fence_line, open) = match first.strip_prefix("<!--").map(str::trim) {
            Some("") => (true, start + 1, lines.get(start + 1)?.trim()),
            Some(rest) => (true, start, rest),
            None => (false, start, first),
        };
        if !is_diagram_fence(open) {
            return None;
        }
        let close =
            (fence_line + 1..lines.len()).find(|k| lines[*k].trim_start().starts_with("```"))?;
        let body: String = lines[fence_line + 1..close].concat();
        // what follows the fence inside the comment, such as a note, and the comment's close
        let (trailer, end) = if !commented {
            (format!("{COMMENT_CLOSE}\n"), close + 1)
        } else if lines[close].contains(COMMENT_CLOSE) {
            (format!("{COMMENT_CLOSE}\n"), close + 1)
        } else {
            let k = (close + 1..lines.len()).find(|k| lines[*k].contains(COMMENT_CLOSE))?;
            let mut trailer = lines[close + 1..=k].concat();
            if !trailer.ends_with('\n') {
                trailer.push('\n');
            }
            (trailer, k + 1)
        };
        let (alt, end) = generated(lines, end);
        Some(Block {
            open,
            fence_line,
            body,
            trailer,
            alt,
            end,
        })
    }
}

/// What the last run put after a diagram, from `start`: an image line or an inline svg.
/// Returns its alt text and the line after it; nothing generated is `start`.
fn generated(lines: &[&str], start: usize) -> (Option<String>, usize) {
    let Some(line) = lines.get(start).map(|l| l.trim()) else {
        return (None, start);
    };
    if let Some(rest) = line.strip_prefix("![") {
        if let Some((alt, link)) = rest.split_once("](") {
            if link.ends_with(')') {
                return (Some(alt.to_string()), start + 1);
            }
        }
    }
    if line.starts_with("<svg") {
        if let Some(k) = (start..lines.len()).find(|k| lines[*k].contains("</svg>")) {
            return (None, k + 1);
        }
    }
    (None, start)
}

fn is_diagram_fence(line: &str) -> bool {
    line.strip_prefix("```")
        .and_then(|info| info.split_whitespace().next())
        .is_some_and(|lang| LANGUAGES.iter().any(|l| lang.eq_ignore_ascii_case(l)))
}

/// the fence that opens a code block: three or more backticks or tildes
fn fence(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let c = line.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let run = &line[..line.find(|x| x != c).unwrap_or(line.len())];
    (run.len() >= 3).then_some(run)
}

/// whether `line` closes the block `open` opened: the same character at least as often,
/// and nothing after it
fn closes(line: &str, open: &str) -> bool {
    fence(line).is_some_and(|run| run.starts_with(&open[..1]) && run.len() >= open.len())
        && line.trim().trim_start_matches(&open[..1]).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(md: &str, embed: &Embed) -> Rendered {
        render(md, "doc", embed, &Settings::default())
    }

    const ARROW: &str = "```svgmark\n.---.    .---.\n| a |--->| b |\n'---'    '---'\n```\n";

    #[test]
    fn a_bare_diagram_goes_in_a_comment_with_its_image_after_it() {
        let out = run(&format!("# Doc\n\n{ARROW}\nend\n"), &Embed::File);
        assert_eq!(
            out.text,
            "# Doc\n\n<!--\n```svgmark\n.---.    .---.\n| a |--\u{2013}>| b |\n'---'    '---'\n```\n-->\n![diagram](doc-1.svg)\n\nend\n"
        );
        assert_eq!(out.files.len(), 1);
        assert_eq!(out.files[0].0, "doc-1.svg");
        assert!(out.files[0].1.starts_with("<svg"));
        // the escaped arrow renders as the arrow it stands for
        assert_eq!(
            out.files[0].1,
            crate::output::svg(&ARROW[11..ARROW.len() - 4], &Settings::default()).0
        );
    }

    #[test]
    fn running_again_changes_nothing() {
        for embed in [
            Embed::File,
            Embed::Inline,
            Embed::Url("https://kroki.io/svgbob/svg/".into()),
        ] {
            let once = run(&format!("{ARROW}text\n{ARROW}"), &embed).text;
            assert_eq!(run(&once, &embed).text, once, "{embed:?}");
        }
    }

    #[test]
    fn notes_alt_text_and_other_code_blocks_are_kept() {
        let md = "<!-- \n```SVGBob\n| a |\n```\nkeep this note\n-->\n![Architecture](https://kroki.io/svgbob/svg/abc)\n\n````markdown\n```svgmark\n| x |\n```\n````\n";
        let out = run(md, &Embed::File);
        assert_eq!(
            out.text,
            "<!--\n```SVGBob\n| a |\n```\nkeep this note\n-->\n![Architecture](doc-1.svg)\n\n````markdown\n```svgmark\n| x |\n```\n````\n"
        );
        assert_eq!(out.files.len(), 1);
    }

    #[test]
    fn a_url_or_an_inline_svg_in_place_of_a_file() {
        let url = run(ARROW, &Embed::Url("https://kroki.io/svgbob/svg/".into()));
        let source = ".---.    .---.\n| a |--->| b |\n'---'    '---'\n";
        assert!(url.text.ends_with(&format!(
            "![diagram](https://kroki.io/svgbob/svg/{})\n",
            encoding::encode(source)
        )));
        assert!(url.files.is_empty());
        let inline = run(ARROW, &Embed::Inline);
        let svg = &inline.text[inline.text.find("<svg").unwrap()..];
        assert!(
            svg.trim_end().ends_with("</svg>") && !svg.contains("\n\n"),
            "{svg}"
        );
    }

    #[test]
    fn warnings_carry_the_line_of_their_diagram() {
        let out = run("text\n\n```svgmark\n| {x} |\n```\n", &Embed::File);
        assert_eq!(
            out.warnings.first().map(|w| w.0),
            Some(3),
            "{:?}",
            out.warnings
        );
    }
}
