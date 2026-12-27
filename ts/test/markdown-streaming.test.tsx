import { render } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import { splitStreamingMarkdown } from "../src/index.js";
import { MarkdownView } from "../src/solid/index.js";
import { byText, click, settle } from "./helpers.js";

const visibility = vi.hoisted(() => ({ pending: [] as (() => void)[], hold: false }));

vi.mock("../src/visibility.js", () => ({
  observeCodeBlockVisibility: (_el: Element, onVisible: () => void) => {
    if (visibility.hold) visibility.pending.push(onVisible);
    else onVisible();
    return () => {};
  },
}));

afterEach(() => {
  visibility.hold = false;
  visibility.pending.length = 0;
  vi.unstubAllGlobals();
});

describe("splitStreamingMarkdown reference stability", () => {
  it("reuses the exact prior committed block objects when previous is passed", () => {
    const step1 = "# Title\n\nPara one.\n\n- a\n- b\n\n```ts\nconst a = 1;\n```\n\nTail";
    const step2 = `${step1} grows`;
    const step3 = `${step2}\n\nNext tail`;

    const r1 = splitStreamingMarkdown(step1, true);
    const r2 = splitStreamingMarkdown(step2, true, r1.committed);
    expect(r2.committed.length).toBe(r1.committed.length);
    r2.committed.forEach((block, i) => {
      expect(block).toBe(r1.committed[i]);
    });

    // The former tail paragraph is committed now: earlier blocks stay identical
    // references, the newly committed one is a fresh object.
    const r3 = splitStreamingMarkdown(step3, true, r2.committed);
    expect(r3.committed.length).toBe(r2.committed.length + 1);
    r2.committed.forEach((block, i) => {
      expect(r3.committed[i]).toBe(block);
    });
    expect(r3.committed.at(-1)).toEqual({ id: "p-11", kind: "paragraph", text: "Tail grows" });

    // Two-argument calls still return equal (not identical) blocks.
    const fresh = splitStreamingMarkdown(step2, true);
    expect(fresh.committed).toEqual(r2.committed);
    expect(fresh.committed[0]).not.toBe(r2.committed[0]);
  });

  it("does not reuse a prior block whose fields changed under the same id", () => {
    const r1 = splitStreamingMarkdown("Para\n\nTail", false);
    const r2 = splitStreamingMarkdown("Para edited\n\nTail", false, r1.committed);
    expect(r2.committed[0]).not.toBe(r1.committed[0]);
    expect(r2.committed[1]).toBe(r1.committed[1]);
  });

  it("closes fences only on a run of the opening fence char at least as long", () => {
    const r = splitStreamingMarkdown("````md\n```\ninner\n```\n````\nafter", false);
    expect(r.committed.map((b) => b.kind)).toEqual(["code", "paragraph"]);
    expect(r.committed[0]).toMatchObject({ code: "```\ninner\n```", closed: true });
  });
});

describe("MarkdownView streaming rendering", () => {
  it("keeps the nodes of a committed code block when tail tokens arrive", async () => {
    const [text, setText] = createSignal("Intro\n\n```ts\nconst a = 1;\n```\n\nTail");
    const view = render(() => <MarkdownView text={text()} streaming />);
    await settle();
    const tokens = [...view.container.querySelectorAll("pre [data-token]")];
    expect(tokens.map((el) => el.textContent)).toEqual(["const", "1"]);

    for (const chunk of [" one", " two", " three", "\n\nMore", " text"]) {
      setText((prev) => prev + chunk);
      await settle();
    }
    expect([...view.container.querySelectorAll("pre [data-token]")]).toEqual(tokens);
    expect(tokens.every((el) => el.isConnected)).toBe(true);
  });

  it("keeps the same code block DOM node when the fence closes", async () => {
    const [text, setText] = createSignal("Intro\n\n```ts\nconst a");
    const view = render(() => <MarkdownView text={text()} streaming />);
    await settle();

    const before = view.container.querySelector(".toshi-code-surface");
    expect(before).not.toBeNull();
    expect(before?.textContent).toContain("streaming");

    setText("Intro\n\n```ts\nconst a = 1;\n```");
    await settle();
    setText("Intro\n\n```ts\nconst a = 1;\n```\n\nAfter the fence");
    await settle();

    const after = view.container.querySelectorAll(".toshi-code-surface");
    expect(after.length).toBe(1);
    expect(after[0]).toBe(before);
    expect(before?.isConnected).toBe(true);
    expect(before?.textContent).not.toContain("streaming");
    expect(before?.textContent).toContain("const a = 1;");
  });

  it("highlights the newest text of an open fence at once and keeps the lines above it", async () => {
    const [text, setText] = createSignal("```ts\n/* a\nlet x");
    const view = render(() => <MarkdownView text={text()} streaming />);
    await settle();
    const first = view.container.querySelector('pre [data-token="comment"]');

    setText("```ts\n/* a\nlet x */ let y");
    await settle();
    expect(view.container.querySelector("pre")?.textContent).toBe("/* a\nlet x */ let y");
    expect(view.container.querySelector('pre [data-token="keyword"]')?.textContent).toBe("let");
    expect(view.container.querySelector('pre [data-token="comment"]')).toBe(first);
  });

  it("highlights a block only once it comes near the viewport", async () => {
    visibility.hold = true;
    const view = render(() => <MarkdownView text={"```ts\nconst a = 1;\n```"} />);
    await settle();
    expect(view.container.querySelector("[data-token]")).toBeNull();
    expect(view.container.querySelector("pre")?.textContent).toBe("const a = 1;");

    visibility.pending.forEach((onVisible) => {
      onVisible();
    });
    await settle();
    expect(view.container.querySelector("[data-token]")?.textContent).toBe("const");
  });

  it("marks only the block still being written as streaming", async () => {
    const [streaming, setStreaming] = createSignal(true);
    const view = render(() => <MarkdownView text={"Done.\n\nStill **go"} streaming={streaming()} />);
    await settle();
    expect([...view.container.querySelectorAll("[data-streaming]")].map((el) => el.textContent)).toEqual(["Still go"]);
    expect(view.container.querySelector("strong")?.textContent).toBe("go");

    setStreaming(false);
    await settle();
    expect(view.container.querySelector("[data-streaming]")).toBeNull();
    expect(view.container.querySelector("strong")).toBeNull();
    expect(view.container.textContent).toContain("Still **go");
  });
});

describe("MarkdownView blocks", () => {
  it("shows a fence's title, and copies the newest code from a button that stays put", async () => {
    const writeText = vi.fn(async (_text: string) => Promise.resolve());
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    const [text, setText] = createSignal('```ts title="src/app.ts"\nlet a');
    const view = render(() => <MarkdownView text={text()} streaming />);
    await settle();
    const button = byText(view.container, "button", "Copy");
    expect(view.container.querySelector("[data-code-title]")?.textContent).toBe("src/app.ts");

    setText('```ts title="src/app.ts"\nlet a = 1;\nlet b');
    await settle();
    expect(byText(view.container, "button", "Copy")).toBe(button);
    click(button);
    await settle();
    expect(writeText).toHaveBeenCalledWith("let a = 1;\nlet b");
    expect(button.textContent).toBe("Copied");
  });

  it("says so when the clipboard refuses", async () => {
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: async () => Promise.reject(new Error("denied")) } });
    const view = render(() => <MarkdownView text={"```\na\n```"} />);
    await settle();
    click(byText(view.container, "button", "Copy"));
    await settle();
    expect(byText(view.container, "button", "Copy failed")).toBeDefined();
  });

  it("renders a table with aligned cells and formatted text", async () => {
    const view = render(() => <MarkdownView text={"| a | b |\n|:-:|--:|\n| **x** | `y` |"} />);
    await settle();
    expect([...view.container.querySelectorAll("th")].map((el) => el.textContent)).toEqual(["a", "b"]);
    const cells = [...view.container.querySelectorAll("td")];
    expect(cells[0]?.className).toContain("toshi-align-center");
    expect(cells[1]?.className).toContain("toshi-align-right");
    expect(cells[0]?.querySelector("strong")?.textContent).toBe("x");
    expect(view.container.querySelector("table")?.parentElement?.className).toContain("toshi-table");
  });

  it("renders alerts with their own or a default title", async () => {
    const view = render(() => <MarkdownView text={"> [!WARNING]\n> Hot\n\n> [!TIP] Try\n> it"} />);
    await settle();
    const alerts = [...view.container.querySelectorAll('[role="note"]')];
    expect(alerts.map((el) => el.getAttribute("data-alert"))).toEqual(["warning", "tip"]);
    expect(alerts.map((el) => el.textContent)).toEqual(["WarningHot", "Tryit"]);
  });

  it("renders tasks, nested lists, details, rules and trees", async () => {
    const text = "1. a\n   - [x] b\n   - [ ] c\n\n---\n\n<details><summary>More</summary>\n\nbody\n</details>\n\n```tree\nsrc/\n└── a.ts # x\n```";
    const view = render(() => <MarkdownView text={text} />);
    await settle();
    const boxes = [...view.container.querySelectorAll<HTMLInputElement>('ol ul input[type="checkbox"]')];
    expect(boxes.map((box) => [box.checked, box.disabled])).toEqual([[true, true], [false, true]]);
    expect(view.container.querySelector("hr")).not.toBeNull();
    expect(view.container.querySelector("details > summary")?.textContent).toBe("More");
    expect(view.container.querySelector("[data-file-tree]")?.textContent).toBe("src/\n└── a.ts  # x");
  });

  it("does not make an address clickable until it is whole", async () => {
    const [text, setText] = createSignal("[docs](https://x.io/a");
    const view = render(() => <MarkdownView text={text()} streaming />);
    await settle();
    expect(view.container.querySelector("a")?.hasAttribute("href")).toBe(false);
    setText("[docs](https://x.io/ab) and");
    await settle();
    expect(view.container.querySelector("a")?.getAttribute("href")).toBe("https://x.io/ab");
  });
});
