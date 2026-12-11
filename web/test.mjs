// Verifies that the WebAssembly build produces output identical to the CLI
// (`node --test web/test.mjs`). Expects both artifacts to be built; override
// paths with CFHIGHLIGHT_WASM and CFHIGHLIGHT_BIN.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { load } from "./cfhighlight.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));
const wasmPath =
  process.env.CFHIGHLIGHT_WASM ??
  `${root}target/wasm32-wasip1/release/cfhighlight.wasm`;
const binPath =
  process.env.CFHIGHLIGHT_BIN ??
  `${root}target/debug/cfhighlight${process.platform === "win32" ? ".exe" : ""}`;

const wasm = await readFile(wasmPath);
const cfhighlight = await load(wasm);

function cli(code, args) {
  return execFileSync(binPath, args, { input: code }).toString("utf8");
}

const snippets = [
  ["auto", 'left("Peter", 4)'],
  ["auto", '<cfset x = "#y#">\n<cfoutput>#x#</cfoutput>\n'],
  [
    "auto",
    'component extends="Base" {\n  public string function greet(required string name) {\n    return "Hello, #arguments.name#";\n  }\n}\n',
  ],
  ["auto", "if (a GT b AND NOT c) { x = a IS NOT b; } // note\n/* block */"],
  [
    "cfml",
    '<cfquery name="q" datasource="#ds#">\n  SELECT id, name FROM users WHERE id = <cfqueryparam value="#id#">\n</cfquery>\n',
  ],
  [
    "cfml",
    '<html><head><style>p { color: #333; margin: 4px; }</style>\n<script>const x = `a${b}`;</script></head></html>\n',
  ],
  ["cfscript", "q = queryExecute(\"SELECT * FROM t WHERE a = :a\", {a: 1});"],
  ["html", '<p class="x">a &amp; b</p>'],
  ["js", "function f(a) { return a ?? null; }"],
  ["css", "@media (min-width: 40em) { .a > b { padding: 1.5rem; } }"],
  ["sql", "SELECT COUNT(*) FROM t WHERE x IN (1, 2) ORDER BY y DESC"],
  ["json", '{"key": [1, true, null, "s"]}'],
  ["java", "public class A { private int x = 1; }"],
  ["text", "plain <text> & \"quotes\""],
  // CRLF is normalized to LF; a leading BOM is preserved.
  ["auto", "a = 1;\r\nb = 2;\r\n"],
  ["auto", "﻿component {}"],
  // Unicode and an unterminated string.
  ["auto", 'x = "héllo — 世界 🎉"; y = "open'],
  ["auto", ""],
  // Lines over MAX_LINE_LEN are skipped while surrounding lines highlight; JSON has no limit.
  ["cfscript", `a = 1;\nx = "${"a".repeat(1100)}";\nb = 2;\n`],
  ["json", `[${"1, ".repeat(400)}1]`],
];

for (const [lang, code] of snippets) {
  for (const [style, prefix] of [
    ["flat", "cfml-"],
    ["flat", "hl-"],
    ["scopes", ""],
  ]) {
    test(`same as the CLI: ${lang} ${style} ${prefix} ${JSON.stringify(code.slice(0, 30))}`, () => {
      assert.equal(
        cfhighlight.highlight(code, { lang, style, prefix }),
        cli(code, ["--lang", lang, "--style", style, "--prefix", prefix]),
      );
    });
  }
}

test("the README's example", () => {
  assert.equal(
    cfhighlight.highlight('left("Peter", 4)'),
    '<span class="cfml-function">left</span>(<span class="cfml-string">&quot;Peter&quot;</span>, <span class="cfml-number">4</span>)',
  );
});

test("default prefixes follow the style", () => {
  assert.match(cfhighlight.highlight("x = 1;"), /class="cfml-number"/);
  assert.match(
    cfhighlight.highlight("x = 1;", { style: "scopes" }),
    /class="constant numeric/,
  );
});

test("a leading byte-order mark is kept", () => {
  assert.ok(cfhighlight.highlight("﻿x = 1;").startsWith("﻿"));
});

test("language names as --lang takes them", () => {
  for (const lang of ["CFC", "script", "javascript", "plain", ""]) {
    assert.equal(
      cfhighlight.highlight("x = 1;", { lang }),
      cli("x = 1;", ["--lang", lang]),
    );
  }
});

test("an unknown language or style throws", () => {
  assert.throws(() => cfhighlight.highlight("x", { lang: "cobol" }), /unknown language: cobol/);
  assert.throws(() => cfhighlight.highlight("x", { style: "fancy" }), /unknown style: fancy/);
  // Errors leave the instance usable.
  assert.equal(cfhighlight.highlight("1", { lang: "cfscript" }), '<span class="cfml-number">1</span>');
});

test("loads from a Response, a promise of one and a Module", async () => {
  const sources = [
    new Response(wasm, { headers: { "content-type": "application/wasm" } }),
    Promise.resolve(new Response(wasm)),
    new WebAssembly.Module(wasm),
  ];
  for (const source of sources) {
    const instance = await load(source);
    assert.equal(instance.highlight("1", { lang: "cfscript" }), '<span class="cfml-number">1</span>');
  }
});

test("a failed fetch is an error", async () => {
  await assert.rejects(load(new Response("", { status: 404 })), /HTTP 404/);
});

test("many calls on one instance", () => {
  const code = 'component { function f() { return "#x#"; } }\n'.repeat(200);
  const expected = cli(code, ["--lang", "auto"]);
  for (let i = 0; i < 20; i++) assert.equal(cfhighlight.highlight(code), expected);
});
