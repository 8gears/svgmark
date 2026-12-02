//! Times one render of a generated pathological diagram, to pick the service limits.
//! `cargo run --release -p svgmark --example stress -- <case> <n>`; run it under
//! `/usr/bin/time -l` (macOS) or `-v` (Linux) for peak RSS.
use std::time::Instant;

const LEGEND: &str = "\n# Legend:\na = #059669\n";

fn boxes(rows: usize, cols: usize, tag: bool) -> String {
    let mut out = String::new();
    for _ in 0..rows {
        out += &"+-----+ ".repeat(cols);
        out += "\n";
        out += &(if tag { "| {a} | " } else { "|     | " }).repeat(cols);
        out += "\n";
        out += &"+-----+ ".repeat(cols);
        out += "\n";
    }
    out + LEGEND
}

fn nested(n: usize) -> String {
    let size = 2 * n + 3;
    let mut grid = vec![vec![' '; 2 * size]; size];
    for k in 0..n {
        let (lo, hi) = (k, size - 1 - k);
        grid[lo][2 * lo..=2 * hi].fill('-');
        grid[hi][2 * lo..=2 * hi].fill('-');
        for row in grid.iter_mut().take(hi).skip(lo + 1) {
            row[2 * lo] = '|';
            row[2 * hi] = '|';
        }
        for (y, x) in [(lo, 2 * lo), (lo, 2 * hi), (hi, 2 * lo), (hi, 2 * hi)] {
            grid[y][x] = '+';
        }
    }
    let mid = size / 2;
    grid[mid][size - 1..size + 2].copy_from_slice(&['{', 'a', '}']);
    let body: Vec<String> = grid.into_iter().map(|r| r.into_iter().collect()).collect();
    format!("{}\n{LEGEND}", body.join("\n"))
}

fn tags_in_one_box(n: usize, width: usize) -> String {
    let mut out = format!("+{}+\n", "-".repeat(width));
    for i in 0..n {
        let pad = (i * 7) % (width - 4);
        out += &format!(
            "|{}{{a}}{}|\n",
            " ".repeat(pad),
            " ".repeat(width - 3 - pad)
        );
    }
    out + &format!("+{}+\n", "-".repeat(width)) + LEGEND
}

/// One tag in a container holding n x n small boxes, each a hole its region has to punch.
/// `gap` blank cells between boxes spread them over a larger area.
fn holes(n: usize, gap: usize) -> String {
    let pitch = 8 + gap;
    let width = pitch * n + 2;
    let blank = format!("|{}|\n", " ".repeat(width));
    let mut out = format!(
        "+{}+\n| {{a}}{}|\n",
        "-".repeat(width),
        " ".repeat(width - 4)
    );
    for _ in 0..n {
        out += &blank.repeat(1 + gap / 4);
        for row in ["+-----+", "|     |", "+-----+"] {
            let cells = format!("{row:pitch$}").repeat(n);
            out += &format!("| {cells:w$}|\n", w = width - 1);
        }
    }
    out + &format!("+{}+\n", "-".repeat(width)) + LEGEND
}

fn dense(n: usize) -> String {
    (0..n)
        .map(|i| {
            "+-|/\\*o.'"
                .chars()
                .cycle()
                .skip(i)
                .take(80)
                .collect::<String>()
                + "\n"
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: usize = args[2].parse().unwrap();
    let input = match args[1].as_str() {
        "line" => "-".repeat(n),
        "mixed_line" => "+--+ |a| <-> ".repeat(n / 13),
        "text_line" => "hello world ".repeat(n / 12),
        "tags_line" => "--{a}--".repeat(n / 7) + LEGEND,
        "boxes" => boxes(n, n, false),
        "boxes_tagged" => boxes(n, n, true),
        "nested" => nested(n),
        "tags_box" => tags_in_one_box(
            n,
            std::env::var("STRESS_WIDTH").map_or(60, |w| w.parse().unwrap()),
        ),
        "dense" => dense(n),
        "holes" => holes(
            n,
            std::env::var("STRESS_GAP").map_or(1, |g| g.parse().unwrap()),
        ),
        "file" => std::fs::read_to_string(std::env::var("STRESS_FILE").unwrap())
            .unwrap()
            .repeat(n),
        other => panic!("unknown case {other}"),
    };
    let start = Instant::now();
    let cb = svgmark_core::CellBuffer::from(input.as_str());
    let warnings = cb.warnings().len();
    let (node, _, _): (svgmark_core::Node<()>, f32, f32) =
        cb.get_node_with_size(&svgmark_core::Settings::default());
    let mut svg = String::new();
    node.render(&mut svg).unwrap();
    let rows = input.lines().count();
    let cols = input.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    println!(
        "{} n={} bytes={} rows={} cols={} tags={} warnings={} svg={} ms={}",
        args[1],
        n,
        input.len(),
        rows,
        cols,
        input.matches('{').count(),
        warnings,
        svg.len(),
        start.elapsed().as_millis()
    );
}
