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
    for name in ["p1-sequence", "p1-inline-tags", "p1-placements", "harbor-architecture"] {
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
        assert_eq!(out.stdout, [expected, b"\n".to_vec()].concat(), "sloppiness {level}");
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
