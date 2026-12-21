// Fails unless the committed svgmark.wasm renders every site example exactly as the CLI.
// The bytes are not compared: they change with the Rust release, the drawings must not.
//
//     node site/wasm/check.mjs target/release/svgmark

import { execFile } from "node:child_process";
import { readdir, readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { load } from "../static/editor/svgmark.mjs";

const run = promisify(execFile);
const cli = process.argv[2];
const examples = new URL("../static/examples/", import.meta.url);
const render = await load(await readFile(new URL("../static/editor/svgmark.wasm", import.meta.url)));

const optionSets = [
  {},
  { style: "precise" }, { style: "sketch" }, { style: "comic" },
  { animate: "none" }, { animate: "flow" }, { animate: "draw" }, { animate: "pulse" }, { animate: "reveal" },
];

let checked = 0;
const stale = [];
for (const name of (await readdir(examples)).filter((n) => n.endsWith(".bob")).sort()) {
  const diagram = await readFile(new URL(name, examples), "utf8");
  await Promise.all(optionSets.map(async (options) => {
    const flags = Object.entries(options).map(([key, value]) => `--${key}=${value}`);
    const { stdout } = await run(cli, [...flags, fileURLToPath(new URL(name, examples))], { maxBuffer: 1 << 26 });
    checked++;
    if (stdout.trimEnd() !== render(diagram, options).svg.trimEnd()) stale.push([name, ...flags].join(" "));
  }));
}

if (!checked || stale.length) {
  console.error(["svgmark.wasm differs from the CLI, run `task wasm`:", ...stale].join("\n  "));
  process.exit(1);
}
console.log(`svgmark.wasm matches the CLI in ${checked} renders`);
