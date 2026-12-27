import { describe, expect, it } from "vitest";

import { CodeHighlighter, highlightLine, resolveSupportedLanguage } from "../src/highlight.js";
import { LONGEST_LINE, tokenizeLine, type Grammar, type Token } from "../src/highlightEngine.js";

function lines(language: string, code: string): readonly (readonly Token[])[] {
  const highlighted = new CodeHighlighter(language).update(code);
  if (highlighted === undefined) throw new Error(`no grammar for ${language}`);
  return highlighted;
}
/** `scope:text` of every scoped token. */
const scoped = (language: string, code: string): readonly string[] =>
  lines(language, code).flat().flatMap(({ text, scope }) => (scope === undefined ? [] : [`${scope}:${text}`]));
/** The scopes on one line, in order. */
const scopesAt = (language: string, code: string, line: number): readonly (string | undefined)[] =>
  (lines(language, code)[line] ?? []).filter(({ text }) => text.trim() !== "").map(({ scope }) => scope);

const SAMPLES: Readonly<Record<string, { readonly code: string; readonly has: readonly string[] }>> = {
  ts: {
    code: "export async function load<T>(id: string): Promise<T> {\n  const re = /a\\/[/]b/g, n = x / 2 / y; // note\n  return `v${{ a: `in${id}` }.a}!` as const;\n}",
    has: ["keyword:async", "function:load", "type:string", "type:Promise", "string:/a\\/[/]b/g", "constant:2", "comment:// note", "keyword:${", "string:`in"],
  },
  tsx: {
    code: "const f = <T,>(x: T) => x;\nreturn <Box id=\"a\" on={() => go()}>\n  Text for you {name}\n</Box>;",
    has: ["tag:<Box", "property:id", 'string:"a"', "function:go", "tag:</Box>"],
  },
  js: { code: "class A extends B { static #x = null; }", has: ["keyword:class", "type:A", "constant:null"] },
  rust: {
    code: "#[derive(Debug)]\nfn get<'a>(x: &'a str) -> Option<u8> {\n  let r = r#\"a \"q\" b\"#; println!(\"{}\", 'c'); 0..10\n}",
    has: ["meta:#[derive(Debug)]", "function:get", "variable:'a", "type:Option", 'string:r#"a "q" b"#', "function:println!", "string:'c'", "constant:10"],
  },
  python: {
    code: "@app.route('/x')\nasync def run(self):\n    \"\"\"Doc\n    more\"\"\"\n    return f\"{x!r:>10} {{}} {d['k']}\" + rb'\\d'",
    has: ["meta:@app.route", "function:run", "variable:self", "string:    more\"\"\"", "constant:!r:>10", "constant:{{}}"],
  },
  go: { code: "func (s *Server) Run(ctx any) error {\n\tx := `a\nb`\n}", has: ["function:Run", "type:error", "string:`a", "string:b`"] },
  bash: {
    code: "FOO=1 npm run build --prod | grep -v \"a $HOME\" # c\ncat <<'EOF' > out\nif true $x\nEOF\nfor f in *.ts; do echo $(ls $f); done",
    has: ["variable:FOO", "function:npm", "property:--prod", "function:grep", "variable:$HOME", "comment:# c", "string:if true ", "string:EOF", "function:ls", "keyword:done"],
  },
  console: { code: "me@box:~/src$ cargo test\nrunning 3 tests\n$ ls", has: ["meta:me@box:~/src$", "function:cargo", "function:ls"] },
  json: { code: '{"a": "b", "c": [1, -2.5e3, true]} // x', has: ['property:"a"', 'string:"b"', "constant:-2.5e3", "constant:true", "comment:// x"] },
  yaml: {
    code: "a: 1 # c\nurl: http://x.io:80\n- run: |\n    echo: hi\n  if: true\n- &x name: node:20",
    has: ["property:a", "constant:1", "comment:# c", "string:http://x.io:80", "string:    echo: hi", "property:if", "constant:true", "type:&x", "string:node:20"],
  },
  toml: { code: '[a.b]\nk.x = "v" # c\nd = 2024-01-02T03:04:05Z\ns = """\nq = 1\n"""', has: ["heading:[a.b]", "property:k", 'string:"v"', "constant:2024-01-02T03:04:05Z", "string:q = 1"] },
  ini: { code: "[s]\n; c\nkey one = true\nexport A=$B", has: ["heading:[s]", "comment:; c", "constant:true", "keyword:export", "variable:$B"] },
  dockerfile: { code: "FROM node:20 AS build\nRUN apt-get update && \\\n  npm ci\nEXPOSE 80", has: ["keyword:FROM", "keyword:AS", "keyword:RUN", "function:apt-get", "function:npm", "keyword:EXPOSE", "constant:80"] },
  sql: { code: "select count(*) from \"t\" where a = 'it''s' -- c\nINSERT INTO users (id) VALUES ($1)", has: ["keyword:select", "function:count", "string:'it''s'", "comment:-- c", "type:users", "variable:$1"] },
  html: { code: "<!-- a\nb --><p class=\"x\">&amp;</p>\n<script>\nlet a = 1;\n</script>\n<style>\n.a { color: red; }\n</style>", has: ["comment:b -->", "property:class", "constant:&amp;", "keyword:let", "type:.a", "property:color"] },
  css: { code: ".a:hover, #b > li { color: #fff; margin: 0 2px !important; &:focus { top: calc(1% + var(--x)) } }\n@media (min-width: 6px) { a { b: url(https://x.io) } }", has: ["type:.a", "keyword::hover", "tag:li", "property:color", "constant:#fff", "constant:2px", "function:calc", "variable:--x", "keyword:@media", "property:min-width"] },
  diff: { code: "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-old\n+new\n same", has: ["comment:diff --git a/a b/a", "comment:--- a/a", "meta:@@ -1 +1 @@", "deleted:-old", "inserted:+new"] },
  markdown: { code: "# T\n- [x] **b** _e_ snake_case_x `c` [l](u)\n```ts\n# no\n```\nend", has: ["heading:# T", "keyword:- [x]", "strong:**b**", "emphasis:_e_", "string:`c`", "link:[l](u)", "string:# no"] },
  c: { code: "#include <stdio.h>\nint main(void) { return 0x1F; } /* a\nb */", has: ["meta:#include ", "string:<stdio.h>", "type:int", "function:main", "constant:0x1F", "comment:b */"] },
  cpp: { code: 'auto s = R"x(a\n)" b)x"; std::vector<int> v;', has: ["keyword:auto", 'string:)" b)x"', "type:vector"] },
  java: { code: '@Override public String a() { return """\n x"""; }', has: ["meta:@Override", "type:String", "function:a", 'string: x"""'] },
  csharp: { code: 'var s = @"a\\"; var t = $"x{y}";', has: ["keyword:var", 'string:@"a\\"', "variable:{y}"] },
  ruby: { code: "def go?(a:)\n  x = <<~SQL + :sym.to_s\n    a #{@b}\n  SQL\nend", has: ["keyword:def", "function:go?", "constant::sym", "variable:@b", "string:  SQL", "keyword:end"] },
  php: { code: "<?php function a($x) { echo \"b $x\"; } # c", has: ["meta:<?php", "function:a", "variable:$x", "keyword:echo", "comment:# c"] },
};

describe("grammars", () => {
  it.each(Object.entries(SAMPLES))("colours %s and changes none of its text", (language, { code, has }) => {
    expect(lines(language, code).map((line) => line.map(({ text }) => text).join("")).join("\n")).toBe(code);
    expect(scoped(language, code)).toEqual(expect.arrayContaining([...has]));
  });

  it("resolves every alias a fence uses, in any case, and nothing else", () => {
    const aliases = "ts tsx js jsx rs rust py python go sh bash shell zsh json yaml yml toml sql html xml css diff patch md markdown c cpp java csharp ruby php dockerfile ini env console";
    for (const alias of aliases.split(" ")) expect(resolveSupportedLanguage(alias.toUpperCase()), alias).toBeDefined();
    for (const tag of ["typ", "mermaid", "", undefined, "constructor"]) expect(resolveSupportedLanguage(tag)).toBeUndefined();
    expect(new CodeHighlighter("nope").update("a")).toBeUndefined();
  });
});

describe("state carried from line to line", () => {
  it.each([
    ["ts", "/* a\nconst b\n*/ const c", ["comment"]],
    ["ts", "const s = `a\nconst b\n`;", ["string"]],
    ["rust", "/* a /* b */\nlet c\n*/", ["comment"]],
    ["rust", 'let s = r##"a\nlet "# b\n"##;', ["string"]],
    ["python", "x = '''\ndef a\n'''", ["string"]],
    ["bash", "cat <<EOF\nif x\nEOF", ["string"]],
    ["html", "<!-- a\n<b>\n-->", ["comment"]],
  ])("%s: %j", (language, code, middle) => {
    expect(scopesAt(language, code, 1)).toEqual(middle);
  });

  it("leaves an unfinished one-line string at its line's end", () => {
    expect(scopesAt("ts", "const a = 'x\nconst b", 1)[0]).toBe("keyword");
  });

  it("gives the state of a line to the next through highlightLine", () => {
    const open = highlightLine("ts", "/* a");
    expect(highlightLine("ts", "const b */ let", open?.endState)?.tokens.map(({ scope }) => scope)).toEqual(["comment", undefined, "keyword"]);
    expect(highlightLine("ts", "const b", undefined)?.tokens[0]?.scope).toBe("keyword");
  });
});

describe("streaming code", () => {
  it.each(Object.entries(SAMPLES))("reads %s the same a character at a time", (language, { code }) => {
    const growing = new CodeHighlighter(language);
    let last: readonly (readonly Token[])[] | undefined;
    for (let end = 0; end <= code.length; end += 1) last = growing.update(code.slice(0, end));
    expect(last).toEqual(lines(language, code));
  });

  it("tokenizes a finished line once and keeps its tokens", () => {
    const highlighter = new CodeHighlighter("ts");
    const line = "const a = `x`; // y\n";
    const first = highlighter.update(line.repeat(100));
    const before = highlighter.tokenized;
    const second = highlighter.update(`${line.repeat(100)}let`);
    expect(highlighter.tokenized - before).toBe(1);
    first?.slice(0, 100).forEach((tokens, i) => {
      expect(second?.[i]).toBe(tokens);
    });
  });

  it("does four times the work for four times the code", () => {
    const work = (count: number): number => {
      const highlighter = new CodeHighlighter("ts");
      let code = "";
      for (let i = 0; i < count; i += 1) highlighter.update((code += "const a = 1;\n"));
      return highlighter.tokenized;
    };
    expect(work(400) / work(100)).toBeLessThanOrEqual(4.1);
  });

  it("starts over when the code is replaced", () => {
    const highlighter = new CodeHighlighter("ts");
    highlighter.update("/* a\nb");
    expect(highlighter.update("let a\nb")).toEqual(lines("ts", "let a\nb"));
  });
});

describe("bounds", () => {
  it("draws a line past the limit plain and carries the state over it", () => {
    const long = "x".repeat(LONGEST_LINE + 1);
    expect(lines("ts", `/*\n${long}\nconst`)[1]).toEqual([{ text: long, scope: undefined }]);
    expect(scopesAt("ts", `/*\n${long}\nconst`, 2)).toEqual(["comment"]);
    expect(lines("ts", `"${"x".repeat(LONGEST_LINE - 1)}`)[0]?.[0]?.scope).toBe("string");
  });

  it("steps past rules that match nothing or trade modes forever", () => {
    const empty: Grammar = { root: { rules: [{ match: /(?=b)/ }] } };
    expect(tokenizeLine(empty, "abc").tokens).toEqual([{ text: "abc", scope: undefined }]);
    const loop: Grammar = { root: { rules: [{ match: /(?=b)/, enter: "a" }] }, a: { rules: [{ match: /(?=b)/, leave: true }] } };
    expect(tokenizeLine(loop, "abbc").tokens.map(({ text }) => text).join("")).toBe("abbc");
  });

  it("reads a line that is almost a prompt at once, and a real prompt still", () => {
    highlightLine("console", "warm up");
    const started = performance.now();
    for (const line of [`${"a".repeat(1500)}@${"b".repeat(1500)}`, "a@".repeat(2000), `${"~/".repeat(2000)}!`]) {
      expect(highlightLine("console", line)?.tokens).toEqual([{ text: line, scope: undefined }]);
    }
    expect(performance.now() - started).toBeLessThan(50);
    expect(scoped("console", "user@host:~/proj$ ls -a")).toEqual(["meta:user@host:~/proj$", "function:ls", "property:-a"]);
    expect(scoped("console", "(venv) ~/a_b% ls\n$ pwd")).toEqual(["meta:(venv) ~/a_b%", "function:ls", "meta:$", "function:pwd"]);
  });

  it("reads runs of fence and rule marks at once, and real ones still", () => {
    highlightLine("markdown", "warm up");
    const started = performance.now();
    for (const line of [`${"`".repeat(4000)}x\``, `${"- ".repeat(2000)}x`, `${"> ".repeat(2000)}x`]) highlightLine("markdown", line);
    expect(performance.now() - started).toBeLessThan(100);
    expect(scoped("markdown", "> ```ts\n---\n```\n---")).toEqual(["meta:> ```ts", "string:---", "meta:```", "meta:---"]);
  });

  it("keeps what belongs at a line's start there", () => {
    expect(scoped("ini", "a = [b] export")).toEqual(["property:a "]);
    expect(scoped("dockerfile", "  # c\n  RUN ls\nLABEL a=RUN")).toEqual(["comment:  # c", "keyword:  RUN", "function:ls", "keyword:LABEL"]);
    expect(scoped("bash", "cat <<EOF\nnot EOF\n  EOF\nls")).toEqual(["function:cat", "string:<<EOF", "string:not EOF", "string:  EOF", "function:ls"]);
  });

  it.each(["ts", "tsx", "bash", "yaml", "css", "markdown", "ruby", "python"])("reads hostile %s lines in bounded time", (language) => {
    const started = performance.now();
    for (const piece of ["/", "<a", "((", " ", "a ", "`", "*a", "[", "A=1 ", "${", "a:", "\\"]) {
      highlightLine(language, piece.repeat(Math.floor(LONGEST_LINE / piece.length)));
    }
    expect(performance.now() - started).toBeLessThan(2000);
  });
});
