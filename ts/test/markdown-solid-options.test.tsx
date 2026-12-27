import { readFileSync } from "node:fs";
import { join } from "node:path";
import { render } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { MarkdownView, sanitizeUrl } from "../src/solid/index.js";
import { settle } from "./helpers.js";

describe("sanitizeUrl", () => {
  it.each([
    ["https://x.io/a?b=c#d", "https://x.io/a?b=c#d"],
    ["HTTP://x.io", "http://x.io/"],
    ["mailto:a@x.io", "mailto:a@x.io"],
    ["docs/a.md", "docs/a.md"],
    ["../a.md#b", "../a.md#b"],
    ["/a:b", "/a:b"],
    ["#top", "#top"],
    ["?q=a:b", "?q=a:b"],
  ])("keeps %s", (url, safe) => {
    expect(sanitizeUrl(url)).toBe(safe);
  });

  it.each([
    "javascript:alert(1)",
    "JaVaScRiPt:alert(1)",
    " javascript:alert(1)",
    "java\nscript:alert(1)",
    "\u0001javascript:alert(1)",
    "java\u200bscript:alert(1)",
    "data:text/html,x",
    "vbscript:x",
    "file:///etc/passwd",
    "blob:https://x.io/a",
    "https://",
    "",
    "  ",
  ])("rejects %j", (url) => {
    expect(sanitizeUrl(url)).toBeNull();
  });
});

describe("MarkdownView options", () => {
  it("links relative addresses", async () => {
    const view = render(() => <MarkdownView text="[guide](docs/guide.md)" />);
    await settle();
    expect(view.container.querySelector("a")?.getAttribute("href")).toBe("docs/guide.md");
  });

  it("asks the caller's sanitizeUrl instead of its own", async () => {
    const text = "[a](app:open) [b](https://x.io)";
    const view = render(() => <MarkdownView text={text} sanitizeUrl={(url) => (url.startsWith("app:") ? url : null)} />);
    await settle();
    expect([...view.container.querySelectorAll("a")].map((el) => el.getAttribute("href"))).toEqual(["app:open"]);
    expect(view.container.textContent).toBe("a b");
  });

  it("calls an unclosed fence streaming only while the text is", async () => {
    const [streaming, setStreaming] = createSignal(true);
    const view = render(() => <MarkdownView text={"```ts\nlet a"} streaming={streaming()} />);
    await settle();
    const block = view.container.querySelector(".toshi-code-surface");
    expect(block?.querySelector(".toshi-code-status")?.textContent).toBe("streaming");

    setStreaming(false);
    await settle();
    expect(view.container.querySelector(".toshi-code-surface")).toBe(block);
    expect(block?.querySelector(".toshi-code-status")).toBeNull();
  });

  it("puts classPrefix in front of every class", async () => {
    const text = "# T\n\n- [x] a\n\n> [!TIP]\n> b\n\n|a|\n|-|\n|b|\n\n```ts title=\"a.ts\"\nlet a\n```\n\n```tree\na/\n└── b # c\n```\n\ntail";
    const [prefix, setPrefix] = createSignal<string | undefined>(undefined);
    const view = render(() => <MarkdownView text={text} streaming classPrefix={prefix()} />);
    await settle();
    const classes = (): string[] => [...view.container.querySelectorAll("[class]")].flatMap((el) => [...el.classList]);
    const before = classes();
    expect(before.filter((name) => !name.startsWith("toshi-"))).toEqual([]);

    setPrefix("md");
    await settle();
    expect(classes()).toEqual(before.map((name) => name.replace("toshi-", "md-")));

    // Every class the stylesheet names is one the view sets.
    const css = readFileSync(join(import.meta.dirname, "../src/solid/styles.css"), "utf8");
    const source = readFileSync(join(import.meta.dirname, "../src/solid/index.tsx"), "utf8");
    const styled = new Set([...css.matchAll(/\.toshi-([a-z-]+)/g)].map((match) => match[1] ?? ""));
    expect([...styled].filter((name) => !name.startsWith("align-") && !source.includes(`cls("${name}")`))).toEqual([]);
  });
});
