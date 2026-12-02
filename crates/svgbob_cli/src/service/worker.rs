//! Each render runs in a child process: a thread stuck in a slow render cannot be stopped,
//! a process can be killed when the timeout fires.
//!
//! stdin: one JSON line with the settings, then `font_len` bytes of font, then the diagram.
//! stdout: one JSON line with the warnings, then the image.

use crate::output::{self, Format};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::process::Stdio;
use std::time::Duration;
use svgmark_core::{Settings, Style};
use tokio::io::AsyncWriteExt;

pub const FLAG: &str = "--render-worker";

/// exit code for input the renderer refuses, such as an image over the pixel limit
const EXIT_REJECTED: i32 = 3;

#[derive(Serialize, Deserialize)]
struct Header {
    font_size: usize,
    font_family: Option<String>,
    fill_color: String,
    background: String,
    stroke_color: String,
    stroke_width: f32,
    scale: f32,
    style: Option<String>,
    animation: String,
    font_len: usize,
    format: String,
    raster_scale: f32,
    max_pixels: u64,
}

pub struct Job<'a> {
    pub text: &'a str,
    pub settings: &'a Settings,
    pub format: Format,
    pub raster_scale: f32,
    pub max_pixels: u64,
}

pub enum Failure {
    Timeout,
    Rejected(String),
    Crashed(String),
}

pub async fn render(
    exe: &std::path::Path,
    job: Job<'_>,
    timeout: Duration,
) -> Result<(Vec<u8>, Vec<String>), Failure> {
    let s = job.settings;
    let font = s.embedded_font.as_deref().unwrap_or_default();
    let header = Header {
        font_size: s.font_size,
        font_family: s.font_family.clone(),
        fill_color: s.fill_color.clone(),
        background: s.background.clone(),
        stroke_color: s.stroke_color.clone(),
        stroke_width: s.stroke_width,
        scale: s.scale,
        style: s.style.map(|style| style.name().to_string()),
        animation: s.animation.map(|a| a.to_string()).unwrap_or_default(),
        font_len: font.len(),
        format: job.format.name().to_string(),
        raster_scale: job.raster_scale,
        max_pixels: job.max_pixels,
    };
    let mut input = serde_json::to_vec(&header).expect("serializable");
    input.push(b'\n');
    input.extend_from_slice(font);
    input.extend_from_slice(job.text.as_bytes());

    let mut child = tokio::process::Command::new(exe)
        .arg(FLAG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| Failure::Crashed(format!("spawn {}: {e}", exe.display())))?;
    let mut stdin = child.stdin.take().expect("piped");
    let output = async move {
        // the child reads all of stdin before it writes, so writing first cannot deadlock
        stdin.write_all(&input).await?;
        drop(stdin);
        child.wait_with_output().await
    };
    // on timeout the future is dropped with the child in it, and kill_on_drop kills it
    let out = match tokio::time::timeout(timeout, output).await {
        Err(_) => return Err(Failure::Timeout),
        Ok(Err(e)) => return Err(Failure::Crashed(e.to_string())),
        Ok(Ok(out)) => out,
    };
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.code() == Some(EXIT_REJECTED) {
        return Err(Failure::Rejected(stderr));
    }
    if !out.status.success() {
        return Err(Failure::Crashed(format!("{}: {stderr}", out.status)));
    }
    let split = out
        .stdout
        .iter()
        .position(|b| *b == b'\n')
        .unwrap_or(out.stdout.len());
    let warnings: Vec<String> = serde_json::from_slice(&out.stdout[..split])
        .map_err(|e| Failure::Crashed(format!("worker output: {e}")))?;
    let image = out.stdout.get(split + 1..).unwrap_or_default().to_vec();
    Ok((image, warnings))
}

/// The child side, run by `main` when started with `FLAG`.
pub fn main() -> i32 {
    let mut input = Vec::new();
    if let Err(e) = std::io::stdin().read_to_end(&mut input) {
        eprintln!("reading stdin: {e}");
        return 2;
    }
    let split = input
        .iter()
        .position(|b| *b == b'\n')
        .unwrap_or(input.len());
    let Ok(h) = serde_json::from_slice::<Header>(&input[..split]) else {
        eprintln!("bad header");
        return 2;
    };
    let rest = input.get(split + 1..).unwrap_or_default();
    let (font, text) = rest.split_at(h.font_len.min(rest.len()));
    let style = h.style.as_deref().map(str::parse::<Style>).transpose();
    let (Ok(text), Ok(format), Ok(style)) =
        (std::str::from_utf8(text), h.format.parse::<Format>(), style)
    else {
        eprintln!("bad diagram, format or style");
        return 2;
    };
    let Ok(animation) = (!h.animation.is_empty()).then(|| h.animation.parse()).transpose() else {
        eprintln!("bad animation");
        return 2;
    };
    let settings = Settings {
        font_size: h.font_size,
        font_family: h.font_family,
        fill_color: h.fill_color,
        background: h.background,
        stroke_color: h.stroke_color,
        stroke_width: h.stroke_width,
        scale: h.scale,
        style,
        animation,
        embedded_font: (!font.is_empty()).then(|| font.to_vec()),
        ..Settings::default()
    };
    let (image, warnings) =
        match output::render(text, &settings, format, h.raster_scale, Some(h.max_pixels)) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("{e}");
                return EXIT_REJECTED;
            }
        };
    let mut out = std::io::stdout().lock();
    let written = serde_json::to_writer(&mut out, &warnings)
        .map_err(std::io::Error::from)
        .and_then(|_| out.write_all(b"\n"))
        .and_then(|_| out.write_all(&image))
        .and_then(|_| out.flush());
    match written {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("writing stdout: {e}");
            2
        }
    }
}
