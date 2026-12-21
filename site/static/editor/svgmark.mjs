// Runs svgmark.wasm (site/wasm). Shared by the editor's worker and site/wasm/check.mjs.

// Rust's std expects these five WASI calls. Only panics write to a file descriptor.
function wasi(memory, stderr) {
  const view = () => new DataView(memory().buffer);
  const zero = (count, size) => {
    view().setUint32(count, 0, true);
    view().setUint32(size, 0, true);
    return 0;
  };
  return {
    random_get(ptr, len) {
      crypto.getRandomValues(new Uint8Array(memory().buffer, ptr, len));
      return 0;
    },
    environ_get: () => 0,
    environ_sizes_get: zero,
    fd_write(_fd, iovs, count, written) {
      let total = 0;
      for (let i = 0; i < count; i++) {
        const ptr = view().getUint32(iovs + 8 * i, true);
        const len = view().getUint32(iovs + 8 * i + 4, true);
        stderr.push(new TextDecoder().decode(new Uint8Array(memory().buffer, ptr, len)));
        total += len;
      }
      view().setUint32(written, total, true);
      return 0;
    },
    proc_exit(code) {
      throw new Error(`svgmark exited with code ${code}`);
    },
  };
}

// Resolves to render(diagram, { style, animate }) => { svg, warnings }. It throws on an
// invalid option, and with `fatal` set when the module crashed and must not be used again.
export async function load(bytes) {
  const stderr = [];
  let exports;
  const { instance } = await WebAssembly.instantiate(bytes, {
    wasi_snapshot_preview1: wasi(() => exports.memory, stderr),
  });
  exports = instance.exports;

  function call(request) {
    const input = new TextEncoder().encode(request);
    const ptr = exports.alloc(input.length);
    new Uint8Array(exports.memory.buffer, ptr, input.length).set(input);
    const packed = BigInt.asUintN(64, exports.render(ptr, input.length));
    exports.dealloc(ptr, input.length);
    const outPtr = Number(packed >> 32n);
    const outLen = Number(packed & 0xffffffffn);
    const output = new TextDecoder().decode(new Uint8Array(exports.memory.buffer, outPtr, outLen));
    exports.dealloc(outPtr, outLen);
    return output;
  }

  return (diagram, { style = "", animate = "" } = {}) => {
    let output;
    try {
      output = call([style, animate, diagram].join("\n"));
    } catch (e) {
      throw Object.assign(new Error(stderr.splice(0).join("").trim() || String(e)), { fatal: true });
    }
    const [status, first] = output.split("\0", 2);
    if (status !== "ok") throw new Error(first);
    return {
      svg: output.slice(status.length + first.length + 2),
      warnings: first ? first.split("\n") : [],
    };
  };
}
