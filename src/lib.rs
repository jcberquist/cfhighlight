//! Highlights CFML (and its embedded languages) to HTML using Sublime Text
//! syntaxes compiled into the binary by `build.rs`.
//!
//! Two output styles are supported:
//!
//! * [`Style::Flat`]: one `<span class="{prefix}{class}">` per token using the
//!   12 semantic classes in [`CLASSES`], matched via scope selectors so a
//!   stylesheet only needs 12 rules.
//! * [`Style::Scopes`]: nested `<span>` elements carrying the full TextMate
//!   scope names split into CSS classes.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::str::FromStr;

use syntect::easy::ScopeRegionIterator;
use syntect::highlighting::ScopeSelectors;
use syntect::parsing::{ParseState, Scope, ScopeStack, ScopeStackOp, SyntaxReference, SyntaxSet};

/// C-ABI exports for the WebAssembly build (loaded by `web/cfhighlight.mjs`).
#[cfg(target_family = "wasm")]
mod wasm;

/// Semantic token classes emitted by [`Style::Flat`] (without prefix).
pub const CLASSES: &[&str] = &[
    "comment", "string", "keyword", "sql", "literal", "number", "function", "tag", "attr", "hash",
    "scope", "type",
];

/// Maps TextMate scope selectors to flat CSS classes. When multiple selectors
/// match, the highest specificity wins (syntect's match power), with ties broken
/// by rule order. `keyword.operator` is handled separately before these rules so
/// only word operators (e.g. `AND`, `GT`, `new`) are highlighted.
const CLASS_RULES: &[(&str, &str)] = &[
    ("comment", "comment"),
    ("string", "string"),
    ("constant.character.escape", "string"),
    ("constant.character.escape.hash", "hash"),
    ("constant.numeric", "number"),
    ("constant.language", "literal"),
    ("keyword", "keyword"),
    ("storage.modifier", "keyword"),
    ("storage.type", "type"),
    ("storage.type.function", "keyword"),
    ("storage.type.class", "keyword"),
    ("storage.type.interface", "keyword"),
    ("storage.type.function.arrow", "keyword"),
    ("support.type", "type"),
    ("support.class", "type"),
    ("entity.name.class", "type"),
    ("entity.other.inherited-class", "type"),
    ("entity.name.function", "function"),
    ("support.function", "function"),
    ("variable.function", "function"),
    ("meta.function-call.method support.function", "function"),
    ("entity.name.tag", "tag"),
    ("punctuation.definition.tag", "tag"),
    (
        "meta.tag punctuation.separator.key-value - meta.tag.script",
        "tag",
    ),
    ("entity.other.attribute-name", "attr"),
    ("support.type.property-name", "attr"),
    ("meta.mapping.key string", "attr"),
    ("variable.language", "scope"),
    ("support.variable.scope", "scope"),
    ("punctuation.section.interpolation", "hash"),
    ("punctuation.definition.template-expression", "hash"),
    ("punctuation.section.embedded", "hash"),
    ("source.sql keyword - source.sql source.cfml", "sql"),
    ("source.sql storage - source.sql source.cfml", "sql"),
    ("source.sql support.function", "function"),
];

/// Maximum line length (in bytes, excluding `\n`) passed to the parser.
/// Longer lines are skipped and emitted HTML-escaped in their surrounding
/// scope. [`Lang::Json`] and [`Lang::Text`] are exempt.
///
/// Most lines parse in O(n) time, but a few constructs—embedded JS/CSS in
/// CFML and unterminated strings—trigger O(n²) behavior in syntect (~4 s for
/// a 16 KB minified `<script>` line, >30 s for 64 KB). At 1,000 bytes the
/// worst case stays around 20 ms while normal hand-written code is unaffected.
pub const MAX_LINE_LEN: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// Pick `Cfml` or `CfScript` from the first significant character.
    Auto,
    /// Tag-based CFML (`.cfm`), or a whole component in either syntax.
    Cfml,
    /// Bare CFScript statements.
    CfScript,
    Html,
    Js,
    Css,
    Sql,
    Json,
    Java,
    Text,
}

impl Lang {
    /// Returns whether [`MAX_LINE_LEN`] applies to this language. JSON has no
    /// embedded syntaxes and parses in linear time (so single-line JSON is
    /// highlighted in full), and plain text has no syntax rules.
    fn is_guarded(self) -> bool {
        !matches!(self, Lang::Json | Lang::Text)
    }
}

impl FromStr for Lang {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "auto" | "" => Lang::Auto,
            "cfml" | "cfm" | "cfc" | "tags" => Lang::Cfml,
            "cfscript" | "script" => Lang::CfScript,
            "html" => Lang::Html,
            "js" | "javascript" => Lang::Js,
            "css" => Lang::Css,
            "sql" => Lang::Sql,
            "json" => Lang::Json,
            "java" => Lang::Java,
            "text" | "plain" | "none" => Lang::Text,
            other => return Err(format!("unknown language: {other}")),
        })
    }
}

#[derive(Debug, Clone)]
pub enum Style {
    Flat { prefix: String },
    Scopes { prefix: String },
}

pub struct Highlighter {
    ss: SyntaxSet,
    rules: Vec<(ScopeSelectors, &'static str)>,
    operator: ScopeSelectors,
    sql: ScopeSelectors,
}

impl Default for Highlighter {
    fn default() -> Self {
        Self::new()
    }
}

impl Highlighter {
    pub fn new() -> Self {
        let ss = syntect::dumps::from_uncompressed_data(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/syntaxes.packdump"
        )))
        .expect("valid embedded syntax pack");
        let rules = CLASS_RULES
            .iter()
            .map(|(sel, class)| {
                (
                    ScopeSelectors::from_str(sel).expect("valid selector"),
                    *class,
                )
            })
            .collect();
        Highlighter {
            ss,
            rules,
            operator: ScopeSelectors::from_str("keyword.operator").unwrap(),
            sql: ScopeSelectors::from_str("source.sql - source.sql source.cfml").unwrap(),
        }
    }

    fn syntax(&self, code: &str, lang: Lang) -> &SyntaxReference {
        let scope = match lang {
            Lang::Auto => return self.syntax(code, detect(code)),
            Lang::Cfml => "embedding.cfml",
            Lang::CfScript => "source.cfml.script",
            Lang::Html => "text.html.basic",
            Lang::Js => "source.js.plain",
            Lang::Css => "source.css",
            Lang::Sql => "source.sql",
            Lang::Json => "source.json",
            Lang::Java => "source.java",
            Lang::Text => return self.ss.find_syntax_plain_text(),
        };
        self.ss
            .find_syntax_by_scope(Scope::new(scope).unwrap())
            .expect("syntax in pack")
    }

    /// Highlights `code` as an HTML fragment (without a `<pre>` wrapper).
    /// Never fails: parser errors or panics fall back to HTML-escaped plain text.
    /// Lines longer than [`MAX_LINE_LEN`] are skipped in guarded languages.
    pub fn highlight(&self, code: &str, lang: Lang, style: &Style) -> String {
        let code = normalize_newlines(code);
        let result = catch_unwind(AssertUnwindSafe(|| {
            let lines = self.parse(&code, lang)?;
            self.render(&lines, style)
        }));
        match result {
            Ok(Ok(html)) => html,
            Ok(Err(err)) => {
                if std::env::var_os("CFHIGHLIGHT_DEBUG").is_some() {
                    eprintln!("cfhighlight: {err}");
                }
                escape(&code)
            }
            Err(_) => escape(&code),
        }
    }

    /// Returns `(text, scopes)` for each token (used by `--tokens` to tune rules).
    pub fn tokens(&self, code: &str, lang: Lang) -> Result<Vec<(String, String)>, String> {
        let code = normalize_newlines(code);
        let lines = self.parse(&code, lang)?;
        let mut stack = ScopeStack::new();
        let mut out = Vec::new();
        for line in &lines {
            for (text, op) in ScopeRegionIterator::new(&line.ops, &line.text) {
                stack.apply(op).map_err(|e| e.to_string())?;
                if !text.is_empty() {
                    let scopes: Vec<String> =
                        stack.as_slice().iter().map(|s| s.build_string()).collect();
                    out.push((text.to_string(), scopes.join(" ")));
                }
            }
        }
        Ok(out)
    }

    fn parse<'a>(&self, code: &'a str, lang: Lang) -> Result<Vec<Line<'a>>, String> {
        let syntax = self.syntax(code, lang);
        let guarded = lang.is_guarded();
        let mut state = ParseState::new(syntax);
        let mut lines: Vec<Line<'a>> = Vec::new();
        // Maps syntect's 1-based parsed-line number (excluding skipped long
        // lines) back to its index in `lines`, for applying `output.replayed`.
        let mut parsed: Vec<usize> = Vec::new();

        // Sublime syntaxes expect a trailing '\n' on every line; if the final
        // line lacks one, we append a synthetic '\n' for parsing and strip it
        // during rendering.
        for raw in code.split_inclusive('\n') {
            let (text, synthetic) = if raw.ends_with('\n') {
                (Cow::Borrowed(raw), false)
            } else {
                (Cow::Owned(format!("{raw}\n")), true)
            };
            if guarded && text.len() - 1 > MAX_LINE_LEN {
                // Skip parsing overly long lines (see `MAX_LINE_LEN`). Empty
                // ops make the renderer emit the line in whatever scope is
                // already open (e.g. a comment or string), and parsing resumes
                // on the next line.
                lines.push(Line {
                    text,
                    ops: Vec::new(),
                    synthetic_newline: synthetic,
                });
                continue;
            }
            let output = state
                .parse_line(&text, &self.ss)
                .map_err(|e| e.to_string())?;
            // Apply retroactive scope updates when a cross-line `branch_point`
            // resolves and syntect replays earlier lines.
            for (number, ops) in output.replayed {
                let index = number
                    .checked_sub(1)
                    .and_then(|i| parsed.get(i))
                    .ok_or("replayed a line that was not parsed")?;
                check_ops(&ops, &lines[*index].text)?;
                lines[*index].ops = ops;
            }
            check_ops(&output.ops, &text)?;
            parsed.push(lines.len());
            lines.push(Line {
                text,
                ops: output.ops,
                synthetic_newline: synthetic,
            });
        }
        Ok(lines)
    }

    fn render(&self, lines: &[Line<'_>], style: &Style) -> Result<String, String> {
        match style {
            Style::Flat { prefix } => self.render_flat(lines, prefix),
            Style::Scopes { prefix } => render_scopes(lines, prefix),
        }
    }

    fn class_for(&self, stack: &[Scope], text: &str) -> &'static str {
        if self.operator.does_match(stack).is_some() {
            // Color word operators (`AND`, `GT`, `IS NOT`, `DOES NOT CONTAIN`),
            // leaving symbol operators (`+`, `==`, `&&`) unstyled.
            if !text.chars().all(|c| c.is_alphabetic() || c.is_whitespace()) {
                return "";
            }
            return if self.sql.does_match(stack).is_some() {
                "sql"
            } else {
                "keyword"
            };
        }
        let mut best: Option<(f64, &'static str)> = None;
        for (selector, class) in &self.rules {
            if let Some(power) = selector.does_match(stack) {
                if best.is_none_or(|(p, _)| power.0 > p) {
                    best = Some((power.0, class));
                }
            }
        }
        best.map(|(_, c)| c).unwrap_or("")
    }

    fn render_flat(&self, lines: &[Line<'_>], prefix: &str) -> Result<String, String> {
        let prefix = escape(prefix);
        let total_len: usize = lines.iter().map(|l| l.text.len()).sum();
        let mut stack = ScopeStack::new();
        let mut out = String::with_capacity(total_len * 2);
        // Class of the currently open `<span>`, or "" if none is open.
        let mut current = "";
        // Buffer whitespace until the next non-whitespace token so it only
        // goes inside a `<span>` when that token continues the same class.
        // This ensures spans never start or end on whitespace.
        let mut pending = String::new();
        for line in lines {
            let visible = line.visible_text().len();
            for (piece, op) in ScopeRegionIterator::new(&line.ops, &line.text) {
                stack.apply(op).map_err(|e| e.to_string())?;
                let piece = clip(piece, &line.text, visible);
                for (i, segment) in piece.split('\n').enumerate() {
                    if i > 0 {
                        // Never carry a span across a line break.
                        close(&mut out, &mut current);
                        escape_into(&mut out, &pending);
                        pending.clear();
                        out.push('\n');
                    }
                    let core = segment.trim();
                    if core.is_empty() {
                        pending.push_str(segment);
                        continue;
                    }
                    let start = segment.len() - segment.trim_start().len();
                    pending.push_str(&segment[..start]);
                    let class = self.class_for(stack.as_slice(), core);
                    if class != current {
                        close(&mut out, &mut current);
                    }
                    escape_into(&mut out, &pending);
                    pending.clear();
                    if class != current && !class.is_empty() {
                        let _ = write!(out, "<span class=\"{prefix}{class}\">");
                        current = class;
                    }
                    escape_into(&mut out, core);
                    let trailing = &segment[start + core.len()..];
                    pending.push_str(trailing);
                }
            }
        }
        close(&mut out, &mut current);
        escape_into(&mut out, &pending);
        Ok(out)
    }
}

struct Line<'a> {
    text: Cow<'a, str>,
    ops: Vec<(usize, ScopeStackOp)>,
    synthetic_newline: bool,
}

impl Line<'_> {
    fn visible_text(&self) -> &str {
        if self.synthetic_newline {
            &self.text[..self.text.len() - 1]
        } else {
            &self.text
        }
    }
}

fn normalize_newlines(code: &str) -> Cow<'_, str> {
    if code.contains("\r\n") {
        Cow::Owned(code.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(code)
    }
}

/// Clips a slice yielded by `ScopeRegionIterator` to the visible portion of
/// `line`, excluding any synthetic trailing newline.
fn clip<'a>(piece: &'a str, line: &str, visible_len: usize) -> &'a str {
    if piece.is_empty() {
        return "";
    }
    let Some(start) = (piece.as_ptr() as usize).checked_sub(line.as_ptr() as usize) else {
        return "";
    };
    let end = (start + piece.len()).min(visible_len);
    if start >= end {
        ""
    } else {
        &piece[..end - start]
    }
}

fn close(out: &mut String, current: &mut &str) {
    if !current.is_empty() {
        out.push_str("</span>");
        *current = "";
    }
}

fn render_scopes(lines: &[Line<'_>], prefix: &str) -> Result<String, String> {
    // Mirror the TextMate scope stack as nested `<span>` elements. Spans close
    // at every line break and reopen on the next line so each line is balanced.
    let prefix = escape(prefix);
    let total_len: usize = lines.iter().map(|l| l.text.len()).sum();
    let mut stack = ScopeStack::new();
    let mut out = String::with_capacity(total_len * 2);
    let mut rendered: Vec<Scope> = Vec::new();
    for line in lines {
        let text = line.visible_text();
        for (piece, op) in ScopeRegionIterator::new(&line.ops, &line.text) {
            stack.apply(op).map_err(|e| e.to_string())?;
            let piece = clip(piece, &line.text, text.len()).trim_end_matches('\n');
            if piece.is_empty() {
                continue;
            }
            let current = stack.as_slice();
            let common = rendered
                .iter()
                .zip(current)
                .take_while(|(a, b)| a == b)
                .count();
            for _ in common..rendered.len() {
                out.push_str("</span>");
            }
            rendered.truncate(common);
            for scope in &current[common..] {
                open_scope(&mut out, scope, &prefix);
                rendered.push(*scope);
            }
            escape_into(&mut out, piece);
        }
        for _ in 0..rendered.len() {
            out.push_str("</span>");
        }
        rendered.clear();
        if !line.synthetic_newline {
            out.push('\n');
        }
    }
    Ok(out)
}

fn open_scope(out: &mut String, scope: &Scope, prefix: &str) {
    out.push_str("<span class=\"");
    let name = scope.build_string();
    for (i, atom) in name.split('.').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(prefix);
        out.push_str(atom);
    }
    out.push_str("\">");
}

fn check_ops(ops: &[(usize, ScopeStackOp)], line: &str) -> Result<(), String> {
    let mut last = 0;
    for &(pos, _) in ops {
        if pos < last || pos > line.len() || !line.is_char_boundary(pos) {
            return Err("inconsistent scope operations".to_string());
        }
        last = pos;
    }
    Ok(())
}

/// Detects whether a CFML snippet should use the `cfml` or `cfscript` syntax.
/// After skipping a UTF-8 BOM, leading whitespace, and comments, anything
/// starting with `<` or a CFC/interface/import header uses `Lang::Cfml`
/// (whose syntax handles script CFCs as well); everything else uses `Lang::CfScript`.
pub fn detect(code: &str) -> Lang {
    let mut rest = code.strip_prefix('\u{feff}').unwrap_or(code);
    loop {
        rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix("<!---") {
            match r.find("--->") {
                Some(i) => rest = &r[i + 4..],
                None => return Lang::Cfml,
            }
        } else if let Some(r) = rest.strip_prefix("/*") {
            match r.find("*/") {
                Some(i) => rest = &r[i + 2..],
                None => return Lang::CfScript,
            }
        } else if let Some(r) = rest.strip_prefix("//") {
            rest = r.find('\n').map_or("", |i| &r[i..]);
        } else {
            break;
        }
    }
    if rest.starts_with('<') || starts_component(rest) {
        Lang::Cfml
    } else {
        Lang::CfScript
    }
}

/// Matches the script-component prefixes that `CFML.sublime-syntax` itself
/// recognizes, respecting word boundaries so identifiers like `componentName`
/// stay CFScript instead of falling through to HTML.
fn starts_component(rest: &str) -> bool {
    fn take_word(s: &str) -> (&str, &str) {
        let end = s
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$'))
            .unwrap_or(s.len());
        (&s[..end], &s[end..])
    }
    let (word, after) = take_word(rest);
    if word.eq_ignore_ascii_case("import") {
        return !after.is_empty() && after.starts_with(|c: char| c.is_whitespace());
    }
    let after = if word.eq_ignore_ascii_case("abstract") || word.eq_ignore_ascii_case("final") {
        let trimmed = after.trim_start();
        if trimmed.len() == after.len() {
            return false;
        }
        let (next, tail) = take_word(trimmed);
        if !next.eq_ignore_ascii_case("component") {
            return false;
        }
        tail
    } else if word.eq_ignore_ascii_case("component") || word.eq_ignore_ascii_case("interface") {
        after
    } else {
        return false;
    };
    after.starts_with('{') || after.starts_with(|c: char| c.is_whitespace())
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    escape_into(&mut out, text);
    out
}

fn escape_into(out: &mut String, text: &str) {
    let mut start = 0;
    for (i, b) in text.bytes().enumerate() {
        let escaped = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            _ => continue,
        };
        out.push_str(&text[start..i]);
        out.push_str(escaped);
        start = i + 1;
    }
    out.push_str(&text[start..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_rules_match_declared_classes() {
        for &(_, class) in CLASS_RULES {
            assert!(
                CLASSES.contains(&class),
                "CLASS_RULES emits undeclared class {class:?}"
            );
        }
        for &class in CLASSES {
            assert!(
                CLASS_RULES.iter().any(|&(_, c)| c == class),
                "declared class {class:?} is never emitted by CLASS_RULES"
            );
        }
    }
}
