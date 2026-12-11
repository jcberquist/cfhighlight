# cfhighlight

A fast, self-contained syntax highlighter for CFML (and its embedded languages:
HTML, CSS, JavaScript, SQL, JSON, and Java) that outputs HTML. Ships as a native
CLI binary for server-side highlighting and a
[WebAssembly module](#in-the-browser-webassembly) for browsers and Node.

Powered by [syntect](https://github.com/trishume/syntect) with Sublime Text
syntaxes compiled directly in (~2.6 MB native binary, ~1.7 MB `.wasm`; no
runtime data files needed).

## Quick start

Highlight a snippet from stdin:

```bash
echo -n 'left("Peter", 4)' | cfhighlight
```

```html
<span class="cfml-function">left</span>(<span class="cfml-string"
  >&quot;Peter&quot;</span
>, <span class="cfml-number">4</span>)
```

Render a file as a standalone HTML page with the built-in light/dark stylesheet:

```bash
cfhighlight --page Application.cfc > preview.html
```

## Install

### Prebuilt binaries

Download the binary for your platform from the
[latest release](https://github.com/jcberquist/cfhighlight/releases/latest),
place it on your `PATH` as `cfhighlight` (`cfhighlight.exe` on Windows), and
make it executable.

For example, on Linux x86_64:

```bash
curl -fL -o ~/.local/bin/cfhighlight \
  https://github.com/jcberquist/cfhighlight/releases/latest/download/cfhighlight_linux_x86_64
chmod +x ~/.local/bin/cfhighlight
```

| Release asset                    | Platform                                 |
| -------------------------------- | ---------------------------------------- |
| `cfhighlight_linux_x86_64`       | Linux x86_64 (glibc)                     |
| `cfhighlight_linux_x86_64_musl`  | Linux x86_64, static (musl)              |
| `cfhighlight_linux_arm64`        | Linux arm64 (glibc)                      |
| `cfhighlight_linux_arm64_musl`   | Linux arm64, static (musl)               |
| `cfhighlight_windows_x86_64.exe` | Windows x86_64                           |
| `cfhighlight_macos`              | macOS universal (arm64 + x86_64, 10.13+) |

- **Static Linux builds (`musl`):** run on any Linux distribution regardless of
  glibc version. Output is identical, though musl's allocator makes startup ~1.5
  ms slower and large batches roughly 10% slower.
- **WebAssembly:** each release also includes `cfhighlight.wasm`, its loader
  `cfhighlight.mjs`, and the default stylesheet `cfhighlight.css` for browsers
  and Node (see [In the browser (WebAssembly)](#in-the-browser-webassembly)).
- **License files:** each release includes all six license files covering
  `cfhighlight`, the syntaxes, crate dependencies, and statically linked C
  libraries (see [License](#license)).

### With Cargo

Requires Rust 1.89+ and a C compiler to build Oniguruma (`build-essential` on
Linux, Xcode Command Line Tools on macOS, or Visual Studio C++ Build Tools on
Windows):

```bash
cargo install --locked --git https://github.com/jcberquist/cfhighlight
```

Or from a local checkout:

```bash
cargo install --locked --path .
```

> `cfhighlight` is not published on crates.io because it pins a git revision of
> `syntect` with `branch_point` support required by the CFML syntax.

## Usage

```text
cfhighlight [OPTIONS] [FILE]
```

Reads from `FILE` (or stdin if omitted or `-`) and writes an HTML fragment to
stdout. Long options accept either `--opt value` or `--opt=value`; use `--`
before filenames starting with `-`.

| Option              | Description                                                                                             |
| ------------------- | ------------------------------------------------------------------------------------------------------- |
| `-l, --lang LANG`   | Syntax to use: `auto` (default), `cfml`, `cfscript`, `html`, `js`, `css`, `sql`, `json`, `java`, `text` |
| `-s, --style STYLE` | Output style: `flat` (default) or `scopes`                                                              |
| `-p, --prefix STR`  | CSS class prefix (default `"cfml-"` for `flat`, `""` for `scopes`)                                      |
| `--pre`             | Wrap output in `<pre class="cfml"><code>...</code></pre>`                                               |
| `--page`            | Write a complete HTML page with the default stylesheet (`flat` style only; respects `--prefix`)         |
| `--css`             | Print the default stylesheet (`flat` style only; respects `--prefix`)                                   |
| `--json`            | Batch mode: read a JSON array of snippets and write a JSON array of HTML strings                        |
| `--tokens`          | Print each token with its scope stack (useful for debugging rules)                                      |
| `--licenses`        | Print all bundled license notices                                                                       |
| `-h, --help`        | Show help                                                                                               |
| `-V, --version`     | Show version                                                                                            |

## Language detection

With `--lang auto` (the default), `cfhighlight` skips leading whitespace and
comments (`<!--- --->`, `/* */`, `//`), then picks a syntax:

- Starts with `<` → **tag-based CFML** (`cfml`)
- Starts with `component`, `abstract component`, `final component`, `interface`,
  or `import` → **CFC** (`cfml`)
- Anything else → **CFScript** (`cfscript`)

Pass `--lang` explicitly for non-CFML snippets or to override detection.

## Output styles

### `flat` (default)

Emits a single `<span class="cfml-…">` per token using 12 semantic classes, so a
stylesheet only needs 12 rules.

- Spans **never cross line breaks** and **never start or end on whitespace**.
- Operators are only highlighted when written as words (`AND`, `GT`, `IS NOT`,
  `DOES NOT CONTAIN`, `new`); symbol operators (`+`, `==`, `&&`) stay unstyled.
- Scope-to-class mappings live in `CLASS_RULES` in [`src/lib.rs`](src/lib.rs).
  Use `--tokens` to inspect a snippet's TextMate scopes when tuning rules.

### `scopes`

Emits nested `<span>` elements carrying the full TextMate scope names split into
CSS classes (e.g. `<span class="string quoted double cfml">`). Use this if you
already have a TextMate-scope stylesheet. `--css` and `--page` do not apply to
`scopes`.

## Styling the output

Print the default stylesheet ([`cfhighlight.css`](cfhighlight.css)) to include
in your site or customize:

```bash
cfhighlight --css > cfhighlight.css
cfhighlight --css --prefix hl- > hl.css   # styles .hl-string, .hl-keyword, etc.
```

How the default stylesheet works:

- Token rules are scoped under `.cfml` (the wrapper class emitted by `--pre`),
  which stays `.cfml` regardless of `--prefix`.
- `.cfml` sets the background, base text color, border, padding, and monospace
  font. If you write your own wrapper element instead of using `--pre`, give it
  `class="cfml"`.
- Includes light and dark themes switched via `prefers-color-scheme`, with WCAG
  AA contrast (>= 4.5:1) for all text colors.
- `--page` renders a single snippet inside a full HTML document with this
  stylesheet embedded (cannot be combined with `--json`, `--tokens`, or
  `--style scopes`).

### Flat classes

| Class      | Matches                                                         | Examples                                          |
| ---------- | --------------------------------------------------------------- | ------------------------------------------------- |
| `comment`  | Comments                                                        | `// note`, `<!--- note --->`                      |
| `string`   | String literals, including quotes and escapes                   | `"a""b"`, `'x'`                                   |
| `hash`     | Interpolation delimiters and escaped `##`                       | `#` in `#name#`, JS `${ }`                        |
| `keyword`  | Keywords, modifiers, and word operators                         | `if`, `var`, `public`, `function`, `GT`, `IS NOT` |
| `sql`      | SQL keywords in `<cfquery>` and SQL strings                     | `SELECT`, `FROM`, `WHERE`                         |
| `literal`  | Language constants                                              | `true`, `false`, `null`                           |
| `number`   | Numbers and CSS values with units                               | `42`, `1.5`, `4px`                                |
| `function` | Function declarations, calls, and built-ins                     | `greet`, `isNull`, `trim`                         |
| `tag`      | Tag names, angle brackets, attribute `=`, CSS element selectors | `<cfset`, `>`, `</p>`                             |
| `attr`     | Attribute names, CSS property names, JSON keys                  | `name`, `color`, `"key"`                          |
| `scope`    | CFML scopes and language variables                              | `arguments`, `variables`, `this`, `url`           |
| `type`     | Type and class names                                            | `string`, `numeric`, `new Foo()`                  |

Unmarked text (identifiers, punctuation, symbol operators) inherits the
wrapper's base text color.

### Writing your own stylesheet

- **Pair background and foreground colors** on the same wrapper element so token
  colors always sit on the background they were designed for.
- **Define rules for all 12 classes**, even when some share a color (the default
  theme shares amber for `literal`/`number`, teal for `sql`/`attr`, and coral
  for `tag`/`scope`).
- **Custom dark-mode toggles:** the default stylesheet only uses
  `@media (prefers-color-scheme: dark)`. If your site switches themes with a
  class or attribute (e.g. `html.dark`), copy the CSS and move the dark rules
  under your own selector.
- **Line wrapping / line numbers:** because spans never cross `\n`, you can
  safely split highlighted HTML on newlines to add line numbers or highlight
  specific lines.
- **Stability:** the set of 12 classes and what they match is part of the output
  contract; any changes are documented in [`CHANGELOG.md`](CHANGELOG.md).

## Batch mode (`--json`)

Process startup takes ~10 ms (mostly loading the compiled syntax pack). When
highlighting many snippets—for example, generating documentation—pass them all
in a single invocation with `--json` (~1,700 snippets run in ~0.3 s).

- **Input:** a JSON array where each element is either a code string (uses
  `--lang`) or `{"code": "...", "lang": "..."}` (`lang` is optional and defaults
  to `--lang`).
- **Output:** a JSON array of HTML strings in the same order.
- An unrecognized `lang` value in an item falls back to `text` (HTML-escaped,
  unhighlighted) instead of failing the batch.

```bash
echo '["x = 1;", {"code": "SELECT 1", "lang": "sql"}]' | cfhighlight --json
```

```json
[
  "x = <span class=\"cfml-number\">1</span>;",
  "<span class=\"cfml-sql\">SELECT</span> <span class=\"cfml-number\">1</span>"
]
```

## In the browser (WebAssembly)

`cfhighlight` is also built as a WebAssembly module (`wasm32-wasip1`, with
Oniguruma included) for highlighting in browsers and Node 20+. It produces
byte-for-byte identical output to the CLI.

Each release includes three assets for web and Node use:

- `cfhighlight.wasm` (~1.7 MB; ~620 KB gzipped) — the compiled highlighter
- `cfhighlight.mjs` — a zero-dependency ES module loader that supplies the
  minimal WASI imports itself (no WASI runtime needed)
- `cfhighlight.css` — the default stylesheet for the `flat` style

In a browser:

```html
<link rel="stylesheet" href="cfhighlight.css" />
<pre class="cfml"><code id="out"></code></pre>
<script type="module">
  import { load } from "./cfhighlight.mjs";
  const cfhighlight = await load(fetch("cfhighlight.wasm"));
  document.getElementById("out").innerHTML =
    cfhighlight.highlight('left("Peter", 4)');
</script>
```

In Node, pass the `.wasm` bytes directly:

```js
import { readFile } from "node:fs/promises";
import { load } from "./cfhighlight.mjs";

const cfhighlight = await load(await readFile("cfhighlight.wasm"));
cfhighlight.highlight("<cfset x = 1>", { lang: "cfml" });
```

### JavaScript API

- **`await load(source)`** — compiles and instantiates the module, resolving to
  `{ highlight }`. `source` can be an `ArrayBuffer` or typed array, a `fetch`
  `Response` (or a promise of either), or a compiled `WebAssembly.Module`. Load
  once and reuse the returned object: the first `highlight()` call decodes the
  syntax pack (a few milliseconds), and subsequent calls only highlight.
- **`highlight(code, options)`** — synchronously returns an escaped HTML
  fragment (safe to assign to `innerHTML`). All options are optional and match
  the CLI flags:
  - `lang`: same values as `--lang` (default `"auto"`)
  - `style`: `"flat"` (default) or `"scopes"`
  - `prefix`: CSS class prefix (default `"cfml-"` for `flat`, `""` for `scopes`)
- **Errors:** throws if `lang` or `style` is unrecognized (or if `fetch` returns
  a non-OK response). Malformed code input never throws—see
  [Error handling](#error-handling).
- **Wrapper element:** there is no `--pre` option; wrap the returned fragment in
  `<pre class="cfml"><code>...</code></pre>` yourself, as shown above.
- **Streaming compilation:** serve `cfhighlight.wasm` with
  `Content-Type: application/wasm` so browsers compile it while downloading;
  other content types still work but wait for the full download first.

## Error handling

- **Never fails on code input:** if the syntax parser hits an error on a
  snippet, `cfhighlight` falls back to HTML-escaped plain text. In WebAssembly,
  where panics abort the instance rather than unwinding, the loader catches the
  trap, returns the escaped text, and starts a fresh instance for subsequent
  calls.
- **Long lines:** lines over 1,000 bytes (excluding the newline) are skipped by
  the parser to avoid quadratic backtracking on minified JS/CSS embedded in CFML
  or unterminated strings. A skipped line is still emitted
  HTML-escaped—inheriting the surrounding scope (such as an open comment or
  string)—and highlighting resumes on the next line. `json` and `text` have no
  line-length limit, so single-line JSON is highlighted in full.
- **UTF-8 input (CLI):** non-UTF-8 files or stdin fail with an error on stderr
  and exit status 1, writing nothing to stdout.
- **Debugging (CLI only):** set `CFHIGHLIGHT_DEBUG=1` to log parser error
  details to stderr.
- **Preserves text:** CRLF (`\r\n`) line endings are normalized to LF (`\n`);
  snippet text is otherwise never modified.

## Building from source

`build.rs` compiles the Sublime Text syntaxes in `syntaxes/CFML/` (CFML,
CFScript, HTML (CFML)) and `syntaxes/Packages/` (HTML, CSS, JavaScript, SQL,
JSON, Java) into an embedded syntax pack at build time.

```bash
cargo build --locked --release   # outputs target/release/cfhighlight
cargo test --locked
```

The project targets stable Rust (`rust-toolchain.toml`). Static musl binaries
are built in CI (`.github/workflows/release.yml`) with `musl-gcc`. See
[`AGENTS.md`](AGENTS.md) for the full check gate and release process.

### WebAssembly module

Building the `.wasm` module requires the `wasm32-wasip1` Rust target and
[wasi-sdk](https://github.com/WebAssembly/wasi-sdk) (whose clang and WASI
sysroot compile Oniguruma, discovered via `WASI_SDK_PATH`):

```bash
rustup target add wasm32-wasip1
export WASI_SDK_PATH=/path/to/wasi-sdk-34.0-x86_64-linux
cargo rustc --lib --crate-type cdylib --release --target wasm32-wasip1 --locked
# outputs target/wasm32-wasip1/release/cfhighlight.wasm
```

To verify the module's output against the CLI (requires Node 20+):

```bash
cargo build --locked && node --test web/test.mjs
```

## License

`cfhighlight` is licensed under the MIT License. Compiled syntaxes, Rust/C crate
dependencies (including Oniguruma's BSD-licensed regex engine), and—in static
and WebAssembly builds—the C library are linked directly into the release
artifacts:

- [`LICENSE`](LICENSE) — `cfhighlight` (MIT)
- [`syntaxes/LICENSE-CFML`](syntaxes/LICENSE-CFML) — CFML Sublime Text syntax
  (MIT)
- [`syntaxes/LICENSE-Packages`](syntaxes/LICENSE-Packages) — Sublime HQ Packages
  syntaxes
- [`THIRD-PARTY-LICENSES.md`](THIRD-PARTY-LICENSES.md) — generated notices for
  all Rust and C crate dependencies
- [`licenses/LICENSE-musl`](licenses/LICENSE-musl) — musl C library linked into
  the static Linux binaries (MIT)
- [`licenses/LICENSE-wasi-libc`](licenses/LICENSE-wasi-libc) — wasi-libc linked
  into the WebAssembly module (MIT, with parts from musl, cloudlibc, and others)

Run `cfhighlight --licenses` to print all notices bundled in a native binary
(static musl builds include `LICENSE-musl`). When redistributing
`cfhighlight.wasm`, include `LICENSE`, `LICENSE-CFML`, `LICENSE-Packages`,
`THIRD-PARTY-LICENSES.md`, and `LICENSE-wasi-libc`.
