"use strict";

const $ = (id) => document.getElementById(id);
const src = $("src");
const img = $("svg");
const status = $("status");
const fields = ["sloppiness", "stroke_width", "font_size", "scale", "stroke_color", "fill_color", "background", "font_family"];
const defaults = Object.fromEntries(fields.map((f) => [f, $(f).value]));

// kroki's encoding: zlib deflate ("deflate" in the Compression Streams API), then base64url
async function encode(text) {
  const stream = new Blob([text]).stream().pipeThrough(new CompressionStream("deflate"));
  const bytes = new Uint8Array(await new Response(stream).arrayBuffer());
  let bin = "";
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

async function decode(encoded) {
  const bin = atob(encoded.replace(/-/g, "+").replace(/_/g, "/"));
  const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("deflate"));
  return new Response(stream).text();
}

function params() {
  const p = new URLSearchParams();
  for (const f of fields) {
    const v = $(f).value.trim();
    if (v !== "" && v !== defaults[f]) p.set(f, v);
  }
  if ($("embed_font").checked) p.set("embed_font", "excalifont");
  return p;
}

let inflight = null;
let objectUrl = null;

async function render() {
  const p = params();
  inflight?.abort();
  inflight = new AbortController();
  try {
    const res = await fetch("/render?" + p, { method: "POST", body: src.value, signal: inflight.signal });
    if (!res.ok) {
      const body = await res.json().catch(() => ({ error: res.statusText }));
      showStatus(body.error + (body.warnings ? "\n" + body.warnings.join("\n") : ""), true);
      return;
    }
    const warnings = res.headers.get("x-svgmark-warnings");
    showStatus(warnings ? warnings.split(", ").map(decodeURIComponent).join("\n") : "", false);
    if (objectUrl) URL.revokeObjectURL(objectUrl);
    objectUrl = URL.createObjectURL(await res.blob());
    // an <img> never runs scripts an svg might carry
    img.src = objectUrl;
  } catch (e) {
    if (e.name !== "AbortError") showStatus(String(e), true);
    return;
  }
  const encoded = await encode(src.value);
  const query = p.toString() ? "?" + p : "";
  const link = `${location.origin}/svg/${encoded}${query}`;
  $("link").value = link;
  $("markdown").value = `![diagram](${link})`;
  p.set("d", encoded);
  history.replaceState(null, "", "#" + p);
}

function showStatus(text, isError) {
  status.textContent = text;
  status.className = isError ? "error" : "";
}

let timer = null;
function schedule() {
  clearTimeout(timer);
  timer = setTimeout(render, 250);
}

async function load() {
  const p = new URLSearchParams(location.hash.slice(1));
  for (const f of fields) if (p.has(f)) $(f).value = p.get(f);
  $("embed_font").checked = p.get("embed_font") === "excalifont";
  if (p.has("d")) {
    try {
      src.value = await decode(p.get("d"));
    } catch (e) {
      showStatus("could not decode the diagram in the url: " + e, true);
    }
  }
  render();
}

src.addEventListener("input", schedule);
for (const f of [...fields, "embed_font"]) $(f).addEventListener("input", schedule);
for (const f of ["link", "markdown"]) $(f).addEventListener("focus", (e) => e.target.select());
load();
