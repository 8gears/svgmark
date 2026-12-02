pub mod config;
pub mod encoding;
pub mod metrics;
pub mod render;
pub mod worker;

use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{DefaultBodyLimit, MatchedPath, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use config::Config;
use metrics::Metrics;
use render::{Options, Rendered, Size};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const EDITOR_HTML: &str = include_str!("editor/index.html");
const EDITOR_JS: &str = include_str!("editor/app.js");
const SVG_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; font-src data:; img-src data:";
const EDITOR_CSP: &str = "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; \
    img-src 'self' blob:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const WARNINGS_HEADER: &str = "x-svgmark-warnings";
const MAX_WARNINGS_HEADER: usize = 4096;

#[derive(Clone)]
pub struct AppState {
    config: Arc<Config>,
    renders: Arc<Semaphore>,
    metrics: Arc<Metrics>,
}

pub fn app(config: Config) -> Router {
    let state = AppState {
        renders: Arc::new(Semaphore::new(config.max_concurrent_renders)),
        metrics: Arc::default(),
        config: Arc::new(config),
    };
    Router::new()
        .route("/", get(editor))
        .route("/app.js", get(editor_js))
        .route("/render", post(render_post))
        .route("/svg/{encoded}", get(render_get))
        // kroki's url layout, so tools that build kroki urls can point here
        .route("/svgbob/svg/{encoded}", get(render_get))
        .route("/healthz", get(|| async { "ok" }))
        .route("/metrics", get(metrics))
        .layer(DefaultBodyLimit::max(state.config.limits.max_body_bytes))
        .layer(middleware::from_fn_with_state(state.clone(), count_requests))
        .with_state(state)
}

async fn count_requests(State(s): State<AppState>, req: Request, next: Next) -> Response {
    let method = req.method().to_string();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched".to_string(), |p| p.as_str().to_string());
    let res = next.run(req).await;
    s.metrics.request(&method, &route, res.status().as_u16());
    res
}

async fn editor() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CONTENT_SECURITY_POLICY, EDITOR_CSP),
        ],
        EDITOR_HTML,
    )
        .into_response()
}

async fn editor_js() -> Response {
    ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], EDITOR_JS).into_response()
}

async fn metrics(State(s): State<AppState>) -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        s.metrics.render(),
    )
        .into_response()
}

async fn render_post(
    State(s): State<AppState>,
    query: Result<Query<Options>, QueryRejection>,
    body: Bytes,
) -> Response {
    let Ok(Query(opts)) = query else {
        return bad_query(query.unwrap_err());
    };
    let Ok(text) = String::from_utf8(body.to_vec()) else {
        return error(StatusCode::BAD_REQUEST, "body is not utf-8".into());
    };
    let mut res = respond(&s, text, opts).await;
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

async fn render_get(
    State(s): State<AppState>,
    Path(encoded): Path<String>,
    query: Result<Query<Options>, QueryRejection>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    let Ok(Query(opts)) = query else {
        return bad_query(query.unwrap_err());
    };
    // output is a pure function of version, diagram and options, so the etag is known
    // without rendering and a revalidation costs nothing
    let mut h = std::hash::DefaultHasher::new();
    (VERSION, &encoded, uri.query().unwrap_or("")).hash(&mut h);
    let etag = format!("\"{VERSION}-{:016x}\"", h.finish());
    let cache = format!("public, max-age={}", s.config.cache_max_age);
    let cache_headers = [(header::ETAG, etag.clone()), (header::CACHE_CONTROL, cache)];
    let matches = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"));
    if matches {
        return (StatusCode::NOT_MODIFIED, cache_headers).into_response();
    }
    let text = match encoding::decode(&encoded, s.config.limits.max_body_bytes) {
        Ok(text) => text,
        Err(e @ encoding::DecodeError::TooLarge) => {
            return error(StatusCode::PAYLOAD_TOO_LARGE, e.to_string())
        }
        Err(e) => return error(StatusCode::BAD_REQUEST, format!("diagram is {e}")),
    };
    let res = respond(&s, text, opts).await;
    if res.status() != StatusCode::OK {
        return res;
    }
    (cache_headers, res).into_response()
}

async fn respond(s: &AppState, text: String, opts: Options) -> Response {
    let settings = match opts.settings(&s.config.fonts) {
        Ok(settings) => settings,
        Err(e) => return error(StatusCode::BAD_REQUEST, e),
    };
    if let Err(e) = Size::of(&text).check(&s.config.limits) {
        s.metrics.render_error("limit");
        return error(StatusCode::PAYLOAD_TOO_LARGE, format!("diagram too large: {e}"));
    }
    let Rendered { svg, warnings } = match run(s, text, settings).await {
        Ok(r) => r,
        Err(e) => return e,
    };
    if opts.strict() && !warnings.is_empty() {
        let body = serde_json::json!({ "error": "diagram has warnings", "warnings": warnings });
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response();
    }
    let mut res = (
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CONTENT_SECURITY_POLICY, SVG_CSP),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::ACCESS_CONTROL_EXPOSE_HEADERS, WARNINGS_HEADER),
        ],
        svg,
    )
        .into_response();
    if !warnings.is_empty() {
        let value = warnings_header(&warnings);
        res.headers_mut().insert(
            WARNINGS_HEADER,
            HeaderValue::from_str(&value).expect("percent-encoded to visible ascii"),
        );
    }
    res
}

async fn run(s: &AppState, text: String, settings: svgbob::Settings) -> Result<Rendered, Response> {
    let wait = tokio::time::timeout(s.config.queue_timeout, s.renders.acquire());
    let Ok(Ok(_permit)) = wait.await else {
        s.metrics.render_error("busy");
        let mut res = error(StatusCode::SERVICE_UNAVAILABLE, "too many renders, retry later".into());
        res.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
        return Err(res);
    };
    s.metrics.in_flight(1);
    let start = Instant::now();
    let result = worker::render(&s.config.worker, &text, &settings, s.config.render_timeout).await;
    s.metrics.in_flight(-1);
    match result {
        Ok(rendered) => {
            s.metrics.render_done(start.elapsed());
            Ok(rendered)
        }
        Err(worker::Failure::Crashed(e)) => {
            eprintln!("render worker failed: {e}");
            s.metrics.render_error("crash");
            Err(error(StatusCode::UNPROCESSABLE_ENTITY, "the renderer failed on this diagram".into()))
        }
        Err(worker::Failure::Timeout) => {
            s.metrics.render_error("timeout");
            let msg = format!(
                "diagram too complex: not rendered within {} ms",
                s.config.render_timeout.as_millis()
            );
            Err(error(StatusCode::UNPROCESSABLE_ENTITY, msg))
        }
    }
}

/// Header values must be visible ascii; warnings quote the diagram, which can be anything.
/// Each warning is percent-encoded (decodeURIComponent reverses it) and they are joined
/// with ", " as a header list.
pub fn warnings_header(warnings: &[String]) -> String {
    let mut out = String::new();
    for w in warnings {
        let mut enc = String::new();
        for b in w.bytes() {
            if (0x20..0x7f).contains(&b) && b != b'%' && b != b',' {
                enc.push(b as char);
            } else {
                enc += &format!("%{b:02X}");
            }
        }
        if out.len() + enc.len() + 2 > MAX_WARNINGS_HEADER {
            out += if out.is_empty() { "..." } else { ", ..." };
            break;
        }
        if !out.is_empty() {
            out += ", ";
        }
        out += &enc;
    }
    out
}

fn bad_query(e: QueryRejection) -> Response {
    error(StatusCode::BAD_REQUEST, e.body_text())
}

fn error(status: StatusCode, msg: String) -> Response {
    let mut res = (status, Json(serde_json::json!({ "error": msg }))).into_response();
    res.headers_mut()
        .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    res
}
