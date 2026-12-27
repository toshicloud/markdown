import { describe, expect, it } from "vitest";

import { parseInline } from "../src/inline.js";
import { MarkdownSplitter } from "../src/splitter.js";
import type { Inline, MarkdownBlock } from "../src/types.js";

const CORPUS: Readonly<Record<string, string>> = {
  prose: "# Title\n\nSome *text* with `code`\nand a second line.\n\nSetext\n---\n\nLast [link](https://x.io/a_(b)) here.\n",
  lists: "- a\n- b\n  - c\n\n    para in c\n- [x] done\n\n1. one\n2. two\n\n   ```sh\n   ls\n   ```\n3. three\n\nend",
  fences: "Intro\n```ts title=\"a.ts\"\nconst a = `x\n\n${1}`;\n```\nafter\n\n~~~~\n```\n~~~\n~~~~\n\n```diff\n- a\n+ b\n-\n```\n",
  tables: "Before\n\n| a | b |\n|---|:-:|\n| 1 | 2 |\n| 3 | `x|y` |\n\nx | y\n- | -\n1 | 2\nend",
  quotes: "> [!NOTE] Title\n> body\n> - item\n\n> plain\nlazy\n> > deep\n\n> [!NOPE]\n> x\n",
  html: "<details>\n<summary>S</summary>\n\nbody\n\n```\n</details>\n```\n\n</details>\n\nA <b>tag</b>.\n",
  refs: "See [docs] and [more][m].\n\n[docs]: https://x.io/docs\n\n[m]: <https://x.io/m> 'M'\n\nend [docs]",
  rules: "a\n\n---\n\n***\n\n    indented\n\n    code\n\n+ x\n+ y\n",
};

const update = (text: string, streaming = true): readonly MarkdownBlock[] => new MarkdownSplitter().update(text, streaming).blocks;

function words(nodes: readonly Inline[]): string {
  return nodes.map((node) => ("children" in node ? words(node.children) : node.text)).join("");
}
const healed = (text: string): readonly Inline[] => parseInline(text, "partial");

describe("incremental splitting", () => {
  it.each(Object.entries(CORPUS))("gives what a fresh split gives at every character: %s", (_name, text) => {
    const splitter = new MarkdownSplitter();
    for (let end = 0; end <= text.length; end += 1) {
      const part = text.slice(0, end);
      const grown = splitter.update(part, true);
      const fresh = new MarkdownSplitter().update(part, true);
      expect(grown.blocks, JSON.stringify(part)).toEqual(fresh.blocks);
      expect([...grown.refs]).toEqual([...fresh.refs]);
    }
    expect(splitter.update(text, false).blocks).toEqual(update(text, false));
  });

  it.each([2, 7, 31])("does so in chunks of %i over the whole corpus", (size) => {
    const text = Object.values(CORPUS).join("\n\n");
    const splitter = new MarkdownSplitter();
    for (let end = 0; end < text.length; end += size) {
      expect(splitter.update(text.slice(0, end), true).blocks).toEqual(update(text.slice(0, end)));
    }
    expect(splitter.update(text, false).blocks).toEqual(update(text, false));
  });

  it("follows a text that is edited or replaced instead of grown", () => {
    const splitter = new MarkdownSplitter();
    splitter.update("# A\n\none\n\ntwo\n\nthree\n\nfour", true);
    for (const text of ["# A\n\none\n\ntwo!\n\nthree\n\nfour", "# A\n\none", "other", ""]) {
      expect(splitter.update(text, true).blocks).toEqual(update(text));
    }
  });

  it("keeps finished blocks, and the reference map, as the same objects", () => {
    const splitter = new MarkdownSplitter();
    const start = "# A\n\n[x]: https://x.io\n\npara\n\n| a |\n|---|\n| 1 |\n\ntail";
    const first = splitter.update(start, true);
    const later = splitter.update(`${start} grows\n\nand more`, true);
    first.committed.forEach((block, i) => {
      expect(later.committed[i]).toBe(block);
    });
    expect(later.refs).toBe(first.refs);
  });

  it("reads a reply four times as long with four times the work", () => {
    const work = (copies: number): number => {
      const text = `${CORPUS["prose"] ?? ""}\n${CORPUS["fences"] ?? ""}\n`.repeat(copies);
      const splitter = new MarkdownSplitter();
      for (let end = 0; end < text.length; end += 5) splitter.update(text.slice(0, end), true);
      return splitter.scanned;
    };
    expect(work(40) / work(10)).toBeLessThan(4.5);
  });

  it("reads each line of an open fence once", () => {
    const text = `\`\`\`ts\n${"const a = 1;\n".repeat(400)}`;
    const splitter = new MarkdownSplitter();
    for (let end = 0; end <= text.length; end += 13) splitter.update(text.slice(0, end), true);
    expect(splitter.scanned).toBeLessThan(text.length * 3);
  });
});

describe("healing the streaming end", () => {
  it.each(["-", "- ", "##", "1.", "1", ">", "> -", "- [", "- [x", "- [x]", "---", "```", "```ts title=\"a", "> [!WARN", "> [!", "<details", "*", "==="])(
    "holds %j back under a paragraph",
    (line) => {
      expect(update(`Text\n${line}`)).toMatchObject([{ kind: "paragraph", text: "Text" }]);
    },
  );

  it("draws the same line verbatim once the text is final", () => {
    expect(update("Text\n---", false)).toMatchObject([{ kind: "heading", level: 2 }]);
    expect(update("- a\n-", false)).toMatchObject([{ kind: "list", items: [{}, { blocks: [] }] }]);
    expect(update("> [!WARN", false)).toMatchObject([{ kind: "blockquote" }]);
    expect(words(parseInline("**a `b", "done"))).toBe("**a `b");
    expect(words(parseInline("[a](https://x", "done"))).toBe("[a](https://x");
  });

  it("holds back a delimiter row and unfinished rows of a table", () => {
    expect(update("| a | b |\n|--")).toMatchObject([{ kind: "paragraph", text: "| a | b |" }]);
    expect(update("| a | b |\n|---|---|\n| 1 | 2 |\n| 3 ")).toMatchObject([{ kind: "table", rows: [["1", "2"]] }]);
    expect(update("| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n")).toMatchObject([{ rows: [["1", "2"], ["3", "4"]] }]);
  });

  it("holds nothing back in code", () => {
    expect(update("```diff\n a\n-")).toMatchObject([{ kind: "code", code: " a\n-", closed: false }]);
    expect(update("````\n```")).toMatchObject([{ kind: "code", closed: false }]);
  });

  it.each([
    ["some **bo", [{ kind: "text", text: "some " }, { kind: "strong", children: [{ kind: "text", text: "bo" }] }]],
    ["some *it", [{ kind: "text", text: "some " }, { kind: "em", children: [{ kind: "text", text: "it" }] }]],
    ["~~go", [{ kind: "del", children: [{ kind: "text", text: "go" }] }]],
    ["run `ls -", [{ kind: "text", text: "run " }, { kind: "code", text: "ls -" }]],
    ["[docs](https://x.io/a", [{ kind: "link", href: "", pending: true, children: [{ kind: "text", text: "docs" }] }]],
    ["a **", [{ kind: "text", text: "a " }]],
  ])("closes %j", (text, nodes) => {
    expect(healed(text)).toEqual(nodes);
  });

  it.each(["all *.ts files", "src/** too", "2*3 and 2**8", 'a "*" mark', "a /* comment", "snake_case", "call _(x"])("leaves %j as written", (text) => {
    expect(words(healed(text))).toBe(text);
    expect(healed(text).every((node) => node.kind === "text")).toBe(true);
  });

  it("does not take the underscore of an address for emphasis", () => {
    expect(healed("https://x.io/_next/a")).toEqual([
      { kind: "link", href: "https://x.io/_next/a", pending: true, children: [{ kind: "text", text: "https://x.io/_next/a" }] },
    ]);
  });

  it("heals the last paragraph only", () => {
    const blocks = update("one **open\n\ntwo **open");
    expect(blocks[0]).toEqual({ id: "p-0", kind: "paragraph", text: "one **open" });
    expect(blocks[1]).toMatchObject({ tail: "partial" });
  });
});
