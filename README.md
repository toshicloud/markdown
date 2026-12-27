# markdown

Streaming Markdown for text that arrives a token at a time. Two independent implementations share
this repository:

| Package | Language | Input | Output |
| --- | --- | --- | --- |
| [`toshi-markdown`](crates/toshi-markdown) | Rust | Markdown and a column width | Styled lines, wrapped for a terminal |
| [`@toshicloud/markdown`](ts/src) | TypeScript | Markdown | A plain-data AST and highlighted code tokens |

Neither draws anything itself. The Rust crate depends on no terminal library, and the TypeScript
package has no runtime dependencies and no framework; an [optional entry](#solid) adds a Solid component.

## Features

- **Incremental.** Finished blocks are kept as they are; an update costs the new text and the block
  still being written.
- **Same result as a full parse.** Tests compare the incremental output with a from-scratch one
  as documents grow.
- **Stable tails.** While text streams, an unclosed `**`, a half-typed table row or a bare list marker
  is completed or held back instead of flashing as raw syntax. Settled text is read verbatim.
- **GitHub-flavored blocks.** Tables, task lists, strikethrough, alerts, titled code fences and
  ` ```tree ` directory listings.
- **Line-by-line highlighting.** Comments, strings and templates carry their state across lines, so a
  finished line of an open fence is never tokenized twice.

## Rust

```toml
[dependencies]
toshi-markdown = { git = "https://github.com/toshicloud/markdown" }
```

Render a whole document:

```rust
use toshi_markdown::{Palette, render, render_with_palette};

let lines = render("# Title\n\nSome **bold** text.", 80);
assert_eq!(lines[0].text(), "Title");
assert!(lines[0].0[0].style.bold);

let themed = render_with_palette("# Title", 80, &Palette::light());
assert_eq!(themed[0].0[0].style.fg, Palette::light().heading_fg);
```

Render one that grows:

```rust
use toshi_markdown::{Palette, StreamingMarkdownCache};

let mut cache = StreamingMarkdownCache::new();
cache.set_palette(&Palette::dark());

let mut text = String::new();
for chunk in ["Some **bo", "ld** text\n\n- it", "em\n"] {
    text.push_str(chunk);
    let lines = cache.render_append_streaming(&text, 80, true);
    // Draw `lines`.
}
let settled = cache.render_append_streaming(&text, 80, false);
```

`render_append*` trusts that the text only grows. Use `render` or `render_streaming` on the cache when
earlier text may have been edited; they check it and start over if it was.

When you convert the lines to another type, `dirty_from` gives the first one the last render may have
changed, so only the lines from there on need converting again.

A `Line` is a list of `Span`s, each with text and a `Style` of colors and attributes to map onto your
terminal library. `Palette` has `dark`, `light`, `high_contrast` and `ansi16` constructors, and public
fields for your own colors. Palettes also turn on branch and pull-request badges and file icons, whose
glyphs need a Nerd Font except on `ansi16`.

`toshi_markdown::code` highlights single lines of source code outside Markdown.

`extract_code_blocks` lists a document's fenced code blocks, for a copy or save command:

```rust
let blocks = toshi_markdown::extract_code_blocks("```rust,no_run\nfn main() {}\n```");
assert_eq!(blocks[0].language, "rust");
assert_eq!(blocks[0].code, "fn main() {}");
```

## TypeScript

```sh
npm install github:toshicloud/markdown
```

The built ES modules and type declarations are committed in `dist/`, so installing with
`--ignore-scripts` works.

```ts
import { CodeHighlighter, MarkdownSplitter, parseInline } from "@toshicloud/markdown";

const splitter = new MarkdownSplitter();

// Blocks in `committed` keep their identity between updates, so a UI can skip them.
const { committed, tail, refs } = splitter.update("# Title\n\nSome **bo", true);

// Inline content is parsed on demand, block by block.
if (tail?.kind === "paragraph") {
  const inlines = parseInline(tail.text, tail.tail, () => refs);
  // [{ kind: "text", text: "Some " }, { kind: "strong", children: [...] }]
}

const highlighter = new CodeHighlighter("ts");
const lines = highlighter.update("const a = 1;");
```

Call `update(text, false)` once the text is final. `splitStreamingMarkdown(text, streaming)` does the
same for a single text without keeping a splitter.

The AST holds link addresses as written, and raw HTML other than `<details>` as text. Check the
scheme of an `href` before you make it clickable.

### Solid

`@toshicloud/markdown/solid` draws the same AST with [Solid](https://www.solidjs.com) 2. It needs
`solid-js` and `@solidjs/web`, which are optional peer dependencies: the main entry never loads them.

```tsx
import { MarkdownView } from "@toshicloud/markdown/solid";
import "@toshicloud/markdown/solid.css"; // Optional.

<MarkdownView text={text()} streaming={streaming()} />;
```

Finished blocks and highlighted lines keep their DOM nodes while text streams in. Raw HTML is shown as
text, and images are never fetched.

- `sanitizeUrl` maps a link's address to the one to use, or to `null` to show its text alone. The default,
  exported under the same name, passes `http:`, `https:`, `mailto:` and relative addresses. Yours replaces
  it, so call it for the addresses you do not handle.
- `classPrefix` replaces the `toshi` that class names start with, to style the view from scratch.
- The stylesheet reads custom properties such as `--toshi-fg`, `--toshi-accent`, `--toshi-code-bg` and
  `--toshi-token-keyword`. Set them on any ancestor; the defaults follow the page's `color-scheme`.

## Architecture

Both implementations take the same steps:

1. **Split.** Find the last boundary after which new text cannot change what came before, and commit
   the blocks above it. Link reference definitions are tracked separately, since a late one can change
   an earlier block.
2. **Heal.** Complete or hold back the constructs the uncommitted tail ends inside, while streaming.
3. **Parse.** The Rust crate reads blocks with `pulldown-cmark`; the TypeScript package has its own
   parser.
4. **Highlight.** Tokenize code one line at a time from the state the line above ended in.

The Rust crate then wraps the result to the column width. It strips terminal escape sequences, control
characters and bidirectional overrides from everything it returns.

## Testing and scaling

- Streamed output is compared with a full render over many chunk sizes and split points, including
  every prefix of many documents.
- Adversarial inputs (repeated openers, deep nesting, wide sparse tables, long open fences) are rendered
  at one and four times the size. The Rust test fails when the larger takes both 40 ms or more and at
  least nine times as long; linear work is four times, quadratic sixteen.
- `tests/alloc_budget.rs` caps the allocations of a fixed corpus, and requires a stream four times as
  long to make fewer than six times the allocation calls.
- The TypeScript tests count characters read and lines tokenized rather than time.

```sh
cargo test --all-targets && cargo test --doc
npm ci --ignore-scripts && npm run typecheck && npm test
```

Run `npm run build` after changing `ts/src` and commit `dist/` with it; CI rejects a stale build.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT license](LICENSE-MIT), at your option.
