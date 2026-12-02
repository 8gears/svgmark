//! `svgmark --service`: an HTTP API shaped like kroki's.

pub mod config;
pub mod encoding;
pub mod metrics;
pub mod render;
pub mod worker;

use crate::output::Format;
use axum::body::{Body, Bytes};
use axum::extract::{MatchedPath, Path, RawQuery, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use config::Config;
use metrics::Metrics;
use render::{Options, Size};
use serde::Deserialize;
use std::hash::{Hash, Hasher};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const DIAGRAM_TYPES: [&str; 2] = ["svgmark", "svgbob"];
const EDITOR_HTML: &str = include_str!("editor/index.html");
const EDITOR_JS: &str = include_str!("editor/app.js");
const SVG_CSP: &str =
    "default-src 'none'; style-src 'unsafe-inline'; font-src data:; img-src data:";
const EDITOR_CSP: &str = "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; \
    img-src 'self' blob:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const OPTION_HEADER_PREFIX: &str = "kroki-diagram-options-";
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
        .route("/", get(editor).post(post_json))
        .route("/app.js", get(editor_js))
        .route("/healthz", get(|| async { "ok" }))
        .route("/metrics", get(metrics))
        .route("/{type}", axum::routing::post(post_accept))
        .route("/{type}/{format}", get(get_without_source).post(post_typed))
        .route("/{type}/{format}/{encoded}", get(get_encoded))
        .fallback(not_found)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            count_requests,
        ))
        .with_state(state)
}

/// Serves until SIGINT or SIGTERM.
pub async fn serve(config: Config) -> std::io::Result<()> {
    let addr = SocketAddr::new(config.bind, config.port);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    eprintln!(
        "svgmark {VERSION} serving on http://{addr}, {} render slots, timeout {:?}",
        config.max_concurrent_renders, config.render_timeout,
    );
    axum::serve(listener, app(config))
        .with_graceful_shutdown(shutdown())
        .await
}

async fn shutdown() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("SIGTERM handler");
        tokio::select! {
            _ = ctrl_c => {},
            _ = term.recv() => {},
        }
    }
    #[cfg(not(unix))]
    let _ = ctrl_c.await;
}

/// Methods outside this set share one label, so a client inventing methods cannot grow
/// the metrics without bound.
fn method_label(method: &axum::http::Method) -> String {
    const KNOWN: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "DELETE", "OPTIONS", "PATCH"];
    let m = method.as_str();
    if KNOWN.contains(&m) { m } else { "other" }.to_string()
}

async fn count_requests(State(s): State<AppState>, req: Request, next: Next) -> Response {
    let method = method_label(req.method());
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched".to_string(), |p| p.as_str().to_string());
    let res = next.run(req).await;
    s.metrics.request(&method, &route, res.status().as_u16());
    res
}

async fn editor() -> Response {
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CONTENT_SECURITY_POLICY, EDITOR_CSP),
    ];
    (headers, EDITOR_HTML).into_response()
}

async fn editor_js() -> Response {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        EDITOR_JS,
    )
        .into_response()
}

async fn metrics(State(s): State<AppState>) -> Response {
    let content_type = "text/plain; version=0.0.4; charset=utf-8";
    ([(header::CONTENT_TYPE, content_type)], s.metrics.render()).into_response()
}

/// An error in kroki's shape: `Error 400: message` as text, or with `Accept:
/// application/json` `{"error": {"code": 400, "type": "decode", "message": "..."}}`.
pub struct KrokiError {
    status: StatusCode,
    kind: &'static str,
    message: String,
    warnings: Vec<String>,
}

impl KrokiError {
    fn new(status: StatusCode, kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            kind,
            message: message.into(),
            warnings: vec![],
        }
    }

    fn respond(self, headers: &HeaderMap) -> Response {
        let json = headers
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("application/json"));
        let mut res = if json {
            let mut error = serde_json::json!({
                "code": self.status.as_u16(),
                "type": self.kind,
                "message": self.message,
            });
            if !self.warnings.is_empty() {
                error["warnings"] = serde_json::json!(self.warnings);
            }
            (
                self.status,
                axum::Json(serde_json::json!({ "error": error })),
            )
                .into_response()
        } else {
            let text = format!("Error {}: {}", self.status.as_u16(), self.message);
            (
                self.status,
                [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                text,
            )
                .into_response()
        };
        res.headers_mut().insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static("*"),
        );
        if self.status == StatusCode::SERVICE_UNAVAILABLE {
            res.headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
        }
        res
    }
}

async fn not_found(headers: HeaderMap) -> Response {
    KrokiError::new(StatusCode::NOT_FOUND, "not-found", "Not Found").respond(&headers)
}

async fn get_without_source(headers: HeaderMap) -> Response {
    KrokiError::new(
        StatusCode::METHOD_NOT_ALLOWED,
        "method-not-allowed",
        "Method not allowed. Please use a POST request.",
    )
    .respond(&headers)
}

fn diagram_type(name: &str) -> Result<(), KrokiError> {
    if DIAGRAM_TYPES.iter().any(|t| t.eq_ignore_ascii_case(name)) {
        return Ok(());
    }
    let msg = format!("Unsupported diagram type: {name}. Must be one of svgmark, svgbob.");
    Err(KrokiError::new(StatusCode::NOT_FOUND, "not-found", msg))
}

fn output_format(name: &str) -> Result<Format, KrokiError> {
    name.parse().map_err(|_| {
        let msg = format!(
            "Unsupported output format: {name} for svgmark. Must be one of svg, png, jpeg, webp."
        );
        KrokiError::new(StatusCode::BAD_REQUEST, "unsupported-format", msg)
    })
}

/// The format `POST /{type}` asks for in `Accept`.
fn accepted_format(headers: &HeaderMap) -> Result<Format, KrokiError> {
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let types: Vec<&str> = accept
        .split(',')
        .map(|t| t.split(';').next().unwrap_or("").trim())
        .collect();
    if let Some(format) = types.iter().find_map(|t| Format::from_mime(t)) {
        return Ok(format);
    }
    if types.iter().all(|t| t.is_empty() || *t == "*/*") {
        return Err(KrokiError::new(
            StatusCode::BAD_REQUEST,
            "missing-format",
            "Output format is undefined. Must be defined as part of the query path or as an Accept header.",
        ));
    }
    let msg = format!(
        "Unsupported mime type: {accept}. Must be one of image/svg+xml, image/png, image/jpeg, image/webp."
    );
    Err(KrokiError::new(
        StatusCode::BAD_REQUEST,
        "unsupported-mime-type",
        msg,
    ))
}

/// Options from `Kroki-Diagram-Options-*` headers and the query string, headers first.
fn header_and_query_options(headers: &HeaderMap, query: Option<&str>) -> Options {
    let mut options = Options::default();
    options.add_missing(headers.iter().filter_map(|(name, value)| {
        let key = name.as_str().strip_prefix(OPTION_HEADER_PREFIX)?;
        Some((key.to_string(), value.to_str().ok()?.to_string()))
    }));
    options.add_missing(query_options(query).into_pairs());
    options
}

fn query_options(query: Option<&str>) -> Options {
    let pairs: Vec<(String, String)> =
        serde_urlencoded::from_str(query.unwrap_or("")).unwrap_or_default();
    let mut options = Options::default();
    options.add_missing(pairs);
    options
}

async fn get_encoded(
    State(s): State<AppState>,
    Path((kind, format, encoded)): Path<(String, String, String)>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let result = async {
        diagram_type(&kind)?;
        let format = output_format(&format)?;
        // GET responses are cached publicly, keyed on the url alone. Options from headers would
        // let one request poison a shared cache for everyone, so GET reads only the url.
        let options = query_options(query.as_deref());
        // the output is a pure function of version, diagram, format and options, so the etag
        // is known without rendering and a revalidation costs nothing
        let mut h = std::hash::DefaultHasher::new();
        (VERSION, format.name(), &encoded, format!("{options:?}")).hash(&mut h);
        let etag = format!("\"{VERSION}-{:016x}\"", h.finish());
        let cache = format!("public, max-age={}", s.config.cache_max_age);
        let cache_headers = [(header::ETAG, etag.clone()), (header::CACHE_CONTROL, cache)];
        let matches = headers
            .get(header::IF_NONE_MATCH)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"));
        if matches {
            return Ok((StatusCode::NOT_MODIFIED, cache_headers).into_response());
        }
        let text = encoding::decode(&encoded, s.config.limits.max_body_bytes).map_err(|e| {
            let status = match e {
                encoding::DecodeError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
                _ => StatusCode::BAD_REQUEST,
            };
            KrokiError::new(
                status,
                "decode",
                format!("Unable to decode the source. {e}"),
            )
        })?;
        let res = respond(&s, &text, format, &options).await?;
        Ok((cache_headers, res).into_response())
    };
    result
        .await
        .unwrap_or_else(|e: KrokiError| e.respond(&headers))
}

#[derive(Deserialize)]
struct JsonRequest {
    diagram_source: Option<String>,
    diagram_type: Option<String>,
    output_format: Option<String>,
    #[serde(default)]
    diagram_options: serde_json::Map<String, serde_json::Value>,
}

/// A JSON body's options take precedence over headers and query parameters.
fn json_options(body: &JsonRequest, rest: Options) -> Options {
    let mut options = Options::default();
    options.add_missing(body.diagram_options.iter().map(|(k, v)| {
        let v = match v {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        (k.clone(), v)
    }));
    options.add_missing(rest.into_pairs());
    options
}

fn is_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"))
}

async fn body_bytes(s: &AppState, body: Body) -> Result<Bytes, KrokiError> {
    axum::body::to_bytes(body, s.config.limits.max_body_bytes)
        .await
        .map_err(|_| {
            let msg = format!(
                "Request body is larger than {} bytes.",
                s.config.limits.max_body_bytes
            );
            KrokiError::new(StatusCode::PAYLOAD_TOO_LARGE, "invalid-request", msg)
        })
}

fn parse_json(bytes: &[u8]) -> Result<JsonRequest, KrokiError> {
    serde_json::from_slice(bytes).map_err(|e| {
        KrokiError::new(
            StatusCode::BAD_REQUEST,
            "invalid-request",
            format!("Invalid JSON body: {e}"),
        )
    })
}

fn utf8(bytes: Bytes) -> Result<String, KrokiError> {
    String::from_utf8(bytes.to_vec()).map_err(|_| {
        KrokiError::new(
            StatusCode::BAD_REQUEST,
            "invalid-request",
            "The diagram source is not UTF-8.",
        )
    })
}

/// `POST /` with `{diagram_source, diagram_type, output_format, diagram_options}`
async fn post_json(
    State(s): State<AppState>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let result = async {
        let req = parse_json(&body_bytes(&s, body).await?)?;
        let field = |v: &Option<String>, name: &str| {
            v.clone().filter(|v| !v.is_empty()).ok_or_else(|| {
                let msg = format!("Field {name} must not be empty.");
                KrokiError::new(StatusCode::BAD_REQUEST, "invalid-request", msg)
            })
        };
        diagram_type(&field(&req.diagram_type, "diagram_type")?)?;
        let format = output_format(&field(&req.output_format, "output_format")?)?;
        let source = field(&req.diagram_source, "diagram_source")?;
        let options = json_options(&req, header_and_query_options(&headers, query.as_deref()));
        respond(&s, &source, format, &options).await
    };
    result
        .await
        .unwrap_or_else(|e: KrokiError| e.respond(&headers))
}

/// `POST /{type}/{format}` with the diagram as text, or as JSON `{diagram_source}`
async fn post_typed(
    State(s): State<AppState>,
    Path((kind, format)): Path<(String, String)>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let result = async {
        diagram_type(&kind)?;
        let format = output_format(&format)?;
        post_source(&s, format, query, &headers, body).await
    };
    result
        .await
        .unwrap_or_else(|e: KrokiError| e.respond(&headers))
}

/// `POST /{type}` with the format in `Accept`
async fn post_accept(
    State(s): State<AppState>,
    Path(kind): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let result = async {
        diagram_type(&kind)?;
        let format = accepted_format(&headers)?;
        post_source(&s, format, query, &headers, body).await
    };
    result
        .await
        .unwrap_or_else(|e: KrokiError| e.respond(&headers))
}

async fn post_source(
    s: &AppState,
    format: Format,
    query: Option<String>,
    headers: &HeaderMap,
    body: Body,
) -> Result<Response, KrokiError> {
    let bytes = body_bytes(s, body).await?;
    let rest = header_and_query_options(headers, query.as_deref());
    let (source, options) = if is_json(headers) {
        let req = parse_json(&bytes)?;
        let source = req.diagram_source.clone().unwrap_or_default();
        (source, json_options(&req, rest))
    } else {
        (utf8(bytes)?, rest)
    };
    respond(s, &source, format, &options).await
}

async fn respond(
    s: &AppState,
    text: &str,
    format: Format,
    options: &Options,
) -> Result<Response, KrokiError> {
    let invalid = |e: String| KrokiError::new(StatusCode::BAD_REQUEST, "invalid-request", e);
    let settings = options.settings(&s.config.fonts).map_err(invalid)?;
    let raster_scale = options.raster_scale().map_err(invalid)?;
    if let Err(e) = Size::of(text).check(&s.config.limits) {
        s.metrics.render_error("limit");
        let msg = format!("Diagram too large: {e}.");
        return Err(KrokiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "invalid-request",
            msg,
        ));
    }
    let job = worker::Job {
        text,
        settings: &settings,
        format,
        raster_scale,
        max_pixels: s.config.limits.max_pixels,
    };
    let (image, warnings) = run(s, job).await?;
    if options.strict() && !warnings.is_empty() {
        let msg = format!("Diagram has warnings: {}", warnings.join("; "));
        let mut e = KrokiError::new(StatusCode::BAD_REQUEST, "diagram-error", msg);
        e.warnings = warnings;
        return Err(e);
    }
    let mut res = (
        [
            (header::CONTENT_TYPE, format.mime()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::ACCESS_CONTROL_EXPOSE_HEADERS, WARNINGS_HEADER),
        ],
        image,
    )
        .into_response();
    if format == Format::Svg {
        res.headers_mut().insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(SVG_CSP),
        );
    }
    if !warnings.is_empty() {
        let value = warnings_header(&warnings);
        res.headers_mut().insert(
            WARNINGS_HEADER,
            HeaderValue::from_str(&value).expect("percent-encoded to visible ascii"),
        );
    }
    Ok(res)
}

/// Counts a render in flight and records its duration when dropped, also when the request
/// future is dropped mid-render (client gone), which an explicit decrement after the await
/// would miss.
struct InFlight<'a> {
    metrics: &'a Metrics,
    start: Instant,
}

impl<'a> InFlight<'a> {
    fn start(metrics: &'a Metrics) -> Self {
        metrics.in_flight(1);
        Self {
            metrics,
            start: Instant::now(),
        }
    }
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.metrics.in_flight(-1);
        self.metrics.render_done(self.start.elapsed());
    }
}

async fn run(s: &AppState, job: worker::Job<'_>) -> Result<(Vec<u8>, Vec<String>), KrokiError> {
    let wait = tokio::time::timeout(s.config.queue_timeout, s.renders.acquire());
    let Ok(Ok(_permit)) = wait.await else {
        s.metrics.render_error("busy");
        let msg = "Too many renders at once, retry later.";
        return Err(KrokiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "service-unavailable",
            msg,
        ));
    };
    let result = {
        let _in_flight = InFlight::start(&s.metrics);
        worker::render(&s.config.worker, job, s.config.render_timeout).await
    };
    match result {
        Ok(rendered) => Ok(rendered),
        Err(worker::Failure::Rejected(e)) => {
            s.metrics.render_error("rejected");
            Err(KrokiError::new(
                StatusCode::BAD_REQUEST,
                "invalid-request",
                e,
            ))
        }
        Err(worker::Failure::Crashed(e)) => {
            eprintln!("render worker failed: {e}");
            s.metrics.render_error("crash");
            let msg = "The renderer failed on this diagram.";
            Err(KrokiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                msg,
            ))
        }
        Err(worker::Failure::Timeout) => {
            s.metrics.render_error("timeout");
            let msg = format!(
                "Diagram too complex: not rendered within {} ms.",
                s.config.render_timeout.as_millis()
            );
            Err(KrokiError::new(StatusCode::GATEWAY_TIMEOUT, "timeout", msg))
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
