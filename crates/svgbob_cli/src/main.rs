use clap::{Args, Parser, Subcommand};
use std::error::Error;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::exit;
use svgmark_core::Settings;

/// Exit code when --strict or --check is set and the input produced warnings.
const EXIT_WARNINGS: i32 = 3;

/// svgmark converts ASCII diagrams to SVG
#[derive(Parser)]
#[command(name = "svgmark", version, about, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    #[command(flatten)]
    convert: ConvertArgs,
}

#[derive(Args)]
struct ConvertArgs {
    /// svgmark text file or inline string to parse [default: STDIN]
    input: Option<String>,

    /// parse an inline string
    #[arg(short = 's')]
    inline: bool,

    /// where to write svg output [default: STDOUT]
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// backdrop background will be filled with this color (default: 'white')
    #[arg(long)]
    background: Option<String>,

    /// solid shapes will be filled with this color (default: 'black')
    #[arg(long)]
    fill_color: Option<String>,

    /// text will be rendered with this font (default: 'Iosevka Fixed, monospace', or Excalidraw's fonts with --sloppiness)
    #[arg(long)]
    font_family: Option<String>,

    /// embed this font file (ttf, otf, woff, woff2) in the svg and use it for the text
    #[arg(long)]
    embed_font: Option<PathBuf>,

    /// text will be rendered with this font size (default: 14)
    #[arg(long)]
    font_size: Option<usize>,

    /// stroke width for all lines (default: 2)
    #[arg(long)]
    stroke_width: Option<f32>,

    /// stroke color for all lines (default: 'black')
    #[arg(long)]
    stroke_color: Option<String>,

    /// how hand-drawn the lines look: 0 exact, 1 artist, 2 cartoonist (default: 0)
    #[arg(long)]
    sloppiness: Option<f32>,

    /// scale the entire svg (dimensions, font size, stroke width) by this factor (default: 1)
    #[arg(long)]
    scale: Option<f32>,

    /// exit with code 3 if the input produced warnings (the svg is still written)
    #[arg(long)]
    strict: bool,

    /// only report warnings on stderr, write no svg; exit with code 3 if there are any
    #[arg(long, conflicts_with = "output")]
    check: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Batch convert files to svg.
    Build(BuildArgs),
}

#[derive(Args)]
struct BuildArgs {
    /// set input file pattern like: *.bob or dir/*.bob
    #[arg(short, long, default_value = "*.bob")]
    input: String,

    /// set dir of svg files
    #[arg(short, long)]
    outdir: Option<PathBuf>,

    /// exit with code 3 if any input produced warnings
    #[arg(long)]
    strict: bool,
}

fn main() {
    let cli = Cli::parse();
    let code = match cli.command {
        Some(Command::Build(args)) => match build(&args) {
            Ok(warned) if warned && args.strict => EXIT_WARNINGS,
            Ok(_) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        None => convert(&cli.convert),
    };
    exit(code);
}

fn convert(args: &ConvertArgs) -> i32 {
    let bob = match read_input(args) {
        Ok(bob) => bob,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let settings = match settings(args) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };

    let warned = print_warnings(&bob, None);
    if args.check {
        return if warned { EXIT_WARNINGS } else { 0 };
    }

    let svg = svgmark_core::to_svg_with_settings(&bob, &settings);
    if let Some(file) = &args.output {
        if let Err(e) = fs::write(file, &svg) {
            eprintln!("Failed to write to output file {}: {}", file.display(), e);
            return 2;
        }
    } else {
        println!("{svg}");
    }

    if warned && args.strict {
        EXIT_WARNINGS
    } else {
        0
    }
}

fn read_input(args: &ConvertArgs) -> Result<String, String> {
    if args.inline {
        return args
            .input
            .as_ref()
            .map(|s| s.replace("\\n", "\n"))
            .ok_or_else(|| "-s needs an inline string argument".to_string());
    }
    match &args.input {
        Some(file) => fs::read_to_string(file)
            .map_err(|e| format!("Failed to open input file {file}: {e}")),
        None => {
            let mut bob = String::new();
            io::stdin()
                .read_to_string(&mut bob)
                .map_err(|e| format!("Failed to read STDIN: {e}"))?;
            Ok(bob)
        }
    }
}

fn settings(args: &ConvertArgs) -> Result<Settings, String> {
    let mut settings = Settings::default();
    if let Some(v) = &args.background {
        settings.background = v.clone();
    }
    if let Some(v) = &args.fill_color {
        settings.fill_color = v.clone();
    }
    if let Some(v) = &args.font_family {
        settings.font_family = v.clone();
    }
    if let Some(file) = &args.embed_font {
        let font = fs::read(file).map_err(|e| {
            format!("Failed to read font file {}: {}", file.display(), e)
        })?;
        settings.embedded_font = Some(font);
    }
    if let Some(v) = args.font_size {
        settings.font_size = v;
    }
    if let Some(v) = args.stroke_width {
        settings.stroke_width = v;
    }
    if let Some(v) = &args.stroke_color {
        settings.stroke_color = v.clone();
    }
    if let Some(v) = args.sloppiness {
        settings.sloppiness = v;
        if v > 0.0 && args.font_family.is_none() {
            settings.font_family = Settings::HAND_DRAWN_FONT_FAMILY.to_string();
        }
    }
    if let Some(v) = args.scale {
        settings.scale *= v;
    }
    Ok(settings)
}

fn print_warnings(bob: &str, file: Option<&Path>) -> bool {
    let warnings = svgmark_core::color_warnings(bob);
    for warning in &warnings {
        match file {
            Some(f) => eprintln!("svgmark: {}: {warning}", f.display()),
            None => eprintln!("svgmark: {warning}"),
        }
    }
    !warnings.is_empty()
}

/// Batch convert files to svg: `svgmark build -i inputdir/*.bob -o outdir/`.
/// Returns whether any input produced warnings.
fn build(args: &BuildArgs) -> Result<bool, Box<dyn Error>> {
    let input_path = Path::new(&args.input);
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bob");

    let input_dir = if input_path.is_dir() {
        input_path
    } else {
        match input_path.parent() {
            Some(p) if p.as_os_str().is_empty() => Path::new("."),
            Some(p) => p,
            None => Path::new("."),
        }
    };

    if !input_dir.is_dir() {
        return Err(Box::from(format!(
            "[Error]: No such dir name is {} !",
            input_dir.to_string_lossy()
        )));
    }

    let out_path = match &args.outdir {
        Some(dir) => dir.clone(),
        None => input_dir.to_path_buf(),
    };
    if !out_path.is_dir() {
        fs::create_dir_all(&out_path)?;
    }

    let mut warned = false;
    let mut failed = false;
    for entry in fs::read_dir(input_dir)? {
        let path = entry?.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some(ext) {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|n| n.to_str()) else {
            continue;
        };
        let target = out_path.join(format!("{name}.svg"));
        println!("{} => {}", path.display(), target.display());
        match convert_file(&path, &target) {
            Ok(w) => warned |= w,
            Err(e) => {
                eprintln!("{}: {}", path.display(), e);
                failed = true;
            }
        }
    }
    if failed {
        return Err(Box::from("some files failed to convert"));
    }
    Ok(warned)
}

fn convert_file(input: &Path, output: &Path) -> Result<bool, Box<dyn Error>> {
    let bob = fs::read_to_string(input)?;
    let warned = print_warnings(&bob, Some(input));
    let svg = svgmark_core::to_svg_with_settings(&bob, &Settings::default());
    fs::write(output, &svg)?;
    Ok(warned)
}
