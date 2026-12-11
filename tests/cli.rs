//! Integration tests for CLI flags, stdin highlighting, `--css`, `--page`,
//! and `--json`.

use std::io::{ErrorKind, Write};
use std::process::{Command, Stdio};

use cfhighlight::CLASSES;

fn cfhighlight(args: &[&str], stdin: &str) -> (bool, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cfhighlight"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run cfhighlight");
    // A run whose arguments are refused exits without reading stdin, and if
    // it has exited before this write the pipe is closed: the write then
    // fails with BrokenPipe, which is not an error of the run. Its exit
    // status and output, below, are what the tests check.
    if let Err(e) = child.stdin.take().unwrap().write_all(stdin.as_bytes()) {
        assert_eq!(e.kind(), ErrorKind::BrokenPipe, "write to stdin: {e}");
    }
    let out = child.wait_with_output().unwrap();
    (out.status.success(), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn version() {
    let (ok, out) = cfhighlight(&["--version"], "");
    assert!(ok);
    assert_eq!(out, format!("cfhighlight {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn licenses_name_every_file_the_release_ships() {
    let (ok, out) = cfhighlight(&["--licenses"], "");
    assert!(ok);
    let headings: Vec<&str> = out.lines().filter(|l| l.starts_with("==== ")).collect();
    let mut expected = vec![
        "==== LICENSE ====",
        "==== LICENSE-CFML ====",
        "==== LICENSE-Packages ====",
        "==== THIRD-PARTY-LICENSES.md ====",
    ];
    // Include the statically linked C library notice when applicable.
    if cfg!(target_env = "musl") {
        expected.push("==== LICENSE-musl ====");
    }
    if cfg!(target_os = "wasi") {
        expected.push("==== LICENSE-wasi-libc ====");
    }
    assert_eq!(headings, expected);
    assert!(out.contains("Oniguruma LICENSE"));
}

#[test]
fn snippet_on_stdin() {
    let (ok, out) = cfhighlight(&["--pre"], "x = 1;");
    assert!(ok);
    assert_eq!(
        out,
        "<pre class=\"cfml\"><code>x = <span class=\"cfml-number\">1</span>;</code></pre>"
    );
}

#[test]
fn stylesheet_colors_every_class_in_light_and_dark() {
    let (ok, out) = cfhighlight(&["--css"], "");
    assert!(ok);
    assert_eq!(out, include_str!("../cfhighlight.css"));
    let dark = out.find("@media (prefers-color-scheme: dark)").unwrap();
    let (light, dark) = out.split_at(dark);
    for class in CLASSES {
        let rule = format!(".cfml .cfml-{class} {{ color: ");
        assert!(light.contains(&rule), "no light rule for {class}");
        assert!(dark.contains(&rule), "no dark rule for {class}");
    }
}

#[test]
fn stylesheet_takes_the_prefix() {
    let (ok, out) = cfhighlight(&["--css", "--prefix", "hl-"], "");
    assert!(ok);
    assert!(out.contains(".cfml .hl-string { color: "));
    assert!(!out.contains(".cfml-"));
}

#[test]
fn page_wraps_the_snippet_with_the_stylesheet() {
    let (ok, out) = cfhighlight(&["--page"], "x = 1;");
    assert!(ok);
    assert!(out.starts_with("<!DOCTYPE html>\n"));
    assert!(out.contains("<title>cfhighlight</title>"));
    assert!(out.contains(include_str!("../cfhighlight.css")));
    assert!(out.contains(
        "<body>\n<pre class=\"cfml\"><code>x = <span class=\"cfml-number\">1</span>;</code></pre>\n</body>"
    ));
}

#[test]
fn page_and_css_are_flat_only() {
    for flag in ["--page", "--css"] {
        let (ok, out) = cfhighlight(&[flag, "--style", "scopes"], "x = 1;");
        assert!(!ok, "{flag} with --style scopes");
        assert_eq!(out, "");
    }
    for other in ["--json", "--tokens"] {
        let (ok, out) = cfhighlight(&["--page", other], "[]");
        assert!(!ok, "--page with {other}");
        assert_eq!(out, "");
    }
    let (ok, out) = cfhighlight(&["--json", "--tokens"], "[]");
    assert!(!ok, "--json with --tokens");
    assert_eq!(out, "");
}

#[test]
fn long_options_accept_equals_and_reject_extra_files() {
    let (ok, out) = cfhighlight(&["--lang=sql", "--prefix=hl-"], "SELECT 1");
    assert!(ok);
    assert_eq!(
        out,
        "<span class=\"hl-sql\">SELECT</span> <span class=\"hl-number\">1</span>"
    );

    let (ok, out) = cfhighlight(&["a.cfm", "b.cfm"], "");
    assert!(!ok);
    assert_eq!(out, "");
}

#[test]
fn json_batch_and_unknown_lang_fallback() {
    let input =
        r#"["x = 1;", {"code": "SELECT 1", "lang": "sql"}, {"code": "<b>", "lang": "unknown"}]"#;
    let (ok, out) = cfhighlight(&["--json"], input);
    assert!(ok);
    assert_eq!(
        out,
        r#"["x = <span class=\"cfml-number\">1</span>;","<span class=\"cfml-sql\">SELECT</span> <span class=\"cfml-number\">1</span>","&lt;b&gt;"]"#
    );
}
