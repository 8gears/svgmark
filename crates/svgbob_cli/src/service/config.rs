use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Input limits. The defaults come from timing pathological diagrams with
/// `examples/stress.rs`, see docs/service.md.
#[derive(Debug, Clone)]
pub struct Limits {
    pub max_body_bytes: usize,
    pub max_rows: usize,
    pub max_cols: usize,
    /// non-whitespace characters: svgmark's fragment merging grows quadratically with them
    pub max_ink: usize,
    pub max_tags: usize,
    /// rows x cols of a diagram with tags: every tag and every shape nested in a tagged
    /// region floods the whole grid
    pub max_tagged_area: usize,
    /// width x height of a png, jpeg or webp: the pixmap alone takes 4 bytes per pixel
    pub max_pixels: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_body_bytes: 64 * 1024,
            max_rows: 500,
            max_cols: 500,
            max_ink: 5000,
            max_tags: 100,
            max_tagged_area: 20_000,
            max_pixels: 4_000_000,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: IpAddr,
    pub port: u16,
    pub limits: Limits,
    pub render_timeout: Duration,
    pub max_concurrent_renders: usize,
    /// how long a request waits for a free render slot before it gets a 503
    pub queue_timeout: Duration,
    pub cache_max_age: u64,
    /// fonts the `embed-font` option may name
    pub fonts: Arc<BTreeMap<String, Vec<u8>>>,
    /// the executable started with `--render-worker` for each render
    pub worker: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: [0, 0, 0, 0].into(),
            port: 3000,
            limits: Limits::default(),
            render_timeout: Duration::from_secs(5),
            max_concurrent_renders: std::thread::available_parallelism().map_or(2, |n| n.get()),
            queue_timeout: Duration::from_secs(2),
            // what kroki.io sends
            cache_max_age: 432_000,
            fonts: Arc::new(BTreeMap::from([(
                "excalifont".to_string(),
                crate::output::EXCALIFONT.to_vec(),
            )])),
            worker: std::env::current_exe().unwrap_or_default(),
        }
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let d = Self::default();
        let l = d.limits.clone();
        Ok(Self {
            bind: env("BIND", d.bind)?,
            port: env("PORT", d.port)?,
            limits: Limits {
                max_body_bytes: env("MAX_BODY_BYTES", l.max_body_bytes)?,
                max_rows: env("MAX_ROWS", l.max_rows)?,
                max_cols: env("MAX_COLS", l.max_cols)?,
                max_ink: env("MAX_INK", l.max_ink)?,
                max_tags: env("MAX_TAGS", l.max_tags)?,
                max_tagged_area: env("MAX_TAGGED_AREA", l.max_tagged_area)?,
                max_pixels: env("MAX_PIXELS", l.max_pixels)?,
            },
            render_timeout: Duration::from_millis(env(
                "RENDER_TIMEOUT_MS",
                d.render_timeout.as_millis() as u64,
            )?),
            max_concurrent_renders: env("MAX_CONCURRENT_RENDERS", d.max_concurrent_renders)?.max(1),
            queue_timeout: Duration::from_millis(env(
                "QUEUE_TIMEOUT_MS",
                d.queue_timeout.as_millis() as u64,
            )?),
            cache_max_age: env("CACHE_MAX_AGE", d.cache_max_age)?,
            fonts: d.fonts,
            worker: d.worker,
        })
    }
}

fn env<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match std::env::var(name) {
        Ok(v) => v.parse().map_err(|_| format!("invalid {name}: {v}")),
        Err(_) => Ok(default),
    }
}
