//! Render timing over the repo's .bob files and synthetic grids.
//!
//! cargo run --release -p svgmark-core --example bench                 # median times
//! cargo run --release -p svgmark-core --example bench -- --dump DIR   # write every svg to DIR
//! cargo run --release -p svgmark-core --example bench -- --only harbor --iters 200
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use svgmark_core::{Settings, Style};

struct Input {
    name: String,
    bob: String,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bob_files() -> Vec<PathBuf> {
    let root = repo_root();
    let mut files = vec![];
    for dir in ["crates/svgbob/test_data", "examples/colors"] {
        for entry in fs::read_dir(root.join(dir)).expect("read dir") {
            let path = entry.expect("entry").path();
            if path.extension().map_or(false, |e| e == "bob") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Blank out `{tag}`s with spaces of the same width and drop the legend, so the
/// same drawing renders through the base pipeline only.
fn strip_tags(bob: &str) -> String {
    let mut out = String::new();
    for line in bob.lines() {
        if line.trim_start().starts_with("# Legend") {
            break;
        }
        let mut chars = line.chars().peekable();
        let mut buf = String::new();
        while let Some(c) = chars.next() {
            if c != '{' {
                buf.push(c);
                continue;
            }
            let mut tag = String::new();
            let mut closed = false;
            while let Some(&n) = chars.peek() {
                chars.next();
                if n == '}' {
                    closed = true;
                    break;
                }
                tag.push(n);
            }
            let is_tag = closed
                && !tag.is_empty()
                && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == ',' || c == '_' || c == '-');
            if is_tag {
                buf.push_str(&" ".repeat(tag.chars().count() + 2));
            } else {
                buf.push('{');
                buf.push_str(&tag);
                if closed {
                    buf.push('}');
                }
            }
        }
        out.push_str(&buf);
        out.push('\n');
    }
    out
}

/// A `cols` x `rows` grid of boxes joined by horizontal and vertical lines, so the
/// whole drawing is one connected span. With `colored`, each box carries a tag.
fn grid(cols: usize, rows: usize, colored: bool) -> String {
    const W: usize = 10;
    const GAP: usize = 4;
    let mut lines = vec![];
    for r in 0..rows {
        let mut top = String::new();
        let mut mid = String::new();
        let mut bot = String::new();
        for c in 0..cols {
            let link = c + 1 < cols;
            top.push('+');
            top.push_str(&"-".repeat(W - 2));
            top.push('+');
            top.push_str(&" ".repeat(GAP));
            let label = if colored {
                format!("n{:<3}{{{}}}", (r * cols + c) % 1000, ["a", "b", "c"][(r + c) % 3])
            } else {
                format!("n{:<6}", (r * cols + c) % 1000)
            };
            mid.push('|');
            mid.push_str(&format!("{:<w$}", label, w = W - 2));
            mid.push('|');
            mid.push_str(if link { "----" } else { "    " });
            bot.push('+');
            bot.push_str(&"-".repeat((W - 2) / 2));
            bot.push('+');
            bot.push_str(&"-".repeat(W - 2 - (W - 2) / 2 - 1));
            bot.push('+');
            bot.push_str(&" ".repeat(GAP));
        }
        lines.push(top);
        lines.push(mid);
        lines.push(bot);
        if r + 1 < rows {
            let mut conn = String::new();
            for _ in 0..cols {
                conn.push_str(&" ".repeat((W - 2) / 2 + 1));
                conn.push('|');
                conn.push_str(&" ".repeat(W - (W - 2) / 2 - 2 + GAP));
            }
            lines.push(conn);
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    if colored {
        out.push_str("\n# Legend:\na = #2563eb/#dbeafe\nb = #059669\nc = #d97706/#fef3c7\n");
    }
    out
}

/// `cols` x `rows` small pills drawn against each other, so the whole drawing is one
/// span full of end caps. 40 x 12 is 4,800 characters in 240 x 36 cells.
fn touching_pills(cols: usize, rows: usize) -> String {
    let mut out = String::new();
    for _ in 0..rows {
        for line in [" .--. ", "(    )", " '--' "] {
            out.push_str(&line.repeat(cols));
            out.push('\n');
        }
    }
    out
}

fn inputs() -> Vec<Input> {
    let mut v = vec![];
    for path in bob_files() {
        let bob = fs::read_to_string(&path).expect("read bob");
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        let has_tags = bob.contains("# Legend");
        if has_tags {
            v.push(Input {
                name: format!("{stem}.nocolor"),
                bob: strip_tags(&bob),
            });
        }
        v.push(Input { name: stem, bob });
    }
    for (cols, rows) in [(8, 13), (16, 25), (16, 51)] {
        for colored in [false, true] {
            let bob = grid(cols, rows, colored);
            let width = bob.lines().map(|l| l.chars().count()).max().unwrap_or(0);
            let height = bob.lines().take_while(|l| !l.is_empty()).count();
            v.push(Input {
                name: format!(
                    "grid{}x{}{}",
                    width,
                    height,
                    if colored { ".color" } else { "" }
                ),
                bob,
            });
        }
    }
    v.push(Input {
        name: "pills240x36".to_string(),
        bob: touching_pills(40, 12),
    });
    v
}

fn settings(style: Style) -> Settings {
    Settings {
        style: Some(style),
        ..Settings::default()
    }
}

fn median(mut d: Vec<Duration>) -> Duration {
    d.sort();
    d[d.len() / 2]
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let arg = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let dump = arg("--dump").map(PathBuf::from);
    let only = arg("--only");
    let fixed_iters: Option<usize> = arg("--iters").map(|n| n.parse().expect("--iters N"));
    let budget = Duration::from_millis(arg("--budget-ms").map_or(1500, |n| n.parse().expect("ms")));

    let inputs: Vec<Input> = inputs()
        .into_iter()
        .filter(|i| only.as_ref().map_or(true, |o| i.name.contains(o.as_str())))
        .collect();

    if let Some(dir) = dump {
        fs::create_dir_all(&dir).expect("create dump dir");
        for input in &inputs {
            for s in [Style::Precise, Style::Sketch] {
                let svg = svgmark_core::to_svg_with_settings(&input.bob, &settings(s));
                fs::write(dir.join(format!("{}.{}.svg", input.name, s)), svg).expect("write");
            }
            fs::write(dir.join(format!("{}.compressed.svg", input.name)), svgmark_core::to_svg_string_compressed(&input.bob))
                .expect("write");
        }
        return;
    }

    println!("{:<32} {:>8} {:>12} {:>12} {:>6}", "input", "bytes", "precise", "sketch", "iters");
    for input in &inputs {
        let mut cols = vec![];
        let mut ran = 0;
        for s in [Style::Precise, Style::Sketch] {
            let settings = settings(s);
            let mut times = vec![];
            let started = Instant::now();
            loop {
                let t = Instant::now();
                let svg = svgmark_core::to_svg_with_settings(&input.bob, &settings);
                times.push(t.elapsed());
                std::hint::black_box(svg);
                let enough = match fixed_iters {
                    Some(n) => times.len() >= n,
                    None => times.len() >= 5 && (started.elapsed() > budget || times.len() >= 100),
                };
                if enough {
                    break;
                }
            }
            ran = times.len();
            cols.push(median(times));
        }
        println!(
            "{:<32} {:>8} {:>10.2}ms {:>10.2}ms {:>6}",
            input.name,
            input.bob.len(),
            cols[0].as_secs_f64() * 1e3,
            cols[1].as_secs_f64() * 1e3,
            ran
        );
    }
}
