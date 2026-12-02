//! Prometheus text exposition, hand-written: three metric families do not justify a crate.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const BUCKETS: [f64; 10] = [0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0];

#[derive(Default)]
pub struct Metrics {
    requests: Mutex<BTreeMap<(String, String, u16), u64>>,
    render_errors: Mutex<BTreeMap<&'static str, u64>>,
    buckets: [AtomicU64; BUCKETS.len()],
    render_count: AtomicU64,
    render_sum_micros: AtomicU64,
    in_flight: AtomicI64,
}

impl Metrics {
    pub fn request(&self, method: &str, route: &str, status: u16) {
        let mut m = self.requests.lock().unwrap();
        *m.entry((method.to_string(), route.to_string(), status))
            .or_default() += 1;
    }

    pub fn render_error(&self, reason: &'static str) {
        *self
            .render_errors
            .lock()
            .unwrap()
            .entry(reason)
            .or_default() += 1;
    }

    pub fn render_done(&self, d: Duration) {
        let secs = d.as_secs_f64();
        for (b, le) in self.buckets.iter().zip(BUCKETS) {
            if secs <= le {
                b.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.render_count.fetch_add(1, Ordering::Relaxed);
        self.render_sum_micros
            .fetch_add(d.as_micros() as u64, Ordering::Relaxed);
    }

    pub fn in_flight(&self, delta: i64) {
        self.in_flight.fetch_add(delta, Ordering::Relaxed);
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        out += "# HELP svgmark_http_requests_total HTTP requests by route and status.\n";
        out += "# TYPE svgmark_http_requests_total counter\n";
        for ((method, route, status), n) in self.requests.lock().unwrap().iter() {
            let _ = writeln!(
                out,
                "svgmark_http_requests_total{{method=\"{method}\",route=\"{route}\",status=\"{status}\"}} {n}"
            );
        }
        out += "# HELP svgmark_render_errors_total Renders that failed, by reason.\n";
        out += "# TYPE svgmark_render_errors_total counter\n";
        for (reason, n) in self.render_errors.lock().unwrap().iter() {
            let _ = writeln!(
                out,
                "svgmark_render_errors_total{{reason=\"{reason}\"}} {n}"
            );
        }
        out += "# HELP svgmark_render_duration_seconds Time spent in render workers, failed and abandoned renders included.\n";
        out += "# TYPE svgmark_render_duration_seconds histogram\n";
        for (b, le) in self.buckets.iter().zip(BUCKETS) {
            let _ = writeln!(
                out,
                "svgmark_render_duration_seconds_bucket{{le=\"{le}\"}} {}",
                b.load(Ordering::Relaxed)
            );
        }
        let count = self.render_count.load(Ordering::Relaxed);
        let sum = self.render_sum_micros.load(Ordering::Relaxed) as f64 / 1e6;
        let _ = writeln!(
            out,
            "svgmark_render_duration_seconds_bucket{{le=\"+Inf\"}} {count}"
        );
        let _ = writeln!(out, "svgmark_render_duration_seconds_sum {sum}");
        let _ = writeln!(out, "svgmark_render_duration_seconds_count {count}");
        out += "# HELP svgmark_renders_in_flight Render worker processes running now.\n";
        out += "# TYPE svgmark_renders_in_flight gauge\n";
        let _ = writeln!(
            out,
            "svgmark_renders_in_flight {}",
            self.in_flight.load(Ordering::Relaxed)
        );
        out
    }
}
