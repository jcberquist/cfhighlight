# Changelog

## 0.1.0 — 2026-12-10

First release.

`cfhighlight` highlights CFML as HTML, including the languages CFML can
contain: HTML, CSS, JavaScript, SQL, JSON, and Java. The Sublime Text
syntaxes are compiled into the binary.

There are two output styles:

- `flat` puts each token in one `<span class="cfml-…">`, using a fixed set
  of twelve classes.
- `scopes` uses nested spans that carry the full scope names.

`--css` prints a default stylesheet for the flat classes, with a light theme
and a dark theme. It styles a monospace block, and the text colors meet
WCAG AA. `--page` writes a snippet as a complete HTML page with that
stylesheet, so you can open it in a browser.

Highlighting never fails on a snippet: one the parser cannot handle comes
back as escaped text. A line longer than 1,000 bytes is left unhighlighted
while the lines around it are highlighted; JSON has no such limit.

- `--json` highlights a batch of snippets in one call.
- `--tokens` prints the scopes of each token.
- `--version` prints the version.
- `--licenses` prints the licence notices built into the binary.

The release includes binaries for Linux (glibc and static musl, x86_64 and
arm64), Windows x86_64, and macOS (universal).

It also includes a WebAssembly build. `cfhighlight.wasm` and its loader,
`cfhighlight.mjs`, highlight in a browser or in Node 20 or newer, with the
same output as the binary. `cfhighlight.css` is included too.

The release's licence files include the notices for the C libraries linked
into the builds: musl for the static musl binaries (also printed by
`--licenses` in those builds), and wasi-libc for the WebAssembly module.
