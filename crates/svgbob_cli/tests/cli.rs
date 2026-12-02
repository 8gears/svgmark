use std::path::PathBuf;
use std::process::{Command, Output};

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/colors")
}

fn svgmark(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_svgmark"))
        .args(args)
        .output()
        .expect("run svgmark")
}

fn example(name: &str) -> String {
    examples().join(name).to_string_lossy().into_owned()
}

#[test]
fn output_matches_committed_examples() {
    for name in [
        "p1-sequence",
        "p1-inline-tags",
        "p1-placements",
        "harbor-architecture",
    ] {
        let out = svgmark(&[&example(&format!("{name}.bob"))]);
        assert!(out.status.success(), "{name}");
        let expected = std::fs::read(examples().join(format!("{name}.svg"))).unwrap();
        // stdout mode appends a newline that -o does not
        assert_eq!(out.stdout, [expected, b"\n".to_vec()].concat(), "{name}");
    }
}

#[test]
fn sloppiness_output_matches_committed_examples() {
    for level in ["1", "2"] {
        let out = svgmark(&[&example("p1-sequence.bob"), "--sloppiness", level]);
        let expected =
            std::fs::read(examples().join(format!("p1-sequence-sloppiness{level}.svg"))).unwrap();
        assert_eq!(
            out.stdout,
            [expected, b"\n".to_vec()].concat(),
            "sloppiness {level}"
        );
    }
}

#[test]
fn strict_fails_only_on_warnings() {
    let clean = svgmark(&[&example("p1-sequence.bob"), "--strict"]);
    assert_eq!(clean.status.code(), Some(0));

    let warned = svgmark(&[&example("p1-placements.bob"), "--strict"]);
    assert_eq!(warned.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&warned.stderr).starts_with("svgmark: tag"));
    assert!(!warned.stdout.is_empty(), "svg is still written");

    let lenient = svgmark(&[&example("p1-placements.bob")]);
    assert_eq!(lenient.status.code(), Some(0));
}

#[test]
fn check_writes_nothing() {
    let warned = svgmark(&[&example("p1-placements.bob"), "--check"]);
    assert_eq!(warned.status.code(), Some(3));
    assert!(warned.stdout.is_empty());

    let clean = svgmark(&[&example("p1-sequence.bob"), "--check"]);
    assert_eq!(clean.status.code(), Some(0));
    assert!(clean.stdout.is_empty());
}

#[test]
fn version_uses_binary_name() {
    let out = svgmark(&["--version"]);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("svgmark {}", env!("CARGO_PKG_VERSION"))
    );
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("svgmark-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn output_extension_picks_the_format() {
    let magic: [(&str, &[u8]); 5] = [
        ("png", b"\x89PNG"),
        ("jpg", b"\xff\xd8\xff"),
        ("jpeg", b"\xff\xd8\xff"),
        ("webp", b"RIFF"),
        ("svg", b"<svg"),
    ];
    for (ext, head) in magic {
        let out = tmp(&format!("seq.{ext}"));
        let run = svgmark(&[&example("p1-sequence.bob"), "-o", out.to_str().unwrap()]);
        assert!(
            run.status.success(),
            "{ext}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(std::fs::read(&out).unwrap().starts_with(head), "{ext}");
    }
}

#[test]
fn format_flag_overrides_the_extension_and_stdout() {
    let out = tmp("forced.svg");
    let run = svgmark(&[
        &example("p1-sequence.bob"),
        "--format",
        "png",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(run.status.success());
    assert!(std::fs::read(&out).unwrap().starts_with(b"\x89PNG"));

    let piped = svgmark(&[&example("p1-sequence.bob"), "--format", "webp"]);
    assert!(piped.stdout.starts_with(b"RIFF"));

    let bad = svgmark(&[&example("p1-sequence.bob"), "--format", "pdf"]);
    assert_eq!(bad.status.code(), Some(2), "clap rejects the value");
}

#[test]
fn raster_scale_scales_the_image() {
    let size = |scale: &str| {
        let out = svgmark(&[
            &example("p1-sequence.bob"),
            "--format",
            "png",
            "--raster-scale",
            scale,
        ]);
        let png = out.stdout;
        let be = |r: std::ops::Range<usize>| u32::from_be_bytes(png[r].try_into().unwrap());
        (be(16..20), be(20..24))
    };
    let (w1, h1) = size("1");
    assert_eq!(size("2"), (w1 * 2, h1 * 2));
}

#[test]
fn bundled_excalifont_is_embedded_by_name() {
    let out = svgmark(&[&example("p1-sequence.bob"), "--embed-font", "excalifont"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("font/woff2;base64,d09GMg"));
}

#[test]
fn service_conflicts_with_conversion_flags() {
    let out = svgmark(&["--service", &example("p1-sequence.bob")]);
    assert_eq!(out.status.code(), Some(2));
    let port_alone = svgmark(&["--port", "3000"]);
    assert_eq!(port_alone.status.code(), Some(2));
}

#[test]
fn strict_writes_the_image_and_prints_each_warning_once() {
    let out = tmp("strict.png");
    let bob = "+--+\n|  |{a}+--+\n+--+   |  |\n       +--+\n\n# Legend:\na = red\n";
    let run = svgmark(&["-s", bob, "--strict", "-o", out.to_str().unwrap()]);
    assert_eq!(run.status.code(), Some(3));
    assert!(std::fs::read(&out).unwrap().starts_with(b"\x89PNG"));
    let stderr = String::from_utf8_lossy(&run.stderr);
    let warnings: Vec<&str> = stderr
        .lines()
        .filter(|l| l.starts_with("svgmark: "))
        .collect();
    assert_eq!(warnings.len(), 1, "{stderr}");
    assert!(warnings[0].contains("touches"), "{stderr}");
}

#[test]
fn animate_flag() {
    let out = svgmark(&["-s", "+--+\\n|  |-->\\n+--+", "--animate", "draw 2s"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("@keyframes bob-draw"));
    let bad = svgmark(&["-s", "o-->", "--animate", "wobble"]);
    assert!(!bad.status.success());
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(err.contains("unknown animation \"wobble\""), "{err}");
}
