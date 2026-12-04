use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use std::time::Duration;
use svgmark::output::{self, Format};
use svgmark::service::config::{Config, Limits};
use svgmark::service::encoding::encode;
use tower::ServiceExt;

const TAGGED: &str = "+------+\n| A {a}|\n+------+\n\n# Legend:\na = #059669\n";
const TOUCHES_TWO: &str = "+--+\n|  |{a}+--+\n+--+   |  |\n       +--+\n\n# Legend:\na = red\n";
// https://docs.kroki.io/kroki/setup/usage/, decodes to "digraph G {Hello->World}\n"
const KROKI_DOCS_ENCODED: &str = "eNpLyUwvSizIUHBXqPZIzcnJ17ULzy_KSanlAgB1EAjQ";

fn config() -> Config {
    Config {
        worker: env!("CARGO_BIN_EXE_svgmark").into(),
        // debug-build workers rasterising in parallel tests are far slower than release
        render_timeout: Duration::from_secs(60),
        ..Config::default()
    }
}

struct Res {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

impl Res {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

async fn send(config: Config, req: Request<Body>) -> Res {
    let res = svgmark::service::app(config).oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    Res {
        status,
        headers,
        body,
    }
}

fn post(uri: &str, body: &str) -> Request<Body> {
    Request::post(uri)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn get(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

fn expected(text: &str, settings: &svgmark_core::Settings, format: Format) -> Vec<u8> {
    output::render(text, settings, format, 1.0, None).unwrap().0
}

#[tokio::test]
async fn post_type_and_format_renders_like_the_library() {
    let res = send(config(), post("/svgmark/svg?stroke-width=3", TAGGED)).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.headers[header::CONTENT_TYPE], "image/svg+xml");
    assert!(res.headers[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap()
        .starts_with("default-src 'none'"));
    let settings = svgmark_core::Settings {
        stroke_width: 3.0,
        ..Default::default()
    };
    assert_eq!(
        res.text(),
        svgmark_core::to_svg_with_settings(TAGGED, &settings)
    );
    assert!(!res.headers.contains_key("x-svgmark-warnings"));
}

#[tokio::test]
async fn every_format_has_its_content_type_and_bytes() {
    for (path, format) in [
        ("png", Format::Png),
        ("jpeg", Format::Jpeg),
        ("jpg", Format::Jpeg),
        ("webp", Format::Webp),
    ] {
        let res = send(config(), post(&format!("/svgbob/{path}"), TAGGED)).await;
        assert_eq!(res.status, StatusCode::OK, "{path}: {}", res.text());
        assert_eq!(res.headers[header::CONTENT_TYPE], format.mime());
        assert!(!res.headers.contains_key(header::CONTENT_SECURITY_POLICY));
        assert_eq!(
            res.body,
            expected(TAGGED, &Default::default(), format),
            "{path}"
        );
    }
}

#[tokio::test]
async fn kroki_docs_get_example_decodes_and_renders() {
    let res = send(config(), get(&format!("/svgmark/svg/{KROKI_DOCS_ENCODED}"))).await;
    assert_eq!(res.status, StatusCode::OK);
    let source = "digraph G {Hello->World}\n";
    assert_eq!(res.body, expected(source, &Default::default(), Format::Svg));
}

#[tokio::test]
async fn post_with_accept_header_picks_the_format() {
    let req = |accept: &str| {
        Request::post("/svgmark")
            .header(header::CONTENT_TYPE, "text/plain")
            .header(header::ACCEPT, accept)
            .body(Body::from("o-->"))
            .unwrap()
    };
    let png = send(config(), req("image/png")).await;
    assert_eq!(png.headers[header::CONTENT_TYPE], "image/png");
    let svg = send(config(), req("text/html, image/svg+xml;q=0.9")).await;
    assert_eq!(svg.headers[header::CONTENT_TYPE], "image/svg+xml");
    let none = send(config(), req("*/*")).await;
    assert_eq!(none.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        none.text(),
        "Error 400: Output format is undefined. Must be defined as part of the query path or as an Accept header."
    );
    let pdf = send(config(), req("application/pdf")).await;
    assert_eq!(pdf.status, StatusCode::BAD_REQUEST);
    assert!(
        pdf.text().contains("Unsupported mime type"),
        "{}",
        pdf.text()
    );
}

#[tokio::test]
async fn post_json_with_options() {
    let body = serde_json::json!({
        "diagram_source": "o-->",
        "diagram_type": "svgmark",
        "output_format": "svg",
        "diagram_options": { "stroke-width": 5, "style": "sketch" },
    });
    let req = Request::post("/?stroke-width=9")
        .header(header::CONTENT_TYPE, "application/json")
        .header("Kroki-Diagram-Options-Stroke-Width", "7")
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = send(config(), req).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text());
    let settings = svgmark_core::Settings {
        stroke_width: 5.0,
        style: Some(svgmark_core::Style::Sketch),
        ..Default::default()
    };
    assert_eq!(res.body, expected("o-->", &settings, Format::Svg));

    let missing = serde_json::json!({ "diagram_source": "o-->", "diagram_type": "svgmark" });
    let req = Request::post("/")
        .body(Body::from(missing.to_string()))
        .unwrap();
    let res = send(config(), req).await;
    assert_eq!(
        res.text(),
        "Error 400: Field output_format must not be empty."
    );
}

#[tokio::test]
async fn json_body_on_post_type_format() {
    let req = Request::post("/svgmark/svg")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"diagram_source": "o-->"}"#))
        .unwrap();
    let res = send(config(), req).await;
    assert_eq!(res.body, expected("o-->", &Default::default(), Format::Svg));
}

#[tokio::test]
async fn header_options_beat_query_options() {
    let req = Request::post("/svgmark/svg?stroke_width=9")
        .header("Kroki-Diagram-Options-Stroke-Width", "4")
        .body(Body::from("o-->"))
        .unwrap();
    let res = send(config(), req).await;
    let settings = svgmark_core::Settings {
        stroke_width: 4.0,
        ..Default::default()
    };
    assert_eq!(res.body, expected("o-->", &settings, Format::Svg));
}

#[tokio::test]
async fn errors_are_kroki_shaped() {
    let cases = [
        (
            get("/svgmark/pdf/eNrL19XVtQMABAMBNQ"),
            StatusCode::BAD_REQUEST,
            "unsupported-format",
            "Unsupported output format: pdf for svgmark. Must be one of svg, png, jpeg, webp.",
        ),
        (
            get("/svgmark/svg/!!!notvalid"),
            StatusCode::BAD_REQUEST,
            "decode",
            "Unable to decode the source. not base64url",
        ),
        (
            get("/mermaid/svg/eNrL19XVtQMABAMBNQ"),
            StatusCode::NOT_FOUND,
            "not-found",
            "Unsupported diagram type: mermaid. Must be one of svgmark, svgbob.",
        ),
        (
            get("/svgmark/svg"),
            StatusCode::METHOD_NOT_ALLOWED,
            "method-not-allowed",
            "Method not allowed. Please use a POST request.",
        ),
        (
            post("/svgmark/svg?stroke-width=abc", "o-->"),
            StatusCode::BAD_REQUEST,
            "invalid-request",
            "Illegal value for argument stroke-width: invalid float literal",
        ),
        (
            get("/a/b/c/d"),
            StatusCode::NOT_FOUND,
            "not-found",
            "Not Found",
        ),
    ];
    for (mut req, status, kind, message) in cases {
        let uri = req.uri().to_string();
        let text = send(config(), clone(&req)).await;
        assert_eq!(text.status, status, "{uri}");
        assert_eq!(
            text.headers[header::CONTENT_TYPE],
            "text/plain; charset=utf-8"
        );
        assert_eq!(
            text.text(),
            format!("Error {}: {message}", status.as_u16()),
            "{uri}"
        );

        req.headers_mut()
            .insert(header::ACCEPT, "application/json".parse().unwrap());
        let json = send(config(), req).await;
        let body: serde_json::Value = serde_json::from_slice(&json.body).unwrap();
        let want = serde_json::json!({"error": {"code": status.as_u16(), "type": kind, "message": message}});
        assert_eq!(body, want, "{uri}");
    }
}

fn clone(req: &Request<Body>) -> Request<Body> {
    let mut r = Request::builder().method(req.method()).uri(req.uri());
    for (k, v) in req.headers() {
        r = r.header(k, v);
    }
    let body = if req.method() == "POST" { "o-->" } else { "" };
    r.body(Body::from(body)).unwrap()
}

#[tokio::test]
async fn unknown_options_are_ignored_like_kroki() {
    let res = send(config(), post("/svgmark/svg?nosuch=1&theme=dark", "o-->")).await;
    assert_eq!(res.status, StatusCode::OK);
}

#[tokio::test]
async fn warnings_go_in_a_header_or_fail_strict_mode() {
    let res = send(config(), post("/svgmark/svg", TOUCHES_TWO)).await;
    assert_eq!(res.status, StatusCode::OK);
    let header = res.headers["x-svgmark-warnings"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(header.contains("touches"), "{header}");
    let warnings = svgmark_core::color_warnings(TOUCHES_TWO);

    let req = Request::post("/svgmark/svg?strict=1")
        .header(header::ACCEPT, "application/json")
        .body(Body::from(TOUCHES_TWO))
        .unwrap();
    let strict = send(config(), req).await;
    assert_eq!(strict.status, StatusCode::BAD_REQUEST);
    let body: serde_json::Value = serde_json::from_slice(&strict.body).unwrap();
    assert_eq!(body["error"]["type"], "diagram-error");
    assert_eq!(body["error"]["warnings"], serde_json::json!(warnings));

    let clean = send(config(), post("/svgmark/svg?strict=1", TAGGED)).await;
    assert_eq!(clean.status, StatusCode::OK);
}

#[test]
fn warnings_header_is_visible_ascii_and_reversible() {
    let header = svgmark::service::warnings_header(&["tag `{ü}`, 100%\nnext".into(), "two".into()]);
    assert!(header.bytes().all(|b| (0x20..0x7f).contains(&b)));
    assert_eq!(header, "tag `{%C3%BC}`%2C 100%25%0Anext, two");
}

#[tokio::test]
async fn style_option_beats_the_legend() {
    let sketch_legend = "+--+\n\n# Legend:\nstyle: sketch\n";
    let req = |style: Option<&str>| {
        let mut req = Request::post("/svgmark/svg").header(header::CONTENT_TYPE, "text/plain");
        if let Some(style) = style {
            req = req.header("Kroki-Diagram-Options-Style", style);
        }
        req.body(Body::from(sketch_legend)).unwrap()
    };
    let from_legend = send(config(), req(None)).await;
    assert!(from_legend.text().contains("@font-face"), "sketch embeds Excalifont");
    let precise = send(config(), req(Some("precise"))).await;
    assert_eq!(precise.status, StatusCode::OK);
    assert!(!precise.text().contains("@font-face"));
    let settings = svgmark_core::Settings {
        style: Some(svgmark_core::Style::Precise),
        ..Default::default()
    };
    assert_eq!(precise.body, expected(sketch_legend, &settings, Format::Svg));

    let bad = send(config(), req(Some("wobbly"))).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    assert!(bad.text().contains("Illegal value for argument style"), "{}", bad.text());
}

#[tokio::test]
async fn bad_legend_settings_warn_and_fail_strict() {
    let text = "+--+\n\n# Legend:\nstyle: wobbly\n";
    let lenient = send(config(), post("/svgmark/svg", text)).await;
    assert_eq!(lenient.status, StatusCode::OK);
    assert!(lenient.headers["x-svgmark-warnings"].to_str().unwrap().contains("style"));
    let strict = send(config(), post("/svgmark/svg?strict=1", text)).await;
    assert_eq!(strict.status, StatusCode::BAD_REQUEST, "{}", strict.text());
}

#[tokio::test]
async fn embed_font_comes_from_the_allowlist() {
    let res = send(
        config(),
        post("/svgmark/svg?embed-font=excalifont", "hello"),
    )
    .await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(
        res.text().contains("font/woff2;base64,d09GMg"),
        "font not embedded"
    );
    let bad = send(
        config(),
        post("/svgmark/svg?embed-font=../../etc/passwd", "hello"),
    )
    .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn get_caches_with_etag() {
    let encoded = encode(TAGGED);
    let uri = format!("/svgmark/png/{encoded}?style=sketch");
    let res = send(config(), get(&uri)).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.headers[header::CACHE_CONTROL], "public, max-age=432000");
    let etag = res.headers[header::ETAG].to_str().unwrap().to_string();

    let again = Request::get(&uri)
        .header(header::IF_NONE_MATCH, &etag)
        .body(Body::empty())
        .unwrap();
    let not_modified = send(config(), again).await;
    assert_eq!(not_modified.status, StatusCode::NOT_MODIFIED);
    assert!(not_modified.body.is_empty());

    let svg = send(
        config(),
        get(&format!("/svgmark/svg/{encoded}?style=sketch")),
    )
    .await;
    assert_ne!(svg.headers[header::ETAG], etag.as_str());
}

#[tokio::test]
async fn get_ignores_option_headers_so_shared_caches_cannot_be_poisoned() {
    let uri = format!("/svgmark/svg/{}?stroke-width=3", encode(TAGGED));
    let plain = send(config(), get(&uri)).await;
    let with_header = Request::get(&uri)
        .header("Kroki-Diagram-Options-Scale", "0.1")
        .header("Kroki-Diagram-Options-Stroke-Width", "9")
        .body(Body::empty())
        .unwrap();
    let poisoned = send(config(), with_header).await;
    assert_eq!(poisoned.status, StatusCode::OK);
    assert_eq!(
        poisoned.body, plain.body,
        "a header changed a public GET response"
    );
    assert_eq!(poisoned.headers[header::ETAG], plain.headers[header::ETAG]);
    assert_eq!(
        poisoned.headers[header::CACHE_CONTROL],
        "public, max-age=432000"
    );
    let settings = svgmark_core::Settings {
        stroke_width: 3.0,
        ..Default::default()
    };
    assert_eq!(plain.body, expected(TAGGED, &settings, Format::Svg));
}

#[tokio::test]
async fn unknown_methods_share_one_metrics_label() {
    let app = svgmark::service::app(config());
    for method in ["BREW", "WHEN", "PROPFIND", "GET"] {
        let req = Request::builder()
            .method(method)
            .uri("/healthz")
            .body(Body::empty())
            .unwrap();
        app.clone().oneshot(req).await.unwrap();
    }
    let res = app.oneshot(get("/metrics")).await.unwrap();
    let text =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    let methods: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("svgmark_http_requests_total{method=\""))
        .filter_map(|l| l.split('"').next())
        .collect();
    assert_eq!(methods, ["GET", "other"], "{text}");
}

#[tokio::test]
async fn a_dropped_render_leaves_no_render_in_flight() {
    let cfg = Config {
        render_timeout: Duration::from_secs(120),
        limits: Limits {
            max_ink: 100_000,
            ..Limits::default()
        },
        ..config()
    };
    let app = svgmark::service::app(cfg);
    let slow = app.clone().oneshot(post("/svgmark/svg", &dense(12)));
    // the client goes away mid-render: the request future is dropped
    assert!(tokio::time::timeout(Duration::from_millis(200), slow)
        .await
        .is_err());
    let res = app.oneshot(get("/metrics")).await.unwrap();
    let text =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(text.contains("svgmark_renders_in_flight 0"), "{text}");
    assert!(
        text.contains("svgmark_render_duration_seconds_count 1"),
        "{text}"
    );
}

#[tokio::test]
async fn get_rejects_bombs() {
    let bomb = encode(&"-".repeat(1_000_000));
    let res = send(config(), get(&format!("/svgmark/svg/{bomb}"))).await;
    assert_eq!(res.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn body_grid_and_pixel_limits_are_enforced() {
    let big = send(config(), post("/svgmark/svg", &"x".repeat(64 * 1024 + 1))).await;
    assert_eq!(big.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(
        big.text().starts_with("Error 413: Request body is larger"),
        "{}",
        big.text()
    );
    let wide = send(config(), post("/svgmark/svg", &"-".repeat(501))).await;
    assert_eq!(wide.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(wide.text().contains("501 columns"), "{}", wide.text());
    let inky = send(
        config(),
        post("/svgmark/svg", &format!("{}\n", "-".repeat(100)).repeat(51)),
    )
    .await;
    assert!(inky.text().contains("non-blank"), "{}", inky.text());
    let tags = send(config(), post("/svgmark/svg", &"--{a}--\n".repeat(101))).await;
    assert!(tags.text().contains("{tags}"), "{}", tags.text());
    let mut area = "{a}\n".to_string();
    area += &format!("{}\n", " ".repeat(200)).repeat(101);
    let tagged_area = send(config(), post("/svgmark/svg", &area)).await;
    assert!(
        tagged_area.text().contains("cells with {tags}"),
        "{}",
        tagged_area.text()
    );

    let small = Config {
        limits: Limits {
            max_pixels: 1000,
            ..Limits::default()
        },
        ..config()
    };
    let pixels = send(small, post("/svgmark/png", "o-->")).await;
    assert_eq!(pixels.status, StatusCode::BAD_REQUEST);
    assert!(
        pixels.text().contains("the limit is 1000 pixels"),
        "{}",
        pixels.text()
    );
}

fn dense(rows: usize) -> String {
    (0..rows)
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

#[tokio::test]
async fn slow_renders_time_out_with_504() {
    let cfg = Config {
        render_timeout: Duration::from_millis(1),
        limits: Limits {
            max_ink: 100_000,
            ..Limits::default()
        },
        ..config()
    };
    let start = std::time::Instant::now();
    let res = send(cfg, post("/svgmark/svg", &dense(12))).await;
    assert_eq!(res.status, StatusCode::GATEWAY_TIMEOUT);
    assert!(
        res.text().contains("not rendered within 1 ms"),
        "{}",
        res.text()
    );
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "answered after the worker finished"
    );
}

#[tokio::test]
async fn busy_server_answers_503() {
    let cfg = Config {
        max_concurrent_renders: 1,
        queue_timeout: Duration::from_millis(1),
        render_timeout: Duration::from_secs(120),
        limits: Limits {
            max_ink: 100_000,
            ..Limits::default()
        },
        ..config()
    };
    let app = svgmark::service::app(cfg);
    let slow = tokio::spawn(app.clone().oneshot(post("/svgmark/svg", &dense(12))));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let res = app.oneshot(post("/svgmark/svg", "o-->")).await.unwrap();
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(res.headers()[header::RETRY_AFTER], "1");
    assert_eq!(slow.await.unwrap().unwrap().status(), StatusCode::OK);
}

#[tokio::test]
async fn a_failing_worker_is_a_500() {
    let cfg = Config {
        worker: "/bin/false".into(),
        ..config()
    };
    let res = send(cfg, post("/svgmark/svg", "o-->")).await;
    assert_eq!(res.status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn non_utf8_body_is_400() {
    let req = Request::post("/svgmark/svg")
        .body(Body::from(vec![0xff, 0xfe]))
        .unwrap();
    assert_eq!(send(config(), req).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn editor_health_and_metrics() {
    let page = send(config(), get("/")).await;
    assert!(page.headers[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("text/html"));
    assert!(page.text().contains("<script src=\"/app.js\">"));
    let js = send(config(), get("/app.js")).await;
    assert!(js.text().contains("CompressionStream(\"deflate\")"));
    assert_eq!(send(config(), get("/healthz")).await.text(), "ok");

    let app = svgmark::service::app(config());
    app.clone()
        .oneshot(post("/svgmark/svg", "o-->"))
        .await
        .unwrap();
    app.clone()
        .oneshot(post("/svgmark/svg", &"-".repeat(501)))
        .await
        .unwrap();
    let res = app.oneshot(get("/metrics")).await.unwrap();
    let text =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    let route = "svgmark_http_requests_total{method=\"POST\",route=\"/{type}/{format}\"";
    assert!(
        text.contains(&format!("{route},status=\"200\"}} 1")),
        "{text}"
    );
    assert!(
        text.contains(&format!("{route},status=\"413\"}} 1")),
        "{text}"
    );
    assert!(
        text.contains("svgmark_render_errors_total{reason=\"limit\"} 1"),
        "{text}"
    );
    assert!(
        text.contains("svgmark_render_duration_seconds_count 1"),
        "{text}"
    );
}

#[tokio::test]
async fn animate_option_animates_svg_and_is_ignored_by_png() {
    let draw = svgmark_core::Settings {
        animation: Some("reveal 4s".parse().unwrap()),
        ..Default::default()
    };
    let res = send(config(), post("/svgmark/svg?animate=reveal%204s", TAGGED)).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text());
    assert_eq!(res.body, expected(TAGGED, &draw, Format::Svg));
    assert!(res.text().contains("@keyframes bob-reveal"));

    let header = Request::post("/svgmark/png")
        .header(header::CONTENT_TYPE, "text/plain")
        .header("Kroki-Diagram-Options-Animate", "flow")
        .body(Body::from(TAGGED))
        .unwrap();
    let png = send(config(), header).await;
    assert_eq!(png.status, StatusCode::OK, "{}", png.text());
    assert_eq!(png.body, expected(TAGGED, &Default::default(), Format::Png));

    let bad = send(config(), post("/svgmark/svg?animate=bounce", TAGGED)).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    assert!(
        bad.text().contains("Illegal value for argument animate: unknown animation"),
        "{}",
        bad.text()
    );
}
