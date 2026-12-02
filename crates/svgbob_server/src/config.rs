use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Input limits. The defaults come from timing pathological diagrams with
/// `examples/stress.rs`, see the README.
#[derive(Debug, Clone)]
pub struct Limits {
    pub max_body_bytes: usize,
    pub max_rows: usize,
    pub max_cols: usize,
    /// non-whitespace characters: svgbob's fragment merging grows quadratically with them
    pub max_ink: usize,
    pub max_tags: usize,
    /// rows x cols of a diagram with tags: every tag and every shape nested in a tagged
    /// region floods the whole grid
    pub max_tagged_area: usize,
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
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub port: u16,
    pub limits: Limits,
    pub render_timeout: Duration,
    pub max_concurrent_renders: usize,
    /// how long a request waits for a free render slot before it gets a 503
    pub queue_timeout: Duration,
    pub cache_max_age: u64,
    /// fonts `embed_font` may name, loaded once at startup
    pub fonts: Arc<BTreeMap<String, Vec<u8>>>,
    /// the executable started with `--render-worker` for each render
    pub worker: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: 3000,
            limits: Limits::default(),
            render_timeout: Duration::from_secs(5),
            max_concurrent_renders: std::thread::available_parallelism().map_or(2, |n| n.get()),
            queue_timeout: Duration::from_secs(2),
            cache_max_age: 86_400,
            fonts: Arc::default(),
            worker: std::env::current_exe().unwrap_or_default(),
        }
    }
}

/// font names `embed_font` accepts, and the file each is read from in `FONT_DIR`
pub const FONT_ALLOWLIST: &[(&str, &str)] = &[("excalifont", "Excalifont-Regular.woff2")];

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let d = Self::default();
        let l = d.limits.clone();
        let (fonts, missing) = load_fonts();
        for e in missing {
            eprintln!("font unavailable: {e}");
        }
        Ok(Self {
            port: env("PORT", d.port)?,
            limits: Limits {
                max_body_bytes: env("MAX_BODY_BYTES", l.max_body_bytes)?,
                max_rows: env("MAX_ROWS", l.max_rows)?,
                max_cols: env("MAX_COLS", l.max_cols)?,
                max_ink: env("MAX_INK", l.max_ink)?,
                max_tags: env("MAX_TAGS", l.max_tags)?,
                max_tagged_area: env("MAX_TAGGED_AREA", l.max_tagged_area)?,
            },
            render_timeout: Duration::from_millis(env(
                "RENDER_TIMEOUT_MS",
                d.render_timeout.as_millis() as u64,
            )?),
            max_concurrent_renders: env("MAX_CONCURRENT_RENDERS", d.max_concurrent_renders)?
                .max(1),
            queue_timeout: Duration::from_millis(env(
                "QUEUE_TIMEOUT_MS",
                d.queue_timeout.as_millis() as u64,
            )?),
            cache_max_age: env("CACHE_MAX_AGE", d.cache_max_age)?,
            fonts: Arc::new(fonts),
            worker: d.worker,
        })
    }
}

/// The allowlisted fonts found in `FONT_DIR`, and an error for each one missing.
pub fn load_fonts() -> (BTreeMap<String, Vec<u8>>, Vec<String>) {
    let dir: PathBuf = std::env::var("FONT_DIR")
        .unwrap_or_else(|_| "/usr/share/svgmark/fonts".into())
        .into();
    let mut fonts = BTreeMap::new();
    let mut missing = vec![];
    for (name, file) in FONT_ALLOWLIST {
        let path = dir.join(file);
        match std::fs::read(&path) {
            Ok(bytes) => {
                fonts.insert(name.to_string(), bytes);
            }
            Err(e) => missing.push(format!("{name}, {}: {e}", path.display())),
        }
    }
    (fonts, missing)
}

fn env<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match std::env::var(name) {
        Ok(v) => v.parse().map_err(|_| format!("invalid {name}: {v}")),
        Err(_) => Ok(default),
    }
}
