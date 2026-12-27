import { describe, expect, it } from "vitest";

import { parseFenceInfo } from "../src/fences.js";
import { MAX_INLINE_DEPTH, parseInline } from "../src/inline.js";
import { MarkdownSplitter } from "../src/splitter.js";
import { parseTree } from "../src/tree.js";
import type { Inline, LinkRefs, MarkdownBlock } from "../src/types.js";

const blocksOf = (text: string): readonly MarkdownBlock[] => new MarkdownSplitter().update(text, false).blocks;
const kinds = (text: string): readonly string[] => blocksOf(text).map((block) => block.kind);

/** Inline nodes as compact tags, so a case reads as input and output. */
function show(nodes: readonly Inline[]): string {
  return nodes
    .map((node) => {
      if (node.kind === "text") return node.text;
      if (node.kind === "code") return `<code>${node.text}</code>`;
      if (node.kind === "link") return `<a ${node.pending ? "pending" : node.href}>${show(node.children)}</a>`;
      return `<${node.kind}>${show(node.children)}</${node.kind}>`;
    })
    .join("");
}
const inline = (text: string, refs: LinkRefs = new Map()): string => show(parseInline(text, "done", () => refs));

describe("fence info strings", () => {
  it.each([
    ['ts title="src/app.ts"', "ts", "src/app.ts"],
    ["ts title='my file.ts'", "ts", "my file.ts"],
    ['tsx filename="a b.tsx" {1,3}', "tsx", "a b.tsx"],
    ["ts file=src/app.ts", "ts", "src/app.ts"],
    ["ts src/app.ts", "ts", "src/app.ts"],
    ["ts:src/app.ts", "ts", "src/app.ts"],
    ["src/app.rs", "rs", "src/app.rs"],
    ["rust,ignore", "rust", undefined],
    ["ts", "ts", undefined],
    ["", "", undefined],
  ])("reads %j", (info, language, title) => {
    expect(parseFenceInfo(info)).toEqual({ language, title });
  });

  it("opens a code block on a titled fence", () => {
    expect(blocksOf('```ts title="src/app.ts"\nconst a = 1;\n```')).toEqual([
      { id: "c-0", kind: "code", language: "ts", title: "src/app.ts", code: "const a = 1;", closed: true },
    ]);
  });
});

describe("blocks", () => {
  it("reads headings of every level, ATX and setext", () => {
    const blocks = blocksOf("# One\n###### Six ##\nTwo\n===\nThree\n---\n####### Not one\n#Nor this");
    expect(blocks.map((b) => (b.kind === "heading" ? [b.level, b.text] : b.kind))).toEqual([
      [1, "One"], [6, "Six"], [1, "Two"], [2, "Three"], "paragraph",
    ]);
  });

  it("reads rules without taking them for lists or headings", () => {
    expect(kinds("a\n\n---\n\n* * *\n\n___\n\n--")).toEqual(["paragraph", "rule", "rule", "rule", "paragraph"]);
  });

  it("reads a table with its alignment, escaped pipes and uneven rows", () => {
    expect(blocksOf("| a | b | c | d |\n|:--|:-:|--:|---|\n| 1 | `x \\| y` | 3 |\n| 1 | 2 | 3 | 4 | 5 |\nafter\n\nend")[0]).toEqual({
      id: "t-0",
      kind: "table",
      align: ["left", "center", "right", undefined],
      header: ["a", "b", "c", "d"],
      rows: [["1", "`x | y`", "3", ""], ["1", "2", "3", "4"], ["after", "", "", ""]],
    });
    expect(kinds("a | b\nno delimiter")).toEqual(["paragraph"]);
    expect(kinds("a | b\n--- | --- | ---")).toEqual(["paragraph"]);
  });

  it("does not blow a wide header over short rows up into a million cells", () => {
    const table = (columns: number, rows: number, row: string): string =>
      `${"|a".repeat(columns)}|\n${"|-".repeat(columns)}|\n${row.repeat(rows)}`;
    const sparse = table(500, 2000, "x\n");
    expect(blocksOf(sparse)).toEqual([{ id: "t-0", kind: "paragraph", text: sparse.trimEnd() }]);

    const [narrow] = blocksOf(table(4, 300, "x\n"));
    expect(narrow?.kind === "table" && narrow.rows.flat().length).toBe(1200);
    // Cells that are written out are the text's own, however many there are.
    const [dense] = blocksOf(table(50, 400, `${"|x".repeat(50)}|\n`));
    expect(dense?.kind === "table" && dense.rows.flat().length).toBe(20_000);
  });

  it.each(["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"])("reads a [!%s] alert", (name) => {
    expect(blocksOf(`> [!${name}] Look *here*\n> Body\n> - item`)[0]).toMatchObject({
      kind: "alert",
      alert: name.toLowerCase(),
      title: "Look *here*",
      blocks: [{ kind: "paragraph", text: "Body" }, { kind: "list" }],
    });
  });

  it("keeps a quote with an unknown marker a quote", () => {
    expect(blocksOf("> [!STEPS]\n> Body")[0]).toMatchObject({
      kind: "blockquote",
      blocks: [{ kind: "paragraph", text: "[!STEPS]\nBody" }],
    });
  });

  it("nests lists, keeps their numbers and reads tasks", () => {
    const [list] = blocksOf("3. three\n   - [x] done\n   - [ ] open\n     more\n4. four");
    expect(list).toMatchObject({
      kind: "list",
      ordered: true,
      start: 3,
      tight: true,
      items: [
        {
          checked: undefined,
          blocks: [
            { kind: "paragraph", text: "three" },
            {
              kind: "list",
              ordered: false,
              items: [
                { checked: true, blocks: [{ text: "done" }] },
                { checked: false, blocks: [{ text: "open\nmore" }] },
              ],
            },
          ],
        },
        { blocks: [{ text: "four" }] },
      ],
    });
  });

  it("reads tabs as indentation", () => {
    expect(blocksOf("-\ta\n\t- b\n\n\tc")[0]).toMatchObject({
      kind: "list",
      items: [{ blocks: [{ text: "a" }, { kind: "list" }, { text: "c" }] }],
    });
  });

  it("starts an item's text after any run of spaces and tabs", () => {
    const [bullet, wide, bare, trailing] = ["-  a", "-      a", "-", "- \t "].map((text) => blocksOf(text)[0]);
    expect(bullet).toMatchObject({ kind: "list", items: [{ blocks: [{ kind: "paragraph", text: "a" }] }] });
    expect(wide).toMatchObject({ kind: "list", items: [{ blocks: [{ kind: "code", code: " a" }] }] });
    expect(bare).toMatchObject({ kind: "list", items: [{ blocks: [] }] });
    expect(trailing).toMatchObject({ kind: "list", items: [{ blocks: [] }] });
    expect(kinds("-a")).toEqual(["paragraph"]);
  });

  it.each([
    ["a list marker", (run: number) => blocksOf(`-${"\t".repeat(run)}\u2028`)],
    ["an alert marker", (run: number) => blocksOf(`> [!NOTE]${"\t".repeat(run)}\u2028`)],
    ["code still open", (run: number) => parseInline(`\`a${"`".repeat(run)}b`, "partial")],
    ["a name in a tree", (run: number) => parseTree(`a${"\t".repeat(run)}b`)],
  ])("reads a long run after %s at once", (_name, read) => {
    read(10);
    const started = performance.now();
    read(40_000);
    expect(performance.now() - started).toBeLessThan(200);
  });

  it("tells a loose list from a tight one, and one list from the next", () => {
    expect(blocksOf("- a\n\n- b")[0]).toMatchObject({ tight: false });
    expect(blocksOf("- a\n- b\n\nend")[0]).toMatchObject({ tight: true });
    expect(kinds("- a\n* b\n1. c")).toEqual(["list", "list", "list"]);
  });

  it("holds fences inside lists and quotes", () => {
    expect(blocksOf("- run:\n  ```sh\n  ls\n\n  pwd\n  ```\n- next")[0]).toMatchObject({
      items: [{ blocks: [{ text: "run:" }, { kind: "code", language: "sh", code: "ls\n\npwd" }] }, {}],
    });
    expect(blocksOf("> ```\n> # no heading\n> ```\nafter")).toMatchObject([
      { kind: "blockquote", blocks: [{ kind: "code", code: "# no heading" }] },
      { kind: "paragraph", text: "after" },
    ]);
  });

  it("folds details, nested ones too, and leaves other HTML as text", () => {
    const text = "<details open>\n<summary><b>More</b> `x`</summary>\n\n- a\n\n<details>\n<summary>In</summary>\nb\n</details>\n</details>\n\nend";
    expect(blocksOf(text)).toMatchObject([
      {
        kind: "details",
        open: true,
        summary: "More `x`",
        blocks: [{ kind: "list" }, { kind: "details", summary: "In", blocks: [{ text: "b" }] }],
      },
      { text: "end" },
    ]);
    expect(blocksOf("<script>alert(1)</script>")).toMatchObject([{ kind: "paragraph", text: "<script>alert(1)</script>" }]);
  });

  it("stops nesting before a hostile text can exhaust the stack", () => {
    expect(() => blocksOf(`${"> ".repeat(5000)}deep`)).not.toThrow();
    expect(() => blocksOf(`${"- ".repeat(5000)}deep`)).not.toThrow();
  });

  it("reads Windows line endings", () => {
    expect(blocksOf("# A\r\n\r\nb\r\nc")).toEqual(blocksOf("# A\n\nb\nc"));
  });
});

describe("file trees", () => {
  it("sets guides, folders and lined-up comments apart", () => {
    const rows = parseTree("src/\n├── lib  # code\n│   └── a.ts # one\n└── main.ts");
    expect(rows.map((row) => [row.guide, row.name, row.directory, row.comment])).toEqual([
      ["", "src/", true, ""],
      ["├── ", "lib", true, "# code"],
      ["│   └── ", "a.ts", false, "# one"],
      ["└── ", "main.ts", false, ""],
    ]);
    const columns = rows.filter((row) => row.comment !== "").map((row) => (row.guide + row.name + row.gap).length);
    expect(new Set(columns).size).toBe(1);
  });
});

/** How deep nodes nest, counted without recursion. */
function depthOf(nodes: readonly Inline[]): number {
  let depth = 0;
  let level = nodes.flatMap((node) => ("children" in node ? [node.children] : []));
  while (level.length > 0) {
    depth += 1;
    level = level.flat().flatMap((node) => ("children" in node ? [node.children] : []));
  }
  return depth;
}

describe("inline nesting", () => {
  const stars = "*".repeat(5000);

  it.each([
    ["a closed run in a link", `[${stars}x${stars}](https://a.test)`, "done"],
    ["a closed run", `${stars}x${stars}`, "done"],
    ["a run still open", `${stars}x`, "partial"],
    ["a run still open in a link", `[${stars}x](https://a.te`, "partial"],
    ["closers without end", `${"*a ".repeat(60)}x${" b*".repeat(20_000)}`, "done"],
    ["many runs", `${"*a **b ".repeat(700)}x${"** *".repeat(700)}`, "partial"],
  ] as const)("stays shallow for %s, and keeps its text", (_name, text, tail) => {
    const nodes = parseInline(text, tail);
    const depth = depthOf(nodes);
    expect(depth).toBeGreaterThan(0);
    // A link may hold emphasis of the full depth.
    expect(depth).toBeLessThanOrEqual(MAX_INLINE_DEPTH + 1);
    expect(show(nodes)).toContain("x");
  });

  it("draws the delimiters it did not use", () => {
    expect(show(parseInline(`${stars}x${stars}`))).toMatch(/^\*{4936}<strong>.*x.*<\/strong>\*{4936}$/);
  });

  it("nests ordinary emphasis, in links too", () => {
    expect(inline("[***both***](https://a.test)")).toBe("<a https://a.test><em><strong>both</strong></em></a>");
    expect(inline("**[a *b*](https://a.test)**")).toBe("<strong><a https://a.test>a <em>b</em></a></strong>");
    expect(show(parseInline("***both", "partial"))).toBe("<em><strong>both</strong></em>");
  });
});

describe("inline text", () => {
  it.each([
    ["**bold** *it* _it_ ~~gone~~", "<strong>bold</strong> <em>it</em> <em>it</em> <del>gone</del>"],
    ["***both***", "<em><strong>both</strong></em>"],
    ["**a *b* c**", "<strong>a <em>b</em> c</strong>"],
    ["*a **b** c*", "<em>a <strong>b</strong> c</em>"],
    ["**bold `co**de`**", "<strong>bold <code>co**de</code></strong>"],
    ["snake_case_name 2*3*4", "snake_case_name 2<em>3</em>4"],
    ["``a ` b`` `` ` ``", "<code>a ` b</code> <code>`</code>"],
    ["`open", "`open"],
    ["**open", "**open"],
    ["\\*not\\* \\`code\\` \\a", "*not* `code` \\a"],
    ["&lt;b&gt; &amp;amp; &#65; &#x1F600; &nosuch;", "<b> &amp; A 😀 &nosuch;"],
    ["[a](https://x.io/a_(b)_c)", "<a https://x.io/a_(b)_c>a</a>"],
    ['[a](<https://x.io/a b> "title")', "<a https://x.io/a b>a</a>"],
    ["[**b** `c`](https://x.io)", "<a https://x.io><strong>b</strong> <code>c</code></a>"],
    ["see https://x.io/a, (https://x.io/b).", "see <a https://x.io/a>https://x.io/a</a>, (<a https://x.io/b>https://x.io/b</a>)."],
    ["www.x.io and <https://x.io> <foo@example.com>", "<a http://www.x.io>www.x.io</a> and <a https://x.io>https://x.io</a> <a mailto:foo@example.com>foo@example.com</a>"],
    ['<img src="https://x.io/a.png">', '<img src="https://x.io/a.png">'],
    ["![alt](https://x.io/a.png)", "![alt](https://x.io/a.png)"],
    ["[ ] [none] a[0]", "[ ] [none] a[0]"],
  ])("reads %j", (text, expected) => {
    expect(inline(text)).toBe(expected);
  });

  it("resolves references by label, and only defined ones", () => {
    const refs = new Map([["docs", "https://x.io/d"]]);
    expect(inline("[Docs] [see][docs] [Docs][] [see][nope]", refs)).toBe(
      "<a https://x.io/d>Docs</a> <a https://x.io/d>see</a> <a https://x.io/d>Docs</a> [see][nope]",
    );
    const { blocks, refs: found } = new MarkdownSplitter().update("[a][x]\n\n[X]: https://x.io 'T'\n[x]: https://late.io", false);
    expect(blocks).toHaveLength(1);
    expect(found.get("x")).toBe("https://x.io");
  });
});
