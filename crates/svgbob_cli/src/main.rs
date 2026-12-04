use clap::{Args, Parser, Subcommand, ValueEnum};
use std::error::Error;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::exit;
use svgmark::markdown::{self, Embed};
use svgmark::output::{self, Format};
use svgmark::service;
use svgmark_core::{Animation, Settings, Style, EXCALIFONT};

/// Exit code when --strict or --check is set and the input produced warnings.
const EXIT_WARNINGS: i32 = 3;

/// svgmark converts ASCII diagrams to SVG, PNG, JPEG or WebP
#[derive(Parser)]
#[command(
    name = "svgmark",
    version,
    about,
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    #[command(flatten)]
    convert: ConvertArgs,

    #[command(flatten)]
    service: ServiceArgs,
}

#[derive(Args)]
struct ServiceArgs {
    /// run the kroki-compatible HTTP service instead of converting
    #[arg(long, conflicts_with_all = ["input", "output", "check", "strict", "format"])]
    service: bool,

    /// port of the service [env: PORT, default: 3000]
    #[arg(long, requires = "service")]
    port: Option<u16>,

    /// address the service listens on [env: BIND, default: 0.0.0.0]
    #[arg(long, requires = "service")]
    bind: Option<IpAddr>,
}

#[derive(Args)]
struct ConvertArgs {
    /// svgmark text file or inline string to parse [default: STDIN]
    input: Option<String>,

    /// parse an inline string
    #[arg(short = 's')]
    inline: bool,

    /// where to write the output; its extension picks the format [default: STDOUT]
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// output format: svg, png, jpeg (jpg) or webp [default: from the -o extension, else svg]
    #[arg(long)]
    format: Option<Format>,

    /// size of png, jpeg and webp output as a multiple of the svg's size
    #[arg(long, default_value_t = 1.0)]
    raster_scale: f32,

    /// backdrop background will be filled with this color (default: 'white')
    #[arg(long)]
    background: Option<String>,

    /// solid shapes will be filled with this color (default: 'black')
    #[arg(long)]
    fill_color: Option<String>,

    /// text will be rendered with this font (default: the legend's `font:`, else the style's font)
    #[arg(long)]
    font_family: Option<String>,

    /// embed this font file (ttf, otf, woff, woff2) in the svg and use it for the text;
    /// `excalifont` embeds the bundled Excalifont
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

    /// precise, sketch (hand-drawn, Excalifont embedded) or comic (looser, Comic Sans)
    /// [default: the legend's `style:`, else precise]
    #[arg(long, value_parser = style_parser())]
    style: Option<Style>,

    /// scale the entire svg (dimensions, font size, stroke width) by this factor (default: 1)
    #[arg(long)]
    scale: Option<f32>,

    /// animate the svg. Looping, on the arrows: flow (dashes march to the head), draw (each
    /// arrow draws itself), pulse (arrows fade out and in); an arrow with two heads moves back
    /// and forth. Once, the whole diagram: reveal. Each takes a duration, such as `draw 3s`; `draw 3s once` draws one time and stays.
    /// png, jpeg and webp ignore it
    #[arg(long, value_name = "none|flow|draw|pulse|reveal [Ns]")]
    animate: Option<Animation>,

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
    /// Render the ```svgmark diagrams in Markdown files and put each image under its source,
    /// which is kept in an HTML comment.
    Md(MdArgs),
}

#[derive(Args)]
struct MdArgs {
    /// the Markdown files to update
    #[arg(required = true)]
    files: Vec<PathBuf>,

    /// how each image is attached: an svg file next to the Markdown file, the svg inline
    /// (GitHub does not show inline svg), or a link to a kroki-compatible service
    /// [default: url with --url, else file]
    #[arg(long)]
    embed: Option<EmbedKind>,

    /// the service's base for --embed url, the diagram encoded after it, as kroki does:
    /// https://kroki.io/svgbob/svg
    #[arg(long)]
    url: Option<String>,

    /// precise, sketch or comic [default: each diagram's legend `style:`, else precise]
    #[arg(long, value_parser = style_parser())]
    style: Option<Style>,

    /// animate the images, as --animate [default: each diagram's legend `animate:`]
    #[arg(long, value_name = "none|flow|draw|pulse|reveal [Ns]")]
    animate: Option<Animation>,

    /// change nothing; exit with code 3 if a file is not up to date or a diagram warns
    #[arg(long)]
    check: bool,

    /// exit with code 3 if a diagram produced warnings (the files are still written)
    #[arg(long)]
    strict: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum EmbedKind {
    File,
    Inline,
    Url,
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
    // the service runs each render as `svgmark --render-worker`, see service::worker
    if std::env::args().nth(1).as_deref() == Some(service::worker::FLAG) {
        exit(service::worker::main());
    }
    let cli = Cli::parse();
    if cli.service.service {
        exit(run_service(&cli.service));
    }
    let code = match cli.command {
        Some(Command::Build(args)) => match build(&args) {
            Ok(warned) if warned && args.strict => EXIT_WARNINGS,
            Ok(_) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        },
        Some(Command::Md(args)) => update_markdown(&args),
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

    if args.check {
        let warned = print_warnings(&svgmark_core::color_warnings(&bob), None);
        return if warned { EXIT_WARNINGS } else { 0 };
    }

    let format = args
        .format
        .or_else(|| args.output.as_deref().and_then(Format::from_path))
        .unwrap_or(Format::Svg);
    let (svg, warnings, settings) = output::svg(&bob, &output::still(&settings, format));
    let warned = print_warnings(&warnings, None);
    let bytes = match format {
        Format::Svg => svg.into_bytes(),
        _ => match output::rasterize(&svg, &settings, format, args.raster_scale, None) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        },
    };
    if let Some(file) = &args.output {
        if let Err(e) = fs::write(file, &bytes) {
            eprintln!("Failed to write to output file {}: {}", file.display(), e);
            return 2;
        }
    } else if format == Format::Svg {
        println!("{}", String::from_utf8_lossy(&bytes));
    } else if io::stdout().is_terminal() {
        eprintln!(
            "refusing to write {} to a terminal, use -o or a pipe",
            format.name()
        );
        return 1;
    } else if let Err(e) = io::stdout().write_all(&bytes) {
        eprintln!("Failed to write STDOUT: {e}");
        return 2;
    }

    if warned && args.strict {
        EXIT_WARNINGS
    } else {
        0
    }
}

fn run_service(args: &ServiceArgs) -> i32 {
    let mut config = match service::config::Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    if let Some(port) = args.port {
        config.port = port;
    }
    if let Some(bind) = args.bind {
        config.bind = bind;
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    match runtime.map(|rt| rt.block_on(service::serve(config))) {
        Ok(Ok(())) => 0,
        Ok(Err(e)) | Err(e) => {
            eprintln!("svgmark --service: {e}");
            1
        }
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
        Some(file) => {
            fs::read_to_string(file).map_err(|e| format!("Failed to open input file {file}: {e}"))
        }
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
    settings.font_family = args.font_family.clone();
    settings.style = args.style;
    if let Some(file) = &args.embed_font {
        let bundled = !file.exists() && file.as_os_str().eq_ignore_ascii_case("excalifont");
        let font = if bundled {
            EXCALIFONT.to_vec()
        } else {
            fs::read(file)
                .map_err(|e| format!("Failed to read font file {}: {}", file.display(), e))?
        };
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
    if let Some(v) = args.scale {
        settings.scale *= v;
    }
    if let Some(v) = args.animate {
        settings.animation = Some(v);
    }
    Ok(settings)
}

fn style_parser() -> impl clap::builder::TypedValueParser<Value = Style> {
    use clap::builder::TypedValueParser;
    clap::builder::PossibleValuesParser::new(Style::ALL.map(Style::name))
        .map(|name| name.parse::<Style>().expect("a possible value"))
}

fn print_warnings(warnings: &[String], file: Option<&Path>) -> bool {
    for warning in warnings {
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
    let (svg, warnings, _) = output::svg(&bob, &Settings::default());
    let warned = print_warnings(&warnings, Some(input));
    fs::write(output, &svg)?;
    Ok(warned)
}

/// `svgmark md`: renders the diagrams in each Markdown file and writes what changed.
fn update_markdown(args: &MdArgs) -> i32 {
    let embed = match (args.embed, &args.url) {
        (Some(EmbedKind::Url) | None, Some(url)) => Embed::Url(url.clone()),
        (Some(EmbedKind::Url), None) => {
            eprintln!("--embed url needs --url, such as https://kroki.io/svgbob/svg");
            return 1;
        }
        (Some(_), Some(_)) => {
            eprintln!("--url is only for --embed url");
            return 1;
        }
        (Some(EmbedKind::Inline), None) => Embed::Inline,
        (Some(EmbedKind::File) | None, None) => Embed::File,
    };
    let settings = Settings {
        style: args.style,
        animation: args.animate,
        ..Settings::default()
    };
    let (mut warned, mut stale, mut failed) = (false, false, false);
    for file in &args.files {
        match update_markdown_file(file, &embed, &settings, args.check) {
            Ok((w, s)) => {
                warned |= w;
                stale |= s;
            }
            Err(e) => {
                eprintln!("svgmark: {}: {e}", file.display());
                failed = true;
            }
        }
    }
    if failed {
        1
    } else if stale || (warned && (args.strict || args.check)) {
        EXIT_WARNINGS
    } else {
        0
    }
}

/// Returns whether a diagram warned and, with `check`, whether the file is out of date.
fn update_markdown_file(
    file: &Path,
    embed: &Embed,
    settings: &Settings,
    check: bool,
) -> Result<(bool, bool), Box<dyn Error>> {
    let text = fs::read_to_string(file)?;
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("diagram");
    let dir = file.parent().unwrap_or(Path::new(""));
    let rendered = markdown::render(&text, stem, embed, settings);
    for (line, warning) in &rendered.warnings {
        eprintln!("svgmark: {}:{line}: {warning}", file.display());
    }
    let mut changed: Vec<PathBuf> = rendered
        .files
        .iter()
        .filter(|(name, svg)| fs::read_to_string(dir.join(name)).ok().as_deref() != Some(svg))
        .map(|(name, _)| dir.join(name))
        .collect();
    if rendered.text != text {
        changed.push(file.to_path_buf());
    }
    for path in &changed {
        if check {
            eprintln!("svgmark: {} is not up to date, run `svgmark md`", path.display());
        } else {
            println!("updated {}", path.display());
        }
    }
    if !check {
        for (name, svg) in &rendered.files {
            fs::write(dir.join(name), svg)?;
        }
        if rendered.text != text {
            fs::write(file, &rendered.text)?;
        }
    }
    Ok((!rendered.warnings.is_empty(), check && !changed.is_empty()))
}
