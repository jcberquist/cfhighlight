use cfhighlight::{detect, Highlighter, Lang, Style, MAX_LINE_LEN};

fn flat() -> Style {
    Style::Flat {
        prefix: "cfml-".into(),
    }
}

fn strip(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

#[test]
fn script_snippet() {
    let hl = Highlighter::new();
    let html = hl.highlight("left(\"Peter\", 4)", Lang::Auto, &flat());
    assert_eq!(
        html,
        "<span class=\"cfml-function\">left</span>(<span class=\"cfml-string\">&quot;Peter&quot;</span>, <span class=\"cfml-number\">4</span>)"
    );
}

#[test]
fn tag_snippet() {
    let hl = Highlighter::new();
    let html = hl.highlight("<cfset x = \"#y#\">\n", Lang::Auto, &flat());
    assert_eq!(
        html,
        "<span class=\"cfml-tag\">&lt;cfset</span> x = <span class=\"cfml-string\">&quot;</span><span class=\"cfml-hash\">#</span>y<span class=\"cfml-hash\">#</span><span class=\"cfml-string\">&quot;</span><span class=\"cfml-tag\">&gt;</span>\n"
    );
}

#[test]
fn word_operators_only() {
    let hl = Highlighter::new();
    let html = hl.highlight(
        "a = b AND c > d OR e DOES NOT CONTAIN f AND g IS NOT h",
        Lang::CfScript,
        &flat(),
    );
    assert!(html.contains("<span class=\"cfml-keyword\">AND</span>"));
    assert!(html.contains("<span class=\"cfml-keyword\">DOES NOT CONTAIN</span>"));
    assert!(html.contains("<span class=\"cfml-keyword\">IS NOT</span>"));
    assert!(html.contains(" c &gt; d "));
    assert!(html.starts_with("a = b "));
}

#[test]
fn sql_in_query() {
    let hl = Highlighter::new();
    let html = hl.highlight(
        "<cfquery name=\"q\">SELECT id FROM t WHERE a = 1 AND b = #function() { return 2; }()#</cfquery>",
        Lang::Auto,
        &flat(),
    );
    assert!(html.contains("<span class=\"cfml-sql\">SELECT</span>"));
    assert!(html.contains("<span class=\"cfml-sql\">AND</span>"));
    assert!(html.contains("<span class=\"cfml-keyword\">return</span>"));
}

#[test]
fn text_round_trips() {
    let hl = Highlighter::new();
    for code in [
        "",
        "x = 1;",
        "x = 1;\n",
        "\n\n  y = \"a & <b>\";\n",
        "<cfoutput>##x## #y#</cfoutput>",
        "<!--- unclosed comment",
        "component {\n  function f() { return 1; }\n}\n",
        "<cfscript>\n  écrire = \"ünïcödé\";\n</cfscript>",
    ] {
        for style in [
            flat(),
            Style::Scopes {
                prefix: String::new(),
            },
        ] {
            let html = hl.highlight(code, Lang::Auto, &style);
            assert_eq!(strip(&html), code, "{style:?}: {html}");
        }
    }
}

#[test]
fn crlf_is_normalized() {
    let hl = Highlighter::new();
    assert_eq!(
        strip(&hl.highlight("x = 1;\r\ny = 2;\r\n", Lang::Auto, &flat())),
        "x = 1;\ny = 2;\n"
    );
}

#[test]
fn spans_close_at_line_ends() {
    let hl = Highlighter::new();
    let html = hl.highlight("/* one\ntwo */\nx = \"a\nb\";", Lang::CfScript, &flat());
    for line in html.lines() {
        assert_eq!(
            line.matches("<span").count(),
            line.matches("</span>").count(),
            "{line}"
        );
    }
}

#[test]
fn auto_detection() {
    assert_eq!(detect("x = 1;"), Lang::CfScript);
    assert_eq!(detect("  <cfset x = 1>"), Lang::Cfml);
    assert_eq!(detect("\u{feff}<cfset x = 1>"), Lang::Cfml);
    assert_eq!(detect("<!--- note --->\n<cfset x = 1>"), Lang::Cfml);
    assert_eq!(detect("// note\n<cfset x = 1>"), Lang::Cfml);
    assert_eq!(detect("/* note */ x = 1;"), Lang::CfScript);
    assert_eq!(detect("component accessors=true {}"), Lang::Cfml);
    assert_eq!(detect("component{}"), Lang::Cfml);
    assert_eq!(detect("abstract   component {}"), Lang::Cfml);
    assert_eq!(detect("final component {}"), Lang::Cfml);
    assert_eq!(detect("interface {}"), Lang::Cfml);
    assert_eq!(detect("import foo.bar;"), Lang::Cfml);
    // Identifiers that merely start with component/interface stay CFScript.
    assert_eq!(detect("componentName = \"foo\";"), Lang::CfScript);
    assert_eq!(detect("interfaceId = 1;"), Lang::CfScript);
    assert_eq!(detect("imported = true;"), Lang::CfScript);
}

#[test]
fn prefix_is_escaped_in_html_attributes() {
    let hl = Highlighter::new();
    let style = Style::Flat {
        prefix: "a\"b-".into(),
    };
    let html = hl.highlight("1", Lang::CfScript, &style);
    assert_eq!(html, "<span class=\"a&quot;b-number\">1</span>");
}

#[test]
fn other_languages() {
    let hl = Highlighter::new();
    for (lang, code) in [
        (Lang::Js, "const a = 1; // hi"),
        (Lang::Css, "a { color: red; }"),
        (Lang::Sql, "SELECT 1"),
        (Lang::Json, "{\"a\": [1, true]}"),
        (Lang::Java, "class A { int x = 1; }"),
        (Lang::Html, "<p class=\"x\">hi</p>"),
    ] {
        let html = hl.highlight(code, lang, &flat());
        assert!(html.contains("<span"), "{lang:?}: {html}");
        assert_eq!(strip(&html), code);
    }
}

fn scopes() -> Style {
    Style::Scopes {
        prefix: String::new(),
    }
}

#[test]
fn a_line_at_the_limit_is_highlighted() {
    let hl = Highlighter::new();
    let line = format!("x = \"{}\";", "a".repeat(MAX_LINE_LEN - 7));
    assert_eq!(line.len(), MAX_LINE_LEN);
    let html = hl.highlight(&line, Lang::CfScript, &flat());
    assert!(html.starts_with("x = <span class=\"cfml-string\">&quot;aaa"));
}

#[test]
fn a_longer_line_is_not_highlighted() {
    let hl = Highlighter::new();
    let filler = "a".repeat(MAX_LINE_LEN - 6);
    let long = format!("x = \"{filler}\";");
    assert_eq!(long.len(), MAX_LINE_LEN + 1);
    // Surrounding lines still highlight normally, with or without a trailing newline.
    let code = format!("a = 1;\n{long}\nb = 2;\n");
    assert_eq!(
        hl.highlight(&code, Lang::CfScript, &flat()),
        format!(
            "a = <span class=\"cfml-number\">1</span>;\nx = &quot;{filler}&quot;;\nb = <span class=\"cfml-number\">2</span>;\n"
        )
    );
    assert_eq!(
        hl.highlight(&long, Lang::CfScript, &flat()),
        format!("x = &quot;{filler}&quot;;")
    );
    // In scopes style, the skipped line inherits whatever scopes are currently open.
    let html = hl.highlight(&code, Lang::CfScript, &scopes());
    let lines: Vec<&str> = html.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains("<span class=\"constant numeric cfml\">1</span>"));
    assert_eq!(
        lines[1],
        format!("<span class=\"source cfml script\">x = &quot;{filler}&quot;;</span>")
    );
    assert!(lines[2].contains("<span class=\"constant numeric cfml\">2</span>"));
}

#[test]
fn a_longer_line_keeps_the_color_it_starts_in() {
    let hl = Highlighter::new();
    let long = "note ".repeat(MAX_LINE_LEN / 5 + 1);
    let long = long.trim_end();
    assert!(long.len() > MAX_LINE_LEN);
    let code = format!("/*\n{long}\n*/ x = 1;");
    assert_eq!(
        hl.highlight(&code, Lang::CfScript, &flat()),
        format!(
            "<span class=\"cfml-comment\">/*</span>\n<span class=\"cfml-comment\">{long}</span>\n<span class=\"cfml-comment\">*/</span> x = <span class=\"cfml-number\">1</span>;"
        )
    );
}

#[test]
fn json_has_no_line_limit() {
    let hl = Highlighter::new();
    let code = format!("[{}1]", "1, ".repeat(MAX_LINE_LEN));
    let html = hl.highlight(&code, Lang::Json, &flat());
    assert!(html.starts_with("[<span class=\"cfml-number\">1</span>, "));
    assert!(html.ends_with("<span class=\"cfml-number\">1</span>]"));
}

#[test]
fn a_longer_line_does_not_disturb_a_rewind() {
    // Each snippet triggers a cross-line branch_point rewind: syntect parses
    // `(` or `<` speculatively, then replays earlier lines once it resolves.
    // Replayed line numbers count only lines passed to the parser, so skipped
    // long lines must not shift the indices.
    let hl = Highlighter::new();
    let long = "x".repeat(MAX_LINE_LEN + 1);
    for (lang, lines) in [
        (
            Lang::Js,
            vec!["f = (", "  a,", "  b", ") => a + b;", "g = 1;"],
        ),
        (
            Lang::CfScript,
            vec!["f = (", "  a,", "  b", ") => a + b;", "g = 1;"],
        ),
        (
            Lang::Java,
            vec![
                "class A {",
                "  Map<String,",
                "    List<Integer>> m() {",
                "    return null;",
                "  }",
                "}",
            ],
        ),
    ] {
        let plain = lines.join("\n");
        let mixed: String = lines.iter().map(|l| format!("{long}\n{l}\n")).collect();
        for style in [flat(), scopes()] {
            let expected = hl.highlight(&plain, lang, &style);
            assert!(expected.contains("<span"), "{lang:?}: {expected}");
            let html = hl.highlight(&mixed, lang, &style);
            let kept: Vec<&str> = html.lines().filter(|l| strip(l) != long).collect();
            assert_eq!(kept.join("\n"), expected, "{lang:?}");
        }
    }
}
