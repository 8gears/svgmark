use svgmark_core::Settings;

#[test]
fn rect1() {
    let bob = r#"
    +----------+
    |          |
    +----------+
    "#;

    let expected = r#"<svg xmlns="http://www.w3.org/2000/svg" width="136" height="80" class="svgbob">
  <rect x="36" y="24" width="88" height="32" class="solid nofill" rx="0"></rect>
</svg>"#;

    let svg = svgmark_core::to_svg_with_settings(bob, &Settings::for_debug());
    println!("{}", svg);
    assert_eq!(expected, svg);
}

#[test]
fn escaped_shape() {
    let bob = r#"
    "+----------+"
    "|          |"
    "+----------+"
    "#;

    let expected = r#"<svg xmlns="http://www.w3.org/2000/svg" width="152" height="80" class="svgbob">
  <text x="88" y="28" text-anchor="middle" textLength="96" >+----------+</text>
  <text x="88" y="44" text-anchor="middle" textLength="96" >|          |</text>
  <text x="88" y="60" text-anchor="middle" textLength="96" >+----------+</text>
</svg>"#;

    let svg = svgmark_core::to_svg_with_settings(bob, &Settings::for_debug());
    println!("{}", svg);
    assert_eq!(expected, svg);
}

#[test]
fn rounded_rect() {
    let bob = r#"
    .----------.
    |          |
    '----------'
    "#;

    let expected = r#"<svg xmlns="http://www.w3.org/2000/svg" width="136" height="80" class="svgbob">
  <rect x="36" y="24" width="88" height="32" class="solid nofill" rx="4"></rect>
</svg>"#;

    let svg = svgmark_core::to_svg_with_settings(bob, &Settings::for_debug());
    println!("{}", svg);
    assert_eq!(expected, svg);
}

#[test]
fn just_v() {
    let bob = r#"
        V
    "#;

    let expected = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="48" class="svgbob">
  <text x="68" y="28" text-anchor="middle" >V</text>
</svg>"#;

    let svg = svgmark_core::to_svg_with_settings(bob, &Settings::for_debug());
    println!("{}", svg);
    assert_eq!(expected, svg);
}

#[test]
fn arrow_down() {
    let bob = r#"
        |
        V
    "#;

    let expected = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="64" class="svgbob">
  <line x1="68" y1="16" x2="68" y2="36" class="solid"></line>
  <polygon points="64,36 72,36 68,48" class="filled"></polygon>
</svg>"#;

    let svg = svgmark_core::to_svg_with_settings(bob, &Settings::for_debug());
    println!("{}", svg);
    assert_eq!(expected, svg);
}
