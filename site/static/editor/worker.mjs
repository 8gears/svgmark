// Renders off the main thread, so a slow diagram never blocks typing and can be killed.
import { load } from "./svgmark.mjs";

const ready = (async () => {
  const response = await fetch(new URL("svgmark.wasm", import.meta.url));
  if (!response.ok) throw new Error(`svgmark.wasm: HTTP ${response.status}`);
  return load(await response.arrayBuffer());
})();
ready.then(
  () => postMessage({ ready: true }),
  (e) => postMessage({ error: `Could not load the renderer: ${e.message}`, fatal: true }),
);

onmessage = async ({ data }) => {
  let render;
  try {
    render = await ready;
  } catch {
    return; // reported above
  }
  try {
    postMessage(render(data.diagram, data.options));
  } catch (e) {
    postMessage({ error: e.message, fatal: Boolean(e.fatal) });
  }
};
