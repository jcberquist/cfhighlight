# Working in this repository

`cfhighlight` highlights CFML snippets to HTML with syntect and the Sublime
Text syntaxes in `syntaxes/`. The user-facing documentation is `README.md`;
it is also the contract for the command line and the output (the flat
classes, the batch format, the error behaviour). Keep it true: a change in
behaviour is a change in the README and, for a user-visible one, in
`CHANGELOG.md` too.

- `build.rs` compiles `syntaxes/` into a syntax pack embedded in the
  binary, and fails the build if a context reference is unresolved or a
  scope the highlighter looks up is missing.
- `src/lib.rs` is the library: language detection, the scope selector to
  class rules (`CLASS_RULES`), and the two renderers.
- `src/main.rs` is the command line over it.
- `cfhighlight.css` is the default stylesheet, embedded for `--css` and
  `--page`. It has a rule for every flat class in both themes (a test checks
  it), so a class added to `CLASSES` needs a color there in each.
- `tests/highlight.rs` tests the library's output byte for byte;
  `tests/cli.rs` the binary's flags.
- `src/wasm.rs` is the WebAssembly module's C-ABI over the library,
  compiled for wasm targets only; the module is the library built as a
  cdylib for `wasm32-wasip1` (`cargo rustc --lib --crate-type cdylib`, no
  second crate). `web/cfhighlight.mjs` loads it in a browser or Node and
  supplies its WASI imports; `web/test.mjs` (`node --test web/test.mjs`)
  checks it against the binary's output.

## The gate

Every change passes all of this before it is committed (`mise run check`
runs it); CI (`.github/workflows/ci.yml`) runs the same, the tests also on
macOS and Windows:

```text
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

and `THIRD-PARTY-LICENSES.md` must be current (below).

CI's `wasm` job also builds the WebAssembly module and runs its tests.
Locally that is `mise run wasm`, which needs the `wasm32-wasip1` target,
Node 20+ and [wasi-sdk](https://github.com/WebAssembly/wasi-sdk) in
`WASI_SDK_PATH` (the `cc` crate compiles Oniguruma with its clang and
sysroot); run it after a change to `src/wasm.rs`, `web/` or the build. CI
installs the wasi-sdk release pinned, with its checksum, in
`.github/actions/wasi-sdk/action.yml`.

`Cargo.lock` is committed and must not change under `--locked`. syntect is
a git dependency pinned to one revision of its master branch: no release
has the `branch_point` support the CFML syntax needs. The revision is
written twice in `Cargo.toml` (dependency and build dependency); bump them
together.

## Licence notices

`THIRD-PARTY-LICENSES.md`, the licence notices of every crate in the
binary, is generated from `Cargo.lock` by [`cargo
about`](https://github.com/EmbarkStudios/cargo-about) (`cargo install
--locked --version 0.9.2 --features cli cargo-about`) with `about.toml` (the
accepted licences, the release targets, the pinned texts) and `about.hbs`
(the layout). Never edit it by hand: after a change to `Cargo.lock`, run

```text
cargo about generate --locked --fail -o THIRD-PARTY-LICENSES.md about.hbs
```

(`mise run licenses`) and review the diff. The binary embeds the file for
`--licenses`, so a stale one is built in. A warning from the tool is a
problem to fix in `about.toml`, not noise; CI regenerates the file, fails on
any warning and on any difference. A new dependency under a licence that
`accepted` does not list fails the generation: that is a decision to take,
in the file's comments.

The syntaxes keep their own licences, `syntaxes/LICENSE-CFML` and
`syntaxes/LICENSE-Packages`; a syntax added from elsewhere brings its
licence, which is added to `--licenses` (`src/main.rs`) and the release
assets (`.github/workflows/release.yml`).

The Rust toolchain links a C library statically into two kinds of build,
and its notice ships with them: musl into the musl binaries
(`licenses/LICENSE-musl`, which `--licenses` prints in those builds) and
wasi-libc into the WebAssembly module (`licenses/LICENSE-wasi-libc`). Each
file names the version its texts come from; when the toolchain moves to
another (Rust's release notes say when the bundled musl or wasi-libc
changes), update the texts. The other builds link the system's C library
dynamically. LLVM's runtime pieces in them (libunwind, the start-up
objects) are under Apache-2.0 WITH LLVM-exception and need no notice.

## Releases

The version is `Cargo.toml`'s. To release: move the `CHANGELOG.md` entry
from "unreleased" to the date, bump the version if needed, commit, push
`master`, then tag the commit `v<version>` and push the tag.
`.github/workflows/release.yml` runs the whole CI, builds every platform and
creates the GitHub release with the binaries, the WebAssembly module with
its loader and `cfhighlight.css`, and the six licence files. A manual run of
the workflow is a dry run: it builds and uploads the assets as artifacts
without releasing.

## Rules

- Highlighting never fails on input: a snippet the parser errors on comes
  back HTML-escaped. Keep it that way. In WebAssembly a panic aborts the
  module instead of unwinding, so there the loader keeps the promise: it
  returns the escaped code and starts a fresh instance.
- Highlighting stays within bounds on any input. syntect parses some
  lines (JavaScript or CSS embedded in CFML, an unterminated string) in
  time proportional to the square of their length: `MAX_LINE_LEN` in
  `src/lib.rs` is the guard, and the README states it. A change to the
  parsing loop, the syntaxes or the syntect revision is checked against
  long lines and runs of them (single lines of 10 KB to 100 KB, and
  hundreds of lines just under the limit, of identifiers, calls and
  minified code in each language), every run under a memory cap and a
  timeout: at an earlier syntect revision a 48 KB line of Java took all
  the machine's memory.
- A syntect revision can change the output of both styles (scope names in
  `scopes`, the tokens a syntax finds in `flat`), and what the WebAssembly
  module imports from WASI, which `web/cfhighlight.mjs` must supply: after
  a bump, compare the output over real code and run `mise run wasm`.
- The output is escaped HTML; the text of a snippet is never changed apart
  from CRLF becoming LF.
- Oniguruma is the one C dependency (syntect's `regex-onig`). Adding
  another dependency with a C build is a design change: the release builds
  need a C compiler for every target.
- Comments explain what the code does and why, for a reader of this
  repository alone.
- Commit messages describe the change and its reason in their own words. A
  commit written by an AI agent ends with a `Co-Authored-By:` trailer naming
  the agent.
