// Zero-dependency loader for cfhighlight.wasm (src/wasm.rs) in browsers and
// Node 20+. Supplies the minimal WASI imports directly so no WASI runtime is
// needed.
//
//   import { load } from "./cfhighlight.mjs";
//   const cfhighlight = await load(fetch("cfhighlight.wasm"));
//   cfhighlight.highlight('x = "a";', { lang: "cfscript" });
//
// The module targets wasm32-wasip1 so Oniguruma can compile against wasi-libc.
// Highlighting needs no OS access, so the WASI imports are minimal shims:
// - random_get: delegates to Web Crypto (used to seed Rust's HashMap)
// - environ_*: empty environment (CFHIGHLIGHT_DEBUG is not supported in Wasm)
// - clock_time_get: wall/monotonic nanoseconds (linked in by syntect's deadline code)
// - fd_write: forwards buffered lines (e.g. panic output) to console.error
// - fd_close/fd_fdstat_get/fd_seek: return EBADF (no file access)

const SUCCESS = 0;
const EBADF = 8;

const encoder = new TextEncoder();
// Preserve leading UTF-8 BOMs to match CLI output (TextDecoder strips them by default).
const decoder = new TextDecoder("utf-8", { ignoreBOM: true });

/** Compiles the module from bytes, a fetch Response, a WebAssembly.Module, or a promise of one. */
async function compile(source) {
  if (source instanceof WebAssembly.Module) return source;
  source = await source;
  if (typeof Response !== "undefined" && source instanceof Response) {
    if (!source.ok) throw new Error(`cfhighlight.wasm: HTTP ${source.status}`);
    // compileStreaming requires the application/wasm MIME type.
    if (source.headers.get("content-type")?.startsWith("application/wasm")) {
      return WebAssembly.compileStreaming(source);
    }
    return WebAssembly.compile(await source.arrayBuffer());
  }
  return WebAssembly.compile(source);
}

/** Creates a fresh Wasm instance with minimal WASI shims. */
function instantiate(module) {
  let memory;
  // Buffer stderr across writes so Rust panic messages log one line at a time.
  let stderr = "";
  const view = () => new DataView(memory.buffer);
  const wasi = {
    random_get(ptr, len) {
      crypto.getRandomValues(new Uint8Array(memory.buffer, ptr, len));
      return SUCCESS;
    },
    environ_sizes_get(countPtr, sizePtr) {
      view().setUint32(countPtr, 0, true);
      view().setUint32(sizePtr, 0, true);
      return SUCCESS;
    },
    environ_get() {
      return SUCCESS;
    },
    // Return nanoseconds: wall clock for clock 0 (realtime), monotonic otherwise.
    clock_time_get(id, _precision, timePtr) {
      const ms = id === 0 ? Date.now() : performance.now();
      view().setBigUint64(timePtr, BigInt(Math.round(ms * 1e6)), true);
      return SUCCESS;
    },
    fd_write(fd, iovs, iovsLen, writtenPtr) {
      const v = view();
      let written = 0;
      for (let i = 0; i < iovsLen; i++) {
        const ptr = v.getUint32(iovs + i * 8, true);
        const len = v.getUint32(iovs + i * 8 + 4, true);
        stderr += decoder.decode(new Uint8Array(memory.buffer, ptr, len));
        written += len;
      }
      const lines = stderr.split("\n");
      stderr = lines.pop();
      for (const line of lines) {
        if (line.trim()) console.error(`cfhighlight: ${line}`);
      }
      v.setUint32(writtenPtr, written, true);
      return SUCCESS;
    },
    fd_close: () => EBADF,
    fd_fdstat_get: () => EBADF,
    fd_seek: () => EBADF,
    proc_exit(code) {
      throw new WebAssembly.RuntimeError(`cfhighlight exited with ${code}`);
    },
  };
  const instance = new WebAssembly.Instance(module, {
    wasi_snapshot_preview1: wasi,
  });
  memory = instance.exports.memory;
  return instance.exports;
}

/** Escapes HTML special characters identically to `escape` in src/lib.rs. */
function escape(text) {
  return text.replace(/[&<>"]/g, (c) =>
    c === "&" ? "&amp;" : c === "<" ? "&lt;" : c === ">" ? "&gt;" : "&quot;",
  );
}

/**
 * Compiles and instantiates cfhighlight.wasm from bytes (ArrayBuffer/typed
 * array), a fetch Response, a WebAssembly.Module, or a promise of one.
 * Resolves to `{ highlight(code, options) }`.
 */
export async function load(source) {
  const module = await compile(source);
  let exports = instantiate(module);

  // Copies a UTF-8 string into linear memory and returns [ptr, byteLength].
  function put(instance, text) {
    const bytes = encoder.encode(text);
    const ptr = instance.cfh_alloc(bytes.length);
    new Uint8Array(instance.memory.buffer, ptr, bytes.length).set(bytes);
    return [ptr, bytes.length];
  }

  /**
   * Highlights `code` and returns an escaped HTML fragment.
   *
   * @param {string} code
   * @param {{ lang?: string, style?: "flat" | "scopes", prefix?: string }} [options]
   *   - `lang`: language name matching `--lang` (default `"auto"`)
   *   - `style`: `"flat"` (default) or `"scopes"`
   *   - `prefix`: CSS class prefix (default `"cfml-"` for flat, `""` for scopes)
   *
   * Throws on an unrecognized `lang` or `style`. Never throws on malformed code
   * input; parser errors or Wasm traps fall back to HTML-escaped plain text.
   */
  function highlight(code, { lang = "auto", style = "flat", prefix } = {}) {
    if (style !== "flat" && style !== "scopes") {
      throw new Error(`unknown style: ${style}`);
    }
    prefix ??= style === "flat" ? "cfml-" : "";
    const current = exports;
    const args = [];
    try {
      for (const text of [String(code), String(lang), String(prefix)]) {
        args.push(put(current, text));
      }
      const [[codePtr, codeLen], [langPtr, langLen], [prefixPtr, prefixLen]] =
        args;
      const out = current.cfh_highlight(
        codePtr,
        codeLen,
        langPtr,
        langLen,
        style === "scopes" ? 1 : 0,
        prefixPtr,
        prefixLen,
      );
      if (out === 0) throw new Error(`unknown language: ${lang}`);
      const len = current.cfh_result_len();
      return decoder.decode(new Uint8Array(current.memory.buffer, out, len));
    } catch (err) {
      if (!(err instanceof WebAssembly.RuntimeError)) throw err;
      // In Wasm, Rust panics trap instead of unwinding, bypassing catch_unwind.
      // Replace the tainted instance for future calls and fall back to escaped text.
      exports = instantiate(module);
      return escape(String(code).replaceAll("\r\n", "\n"));
    } finally {
      // Skip freeing if the instance trapped and was discarded above.
      if (exports === current) {
        for (const [ptr, len] of args) current.cfh_free(ptr, len);
      }
    }
  }

  return { highlight };
}
