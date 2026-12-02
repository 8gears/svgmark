//! Each render runs in a child process: a thread stuck in a slow render cannot be stopped,
//! a process can be killed when the timeout fires.
//!
//! stdin: one JSON line with the settings, then `font_len` bytes of font, then the diagram.
//! stdout: one JSON line with the warnings, then the svg.

use crate::render::{self, Rendered};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::process::Stdio;
use std::time::Duration;
use svgbob::Settings;
use tokio::io::AsyncWriteExt;

pub const FLAG: &str = "--render-worker";

#[derive(Serialize, Deserialize)]
struct Header {
    font_size: usize,
    font_family: String,
    fill_color: String,
    background: String,
    stroke_color: String,
    stroke_width: f32,
    scale: f32,
    sloppiness: f32,
    font_len: usize,
}

pub enum Failure {
    Timeout,
    Crashed(String),
}

pub async fn render(
    exe: &std::path::Path,
    text: &str,
    s: &Settings,
    timeout: Duration,
) -> Result<Rendered, Failure> {
    let font = s.embedded_font.as_deref().unwrap_or_default();
    let header = Header {
        font_size: s.font_size,
        font_family: s.font_family.clone(),
        fill_color: s.fill_color.clone(),
        background: s.background.clone(),
        stroke_color: s.stroke_color.clone(),
        stroke_width: s.stroke_width,
        scale: s.scale,
        sloppiness: s.sloppiness,
        font_len: font.len(),
    };
    let mut input = serde_json::to_vec(&header).expect("serializable");
    input.push(b'\n');
    input.extend_from_slice(font);
    input.extend_from_slice(text.as_bytes());

    let mut child = tokio::process::Command::new(exe)
        .arg(FLAG)
        .env_clear()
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
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(Failure::Crashed(format!("{}: {}", out.status, stderr.trim())));
    }
    let split = out.stdout.iter().position(|b| *b == b'\n').unwrap_or(out.stdout.len());
    let warnings: Vec<String> = serde_json::from_slice(&out.stdout[..split])
        .map_err(|e| Failure::Crashed(format!("worker output: {e}")))?;
    let svg = String::from_utf8(out.stdout.get(split + 1..).unwrap_or_default().to_vec())
        .map_err(|e| Failure::Crashed(format!("worker output: {e}")))?;
    Ok(Rendered { svg, warnings })
}

/// The child side, run by `main` when started with `FLAG`.
pub fn main() -> i32 {
    let mut input = Vec::new();
    if let Err(e) = std::io::stdin().read_to_end(&mut input) {
        eprintln!("reading stdin: {e}");
        return 2;
    }
    let split = input.iter().position(|b| *b == b'\n').unwrap_or(input.len());
    let Ok(h) = serde_json::from_slice::<Header>(&input[..split]) else {
        eprintln!("bad header");
        return 2;
    };
    let rest = input.get(split + 1..).unwrap_or_default();
    let (font, text) = rest.split_at(h.font_len.min(rest.len()));
    let Ok(text) = std::str::from_utf8(text) else {
        eprintln!("diagram is not utf-8");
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
        sloppiness: h.sloppiness,
        embedded_font: (!font.is_empty()).then(|| font.to_vec()),
        ..Settings::default()
    };
    let Rendered { svg, warnings } = render::render(text, &settings);
    let mut out = std::io::stdout().lock();
    let written = serde_json::to_writer(&mut out, &warnings)
        .map_err(std::io::Error::from)
        .and_then(|_| out.write_all(b"\n"))
        .and_then(|_| out.write_all(svg.as_bytes()))
        .and_then(|_| out.flush());
    match written {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("writing stdout: {e}");
            2
        }
    }
}
