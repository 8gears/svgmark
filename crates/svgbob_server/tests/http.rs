use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use svgbob_server::config::{Config, Limits};
use svgbob_server::encoding::encode;
use tower::ServiceExt;

const TAGGED: &str = "+------+\n| A {a}|\n+------+\n\n# Legend:\na = #059669\n";

fn config() -> Config {
    let fonts = BTreeMap::from([("excalifont".to_string(), b"wOF2fake".to_vec())]);
    Config {
        fonts: Arc::new(fonts),
        worker: env!("CARGO_BIN_EXE_svgmark-server").into(),
        ..Config::default()
    }
}

struct Res {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: String,
}

async fn send(config: Config, req: Request<Body>) -> Res {
    let res = svgbob_server::app(config).oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    Res { status, headers, body: String::from_utf8_lossy(&bytes).into() }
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

#[tokio::test]
async fn render_returns_the_same_svg_as_the_library() {
    let res = send(config(), post("/render?stroke_width=3", TAGGED)).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.headers[header::CONTENT_TYPE], "image/svg+xml");
    assert_eq!(res.headers[header::CACHE_CONTROL], "no-store");
    assert!(res.headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap().starts_with("default-src 'none'"));
    let settings = svgbob::Settings { stroke_width: 3.0, ..Default::default() };
    assert_eq!(res.body, svgbob::to_svg_with_settings(TAGGED, &settings));
    assert!(!res.headers.contains_key("x-svgmark-warnings"));
}

#[tokio::test]
async fn hyphenated_flag_names_work_and_unknown_ones_fail() {
    let ok = send(config(), post("/render?stroke-width=3&font-size=20", "o-->")).await;
    assert_eq!(ok.status, StatusCode::OK);
    let typo = send(config(), post("/render?stroke_widht=3", "o-->")).await;
    assert_eq!(typo.status, StatusCode::BAD_REQUEST);
    assert!(typo.body.contains("stroke_widht"), "{}", typo.body);
}

#[tokio::test]
async fn invalid_values_are_400() {
    for q in ["sloppiness=9", "scale=abc", "background=red;}x{", "embed_font=../../etc/passwd", "font_size=0"] {
        let res = send(config(), post(&format!("/render?{q}"), "o-->")).await;
        assert_eq!(res.status, StatusCode::BAD_REQUEST, "{q}: {}", res.body);
        assert_eq!(res.headers[header::CONTENT_TYPE], "application/json");
    }
}

#[tokio::test]
async fn embed_font_comes_from_the_allowlist() {
    let res = send(config(), post("/render?embed_font=excalifont", "hello")).await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(res.body.contains("font/woff2;base64,d09GMmZha2U="), "font not embedded");
    let missing = send(Config { fonts: Arc::default(), ..config() }, post("/render?embed_font=excalifont", "hello")).await;
    assert_eq!(missing.status, StatusCode::BAD_REQUEST);
}

const TOUCHES_TWO: &str = "+--+\n|  |{a}+--+\n+--+   |  |\n       +--+\n\n# Legend:\na = red\n";

#[tokio::test]
async fn warnings_go_in_a_header_or_fail_strict_mode() {
    let res = send(config(), post("/render", TOUCHES_TWO)).await;
    assert_eq!(res.status, StatusCode::OK);
    let header = res.headers["x-svgmark-warnings"].to_str().unwrap().to_string();
    assert!(header.contains("touches"), "{header}");
    let warnings = svgbob::color_warnings(TOUCHES_TWO);
    assert!(!warnings.is_empty());

    let strict = send(config(), post("/render?strict=1", TOUCHES_TWO)).await;
    assert_eq!(strict.status, StatusCode::UNPROCESSABLE_ENTITY);
    let body: serde_json::Value = serde_json::from_str(&strict.body).unwrap();
    assert_eq!(body["warnings"], serde_json::json!(warnings));

    let clean = send(config(), post("/render?strict=1", TAGGED)).await;
    assert_eq!(clean.status, StatusCode::OK);
}

#[test]
fn warnings_header_is_visible_ascii_and_reversible() {
    let header = svgbob_server::warnings_header(&["tag `{ü}`, 100%\nnext".into(), "two".into()]);
    assert!(header.bytes().all(|b| (0x20..0x7f).contains(&b)));
    assert_eq!(header, "tag `{%C3%BC}`%2C 100%25%0Anext, two");
}

#[tokio::test]
async fn get_svg_decodes_kroki_encoding_and_caches() {
    let encoded = encode(TAGGED);
    let res = send(config(), get(&format!("/svg/{encoded}?sloppiness=1"))).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.headers[header::CONTENT_TYPE], "image/svg+xml");
    assert!(res.headers[header::CACHE_CONTROL].to_str().unwrap().contains("max-age=86400"));
    let etag = res.headers[header::ETAG].to_str().unwrap().to_string();
    let settings = svgbob::Settings {
        sloppiness: 1.0,
        font_family: svgbob::Settings::HAND_DRAWN_FONT_FAMILY.into(),
        ..Default::default()
    };
    assert_eq!(res.body, svgbob::to_svg_with_settings(TAGGED, &settings));

    let again = Request::get(format!("/svg/{encoded}?sloppiness=1"))
        .header(header::IF_NONE_MATCH, &etag)
        .body(Body::empty())
        .unwrap();
    let not_modified = send(config(), again).await;
    assert_eq!(not_modified.status, StatusCode::NOT_MODIFIED);
    assert_eq!(not_modified.headers[header::ETAG], etag.as_str());
    assert!(not_modified.body.is_empty());

    let other = send(config(), get(&format!("/svg/{encoded}"))).await;
    assert_ne!(other.headers[header::ETAG], etag.as_str());

    let kroki_path = send(config(), get(&format!("/svgbob/svg/{encoded}"))).await;
    assert_eq!(kroki_path.status, StatusCode::OK);
}

#[tokio::test]
async fn get_svg_accepts_python_kroki_encoding() {
    // base64.urlsafe_b64encode(zlib.compress(b"o--->", 9)), padded as Python writes it
    let res = send(config(), get("/svg/eNrL19XVtQMABAMBNQ==")).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body, svgbob::to_svg_with_settings("o--->", &Default::default()));
}

#[tokio::test]
async fn get_svg_rejects_bad_encoding_and_bombs() {
    assert_eq!(send(config(), get("/svg/!!notbase64")).await.status, StatusCode::BAD_REQUEST);
    let bomb = encode(&"-".repeat(1_000_000));
    let res = send(config(), get(&format!("/svg/{bomb}"))).await;
    assert_eq!(res.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn body_and_grid_limits_are_enforced() {
    let big = send(config(), post("/render", &"x".repeat(64 * 1024 + 1))).await;
    assert_eq!(big.status, StatusCode::PAYLOAD_TOO_LARGE);
    let wide = send(config(), post("/render", &"-".repeat(501))).await;
    assert_eq!(wide.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(wide.body.contains("501 columns"), "{}", wide.body);
    let tall = send(config(), post("/render", &"-\n".repeat(501))).await;
    assert_eq!(tall.status, StatusCode::PAYLOAD_TOO_LARGE);
    let inky = send(config(), post("/render", &format!("{}\n", "-".repeat(100)).repeat(51))).await;
    assert!(inky.body.contains("non-blank"), "{}", inky.body);
    let tags = send(config(), post("/render", &"--{a}--\n".repeat(101))).await;
    assert!(tags.body.contains("{tags}"), "{}", tags.body);
    let mut area = "{a}\n".to_string();
    area += &format!("{}\n", " ".repeat(200)).repeat(101);
    let tagged_area = send(config(), post("/render", &area)).await;
    assert!(tagged_area.body.contains("cells with {tags}"), "{}", tagged_area.body);
    let untagged_area = send(config(), post("/render", &area.replace("{a}", "a"))).await;
    assert_eq!(untagged_area.status, StatusCode::OK);
}

#[tokio::test]
async fn slow_renders_time_out() {
    let cfg = Config {
        render_timeout: Duration::from_millis(1),
        limits: Limits { max_ink: 100_000, ..Limits::default() },
        ..config()
    };
    let dense: String = (0..12).map(|i| "+-|/\\*o.'".chars().cycle().skip(i).take(80).collect::<String>() + "\n").collect();
    let start = std::time::Instant::now();
    let res = send(cfg, post("/render", &dense)).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res.body.contains("not rendered within 1 ms"), "{}", res.body);
    assert!(start.elapsed() < Duration::from_secs(1), "answered after the worker finished");
}

#[tokio::test]
async fn busy_server_answers_503() {
    let cfg = Config {
        max_concurrent_renders: 1,
        queue_timeout: Duration::from_millis(1),
        render_timeout: Duration::from_secs(120),
        limits: Limits { max_ink: 100_000, ..Limits::default() },
        ..config()
    };
    let app = svgbob_server::app(cfg);
    let dense: String = (0..12).map(|i| "+-|/\\*o.'".chars().cycle().skip(i).take(80).collect::<String>() + "\n").collect();
    let slow = tokio::spawn(app.clone().oneshot(post("/render", &dense)));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let res = app.oneshot(post("/render", "o-->")).await.unwrap();
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(res.headers()[header::RETRY_AFTER], "1");
    assert_eq!(slow.await.unwrap().unwrap().status(), StatusCode::OK);
}

#[tokio::test]
async fn non_utf8_body_is_400() {
    let req = Request::post("/render").body(Body::from(vec![0xff, 0xfe])).unwrap();
    assert_eq!(send(config(), req).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn editor_health_and_metrics() {
    let page = send(config(), get("/")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.headers[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/html"));
    assert!(page.body.contains("<script src=\"/app.js\">"));
    let js = send(config(), get("/app.js")).await;
    assert!(js.body.contains("CompressionStream(\"deflate\")"));
    assert_eq!(send(config(), get("/healthz")).await.body, "ok");

    let app = svgbob_server::app(config());
    app.clone().oneshot(post("/render", "o-->")).await.unwrap();
    app.clone().oneshot(post("/render", &"-".repeat(501))).await.unwrap();
    let res = app.oneshot(get("/metrics")).await.unwrap();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("svgmark_http_requests_total{method=\"POST\",route=\"/render\",status=\"200\"} 1"), "{text}");
    assert!(text.contains("svgmark_http_requests_total{method=\"POST\",route=\"/render\",status=\"413\"} 1"), "{text}");
    assert!(text.contains("svgmark_render_errors_total{reason=\"limit\"} 1"), "{text}");
    assert!(text.contains("svgmark_render_duration_seconds_count 1"), "{text}");
    assert!(text.contains("svgmark_renders_in_flight 0"), "{text}");
}

#[tokio::test]
async fn a_failing_worker_is_a_422_not_a_crash() {
    let cfg = Config { worker: "/bin/false".into(), ..config() };
    let res = send(cfg, post("/render", "o-->")).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(res.body.contains("renderer failed"), "{}", res.body);
}
