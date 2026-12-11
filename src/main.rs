use std::io::{self, Read, Write};
use std::process;

use cfhighlight::{escape, Highlighter, Lang, Style};
use serde::Deserialize;

const USAGE: &str = "\
Usage: cfhighlight [OPTIONS] [FILE]

Highlights a code snippet (FILE, or stdin) and writes an HTML fragment to stdout.

Options:
  -l, --lang LANG     auto (default), cfml, cfscript, html, js, css, sql, json, java, text
                      auto: detects tag-based CFML, CFCs, or CFScript
  -s, --style STYLE   flat (default): <span class=\"cfml-string\"> etc.
                      scopes: nested spans with the full scope names
  -p, --prefix STR    class prefix (default \"cfml-\" for flat, \"\" for scopes)
      --pre           wrap the output in <pre class=\"cfml\"><code>...</code></pre>
      --page          write a complete HTML page with the default stylesheet (flat style only)
      --css           print the default stylesheet for the flat style (follows --prefix)
      --json          batch mode: read a JSON array of snippets (each a string or
                      {\"code\": ..., \"lang\": ...}) and write a JSON array of HTML strings
      --tokens        print each token with its scope stack (for debugging)
      --licenses      print bundled license notices (cfhighlight, syntaxes, and crates)
  -h, --help          show this help
  -V, --version       show the version
";

/// License notices embedded at compile time and printed by `--licenses`:
/// `cfhighlight` itself, both bundled syntax packs, and the generated crate
/// notices. Each section header matches the corresponding release asset name
/// so standalone binaries remain self-contained.
const LICENSES: &str = concat!(
    "==== LICENSE ====\n\n",
    include_str!("../LICENSE"),
    "\n==== LICENSE-CFML ====\n\n",
    include_str!("../syntaxes/LICENSE-CFML"),
    "\n==== LICENSE-Packages ====\n\n",
    include_str!("../syntaxes/LICENSE-Packages"),
    "\n==== THIRD-PARTY-LICENSES.md ====\n\n",
    include_str!("../THIRD-PARTY-LICENSES.md"),
);

/// License notice for statically linked C libraries (musl or wasi-libc),
/// appended to `--licenses` output. Dynamically linked builds omit this.
#[cfg(target_env = "musl")]
const LIBC_LICENSE: &str = concat!(
    "\n==== LICENSE-musl ====\n\n",
    include_str!("../licenses/LICENSE-musl"),
);
#[cfg(target_os = "wasi")]
const LIBC_LICENSE: &str = concat!(
    "\n==== LICENSE-wasi-libc ====\n\n",
    include_str!("../licenses/LICENSE-wasi-libc"),
);
#[cfg(not(any(target_env = "musl", target_os = "wasi")))]
const LIBC_LICENSE: &str = "";

/// Default stylesheet for `Style::Flat`, printed by `--css` and embedded by
/// `--page`. Written with the `.cfml-` prefix; [`stylesheet`] substitutes
/// custom prefixes.
const STYLESHEET: &str = include_str!("../cfhighlight.css");

/// Returns the default stylesheet with `.cfml-` token selectors rewritten to
/// use `prefix`. The `.cfml` wrapper selector stays unchanged.
fn stylesheet(prefix: &str) -> String {
    STYLESHEET.replace(".cfml-", &format!(".{prefix}"))
}

/// Renders a standalone HTML document around `body` (already wrapped in
/// `<pre class="cfml">`) with the given page title and embedded CSS.
fn page(title: &str, css: &str, body: &str) -> String {
    let title = escape(title);
    format!(
        "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<meta name=\"color-scheme\" content=\"light dark\">
<title>{title}</title>
<style>
body {{
  margin: 2rem auto;
  max-width: 70rem;
  padding: 0 1.5rem;
  background: #ffffff;
  color: #24292f;
  font-family: system-ui, -apple-system, sans-serif;
}}
@media (prefers-color-scheme: dark) {{
  body {{
    background: #0f1116;
    color: #e2e6ee;
  }}
}}
{css}</style>
</head>
<body>
{body}
</body>
</html>
"
    )
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Snippet {
    Code(String),
    Full { code: String, lang: Option<String> },
}

enum Input {
    Stdin,
    File(String),
}

fn write_stdout(f: impl FnOnce(&mut io::StdoutLock<'_>) -> io::Result<()>) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    match f(&mut stdout).and_then(|()| stdout.flush()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("cfhighlight: {err}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut lang = Lang::Auto;
    let mut style_name = "flat".to_string();
    let mut prefix: Option<String> = None;
    let mut pre = false;
    let mut page_out = false;
    let mut css = false;
    let mut json = false;
    let mut tokens = false;
    let mut input_source: Option<Input> = None;
    let mut literal_args = false;

    let mut set_input = |src: Input| -> Result<(), String> {
        if input_source.is_some() {
            return Err("expected at most one input file".into());
        }
        input_source = Some(src);
        Ok(())
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if literal_args {
            set_input(Input::File(arg))?;
            continue;
        }
        if arg == "--" {
            literal_args = true;
            continue;
        }
        if arg == "-" {
            set_input(Input::Stdin)?;
            continue;
        }

        // Split `--opt=val` once so long options accept both `--opt val` and `--opt=val`.
        let (flag, inline_val) = if arg.starts_with("--") {
            match arg.split_once('=') {
                Some((k, v)) => (k, Some(v.to_string())),
                None => (arg.as_str(), None),
            }
        } else {
            (arg.as_str(), None)
        };

        let take_value = |args: &mut std::iter::Skip<std::env::Args>,
                          inline: Option<String>|
         -> Result<String, String> {
            match inline {
                Some(v) => Ok(v),
                None => args.next().ok_or_else(|| format!("{flag} needs a value")),
            }
        };

        match flag {
            "-l" | "--lang" => lang = take_value(&mut args, inline_val)?.parse()?,
            "-s" | "--style" => style_name = take_value(&mut args, inline_val)?,
            "-p" | "--prefix" => prefix = Some(take_value(&mut args, inline_val)?),
            "--pre" if inline_val.is_none() => pre = true,
            "--page" if inline_val.is_none() => page_out = true,
            "--css" if inline_val.is_none() => css = true,
            "--json" if inline_val.is_none() => json = true,
            "--tokens" if inline_val.is_none() => tokens = true,
            "-h" | "--help" if inline_val.is_none() => {
                return write_stdout(|out| out.write_all(USAGE.as_bytes()));
            }
            "-V" | "--version" if inline_val.is_none() => {
                return write_stdout(|out| {
                    writeln!(out, "cfhighlight {}", env!("CARGO_PKG_VERSION"))
                });
            }
            "--licenses" if inline_val.is_none() => {
                return write_stdout(|out| {
                    out.write_all(LICENSES.as_bytes())?;
                    out.write_all(LIBC_LICENSE.as_bytes())
                });
            }
            a if a.starts_with('-') => return Err(format!("unknown option {arg}\n\n{USAGE}")),
            _ => set_input(Input::File(arg))?,
        }
    }

    let style = match style_name.as_str() {
        "flat" => Style::Flat {
            prefix: prefix.unwrap_or_else(|| "cfml-".into()),
        },
        "scopes" => Style::Scopes {
            prefix: prefix.unwrap_or_default(),
        },
        other => return Err(format!("unknown style: {other}")),
    };

    // The default stylesheet targets flat classes only; `--css` and `--page`
    // would produce unstyled output under `scopes`.
    let flat_prefix = match &style {
        Style::Flat { prefix } => Some(prefix.as_str()),
        Style::Scopes { .. } => None,
    };
    if css || page_out {
        let flag = if css { "--css" } else { "--page" };
        let Some(prefix) = flat_prefix else {
            return Err(format!("{flag} is for the flat style"));
        };
        if css {
            let text = stylesheet(prefix);
            return write_stdout(|out| out.write_all(text.as_bytes()));
        }
        if json || tokens {
            return Err(
                "--page highlights one snippet: it can't be used with --json or --tokens".into(),
            );
        }
    }
    if json && tokens {
        return Err("--json and --tokens cannot be used together".into());
    }

    let file = match &input_source {
        Some(Input::File(path)) => Some(path.as_str()),
        Some(Input::Stdin) | None => None,
    };
    let input = match file {
        Some(path) => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
        None => {
            let mut s = String::new();
            io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| e.to_string())?;
            s
        }
    };

    let hl = Highlighter::new();
    let wrap = |html: String| {
        if pre || page_out {
            format!("<pre class=\"cfml\"><code>{html}</code></pre>")
        } else {
            html
        }
    };

    if tokens {
        let toks = hl.tokens(&input, lang)?;
        write_stdout(|out| {
            for (text, scopes) in &toks {
                writeln!(out, "{text:?}\t{scopes}")?;
            }
            Ok(())
        })
    } else if json {
        let snippets: Vec<Snippet> =
            serde_json::from_str(&input).map_err(|e| format!("invalid JSON input: {e}"))?;
        let mut results = Vec::with_capacity(snippets.len());
        for snippet in snippets {
            let (code, snippet_lang) = match snippet {
                Snippet::Code(code) => (code, lang),
                // Fall back to plain text on unknown per-snippet languages (e.g.
                // from markdown code fences) rather than failing the whole batch.
                Snippet::Full { code, lang: l } => {
                    let l = l.map(|l| l.parse().unwrap_or(Lang::Text));
                    (code, l.unwrap_or(lang))
                }
            };
            results.push(wrap(hl.highlight(&code, snippet_lang, &style)));
        }
        write_stdout(|out| serde_json::to_writer(out, &results).map_err(io::Error::from))
    } else if page_out {
        let title = file
            .and_then(|f| std::path::Path::new(f).file_name()?.to_str())
            .unwrap_or("cfhighlight");
        let css = stylesheet(flat_prefix.unwrap_or_default());
        let body = wrap(hl.highlight(&input, lang, &style));
        let html = page(title, &css, &body);
        write_stdout(|out| out.write_all(html.as_bytes()))
    } else {
        let html = wrap(hl.highlight(&input, lang, &style));
        write_stdout(|out| out.write_all(html.as_bytes()))
    }
}
