const $ = (id) => document.getElementById(id);
const source = $("source");
const preview = $("preview");
const status = $("status");
const example = $("example");
const options = { style: $("style"), animate: $("animate") };

const RENDER_TIMEOUT = 5000;

// --- Rendering ---------------------------------------------------------------

let worker = null;
let loaded = false;
let busy = false;
let queued = false;
let timer = null;
let svg = "";
let objectUrl = null;

function startWorker() {
  loaded = false;
  worker = new Worker(new URL("worker.mjs", import.meta.url), { type: "module" });
  worker.onmessage = ({ data }) => {
    if (data.ready) {
      loaded = true;
      if (busy) startTimer();
      return;
    }
    finish(data);
  };
  worker.onerror = (e) => finish({ error: `Could not start the renderer: ${e.message ?? "script error"}`, fatal: true });
}

function stopWorker() {
  worker?.terminate();
  worker = null;
}

// Counts from when the wasm is loaded: a slow download is not a slow diagram.
function startTimer() {
  timer = setTimeout(() => {
    finish({ error: `Stopped: this diagram took more than ${RENDER_TIMEOUT / 1000} s to render.`, fatal: true });
  }, RENDER_TIMEOUT);
}

// One render at a time; edits made meanwhile collapse into a single follow-up.
function render() {
  if (busy) {
    queued = true;
    return;
  }
  busy = true;
  if (!worker) startWorker();
  if (loaded) startTimer();
  worker.postMessage({
    diagram: source.value,
    options: { style: options.style.value, animate: options.animate.value },
  });
}

function finish(result) {
  clearTimeout(timer);
  busy = false;
  if (result.fatal) stopWorker();
  if (result.error) showStatus(result.error, true);
  else show(result);
  if (queued) {
    queued = false;
    render();
  }
}

function show(result) {
  svg = result.svg;
  if (objectUrl) URL.revokeObjectURL(objectUrl);
  objectUrl = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  // an <img> never runs scripts or loads anything a shared diagram might carry
  preview.onerror = () => showStatus("The browser could not display this SVG.", true);
  preview.src = objectUrl;
  preview.hidden = false;
  for (const id of ["copy-svg", "download"]) $(id).disabled = false;
  showStatus(result.warnings.join("\n"), false);
}

function showStatus(text, isError) {
  status.textContent = text;
  status.classList.toggle("error", isError);
}

// --- The diagram in the URL --------------------------------------------------

// The same fragment as the editor of `svgmark --service`: zlib, then base64url.
async function pipe(bytes, transform) {
  return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(transform)).arrayBuffer());
}

async function encode(text) {
  const bytes = await pipe(text, new CompressionStream("deflate"));
  let binary = "";
  for (const b of bytes) binary += String.fromCharCode(b);
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

async function decode(encoded) {
  const binary = atob(encoded.replaceAll("-", "+").replaceAll("_", "/"));
  const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
  return new TextDecoder().decode(await pipe(bytes, new DecompressionStream("deflate")));
}

let revision = 0;

async function saveToUrl() {
  const current = ++revision;
  const params = new URLSearchParams();
  for (const [name, select] of Object.entries(options)) if (select.value) params.set(name, select.value);
  params.set("d", await encode(source.value));
  if (current === revision) history.replaceState(null, "", `#${params}`);
}

const initial = source.value;

async function loadFromUrl() {
  // before any await: a pending edit would be saved over the entry just navigated to
  clearTimeout(debounce);
  const current = ++revision;
  const params = new URLSearchParams(location.hash.slice(1));
  let text = initial;
  let problem = "";
  if (params.has("d")) {
    try {
      text = await decode(params.get("d"));
    } catch {
      problem = "The link does not contain a readable diagram.";
    }
  }
  if (current !== revision) return;
  for (const [name, select] of Object.entries(options)) {
    select.value = params.get(name) ?? "";
    // a value this page does not offer, such as `draw 3s`
    if (select.selectedIndex < 0) select.value = "";
  }
  example.value = "";
  if (problem) {
    showStatus(problem, true);
    return;
  }
  source.value = text;
  render();
}

// --- Controls ----------------------------------------------------------------

let debounce = null;

function changed() {
  revision++;
  clearTimeout(debounce);
  debounce = setTimeout(() => {
    render();
    saveToUrl();
  }, 120);
}

source.addEventListener("input", () => {
  example.value = "";
  changed();
});
for (const select of Object.values(options)) select.addEventListener("change", changed);

example.addEventListener("change", async () => {
  const name = example.value;
  if (!name) return;
  try {
    const response = await fetch(`/examples/${name}.bob`);
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const text = await response.text();
    if (example.value !== name) return;
    // a history entry of its own, so Back returns to what was in the editor before
    await saveToUrl();
    history.pushState(null, "", location.href);
    source.value = text;
    source.scrollTo(0, 0);
    changed();
  } catch (e) {
    showStatus(`Could not load the example: ${e.message}`, true);
  }
});

addEventListener("popstate", loadFromUrl);

function copyButton(id, text) {
  const button = $(id);
  const label = button.textContent;
  button.addEventListener("click", async () => {
    try {
      // Safari only allows a write that starts within the click, so it gets a promise
      const content = Promise.resolve(text()).then((value) => new Blob([value], { type: "text/plain" }));
      await navigator.clipboard.write([new ClipboardItem({ "text/plain": content })]);
      button.textContent = "Copied";
    } catch {
      button.textContent = "Copy failed";
    }
    setTimeout(() => (button.textContent = label), 1500);
  });
}

copyButton("copy-link", async () => {
  await saveToUrl();
  return location.href;
});
copyButton("copy-svg", () => svg);

$("download").addEventListener("click", () => {
  const link = document.createElement("a");
  link.href = objectUrl;
  link.download = "diagram.svg";
  link.click();
});

// --- Splitter ----------------------------------------------------------------

const split = $("split");
const divider = $("divider");

function resize(percent) {
  const value = Math.round(Math.min(85, Math.max(15, percent)));
  split.style.setProperty("--left", `${value}%`);
  divider.setAttribute("aria-valuenow", String(value));
}

divider.addEventListener("pointerdown", (event) => {
  event.preventDefault();
  divider.focus();
  divider.setPointerCapture(event.pointerId);
});
divider.addEventListener("pointermove", (event) => {
  if (!divider.hasPointerCapture(event.pointerId)) return;
  const box = split.getBoundingClientRect();
  resize(((event.clientX - box.left) / box.width) * 100);
});
divider.addEventListener("dblclick", () => resize(50));
divider.addEventListener("keydown", (event) => {
  const step = { ArrowLeft: -5, ArrowRight: 5 }[event.key];
  if (!step) return;
  event.preventDefault();
  resize(Number(divider.getAttribute("aria-valuenow")) + step);
});

loadFromUrl();
