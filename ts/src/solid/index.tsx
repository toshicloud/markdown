import type { JSX } from "@solidjs/web";
import { createContext, createMemo, createSignal, For, Match, onCleanup, onSettled, Show, Switch, useContext } from "solid-js";

import {
  CodeHighlighter,
  MarkdownSplitter,
  observeCodeBlockVisibility,
  parseInline,
  parseTree,
  type AlertKind,
  type BlockOf,
  type Inline,
  type LinkRefs,
  type ListItem,
  type MarkdownBlock,
  type Tail,
} from "../index.js";
import { sanitizeUrl } from "./url.js";

export { sanitizeUrl } from "./url.js";

/*
 * Every list below is keyed by position or block id, never by object: a tail that is parsed again
 * on each token updates the nodes it has instead of replacing them.
 */

type Refs = () => LinkRefs;

/** What the caller chose, for every component of one view. */
interface ViewOptions {
  /** The class `name` under the view's prefix. */
  readonly cls: (name: string) => string;
  /** The address a link may lead to; `undefined` leaves only its text. */
  readonly safeUrl: (url: string) => string | undefined;
  /** More text may follow. */
  readonly streaming: () => boolean;
}

const ViewContext = createContext<ViewOptions>();

function inlineOf<K extends Inline["kind"]>(node: Inline, kind: K): Extract<Inline, { readonly kind: K }> | undefined {
  return node.kind === kind ? (node as Extract<Inline, { readonly kind: K }>) : undefined;
}

function blockOf<K extends MarkdownBlock["kind"]>(block: MarkdownBlock, kind: K): BlockOf<K> | undefined {
  return block.kind === kind ? (block as BlockOf<K>) : undefined;
}

function InlineNodes(props: { readonly nodes: readonly Inline[] }): JSX.Element {
  return (
    <For each={props.nodes} keyed={false}>
      {(node) => <InlineNode node={node()} />}
    </For>
  );
}

function InlineNode(props: { readonly node: Inline }): JSX.Element {
  return (
    <Switch fallback={inlineOf(props.node, "text")?.text}>
      <Match when={inlineOf(props.node, "code")}>
        {(node) => <code>{node().text}</code>}
      </Match>
      <Match when={inlineOf(props.node, "strong")}>
        {(node) => (
          <strong>
            <InlineNodes nodes={node().children} />
          </strong>
        )}
      </Match>
      <Match when={inlineOf(props.node, "em")}>
        {(node) => (
          <em>
            <InlineNodes nodes={node().children} />
          </em>
        )}
      </Match>
      <Match when={inlineOf(props.node, "del")}>
        {(node) => (
          <del>
            <InlineNodes nodes={node().children} />
          </del>
        )}
      </Match>
      <Match when={inlineOf(props.node, "link")}>
        {(node) => <InlineLink node={node()} />}
      </Match>
    </Switch>
  );
}

function InlineLink(props: { readonly node: Extract<Inline, { readonly kind: "link" }> }): JSX.Element {
  const view = useContext(ViewContext);
  // An address that is still streaming is styled as a link and leads nowhere yet.
  const href = createMemo(() => (props.node.pending ? undefined : view.safeUrl(props.node.href)));
  return (
    <Show when={props.node.pending || href() !== undefined} fallback={<InlineNodes nodes={props.node.children} />}>
      <a href={href()} target="_blank" rel="noopener noreferrer">
        <InlineNodes nodes={props.node.children} />
      </a>
    </Show>
  );
}

function InlineText(props: { readonly text: string; readonly tail?: Tail | undefined; readonly refs: Refs }): JSX.Element {
  // The block around a text is a new object on every token; the text itself mostly is not.
  const text = createMemo(() => props.text);
  const tail = createMemo(() => props.tail ?? "done");
  const nodes = createMemo(() => parseInline(text(), tail(), () => props.refs()));
  return <InlineNodes nodes={nodes()} />;
}

const COPIED_LABEL_MS = 2000;

/** Reads `text` only when clicked, so code that streams in never touches the button. */
function CopyButton(props: { readonly text: () => string }): JSX.Element {
  const view = useContext(ViewContext);
  const [label, setLabel] = createSignal("Copy");
  let timer: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;
  onCleanup(() => {
    disposed = true;
    clearTimeout(timer);
  });

  const show = (next: string): void => {
    if (disposed) return;
    setLabel(next);
    clearTimeout(timer);
    timer = setTimeout(() => setLabel("Copy"), COPIED_LABEL_MS);
  };
  const copy = async (): Promise<void> => {
    try {
      await navigator.clipboard.writeText(props.text());
      show("Copied");
    } catch {
      show("Copy failed");
    }
  };

  return (
    <button type="button" onClick={() => void copy()} class={view.cls("code-copy")}>
      {label()}
    </button>
  );
}

function HighlightedCode(props: { readonly code: string; readonly language: string }): JSX.Element {
  let element: HTMLElement | undefined;
  const [visible, setVisible] = createSignal(false);
  const language = createMemo(() => props.language);
  const highlighter = createMemo(() => new CodeHighlighter(language()));
  const lines = createMemo(() => (visible() ? highlighter().update(props.code) : undefined));

  onSettled(() => {
    if (element === undefined) return;
    // onCleanup is forbidden inside onSettled; the returned function is its cleanup.
    return observeCodeBlockVisibility(element, () => {
      setVisible(true);
    });
  });

  return (
    <code ref={element}>
      <Show when={lines()} fallback={props.code}>
        {(current) => (
          // Keyed by the line itself: a finished line stays the same array, and so the same nodes.
          <For each={current()}>
            {(line, index) => (
              <>
                {index() > 0 ? "\n" : ""}
                <For each={line}>
                  {(token) => (token.scope === undefined ? token.text : <span data-token={token.scope}>{token.text}</span>)}
                </For>
              </>
            )}
          </For>
        )}
      </Show>
    </code>
  );
}

function FileTree(props: { readonly source: string }): JSX.Element {
  const view = useContext(ViewContext);
  const rows = createMemo(() => parseTree(props.source));
  return (
    <code data-file-tree="">
      <For each={rows()} keyed={false}>
        {(row, index) => (
          <>
            {index > 0 ? "\n" : ""}
            <span class={view.cls("tree-guide")}>{row().guide}</span>
            <span class={row().directory ? view.cls("tree-directory") : undefined}>{row().name}</span>
            <span class={view.cls("tree-comment")}>{row().gap + row().comment}</span>
          </>
        )}
      </For>
    </code>
  );
}

function CodeBlock(props: { readonly block: BlockOf<"code"> }): JSX.Element {
  const view = useContext(ViewContext);
  return (
    <div class={view.cls("code-surface")}>
      <div class={view.cls("code-header")}>
        <span class={view.cls("code-language")}>{props.block.language || "text"}</span>
        <Show when={props.block.title}>
          {(title) => (
            <span data-code-title="" class={view.cls("code-title")}>
              {title()}
            </span>
          )}
        </Show>
        <div class={view.cls("code-actions")}>
          <Show when={view.streaming() && !props.block.closed}>
            <span class={view.cls("code-status")}>streaming</span>
          </Show>
          <CopyButton text={() => props.block.code} />
        </div>
      </div>
      <pre>
        <Show
          when={props.block.language.toLowerCase() === "tree"}
          fallback={<HighlightedCode code={props.block.code} language={props.block.language} />}
        >
          <FileTree source={props.block.code} />
        </Show>
      </pre>
    </div>
  );
}

function ListItems(props: { readonly items: readonly ListItem[]; readonly tight: boolean; readonly refs: Refs }): JSX.Element {
  const view = useContext(ViewContext);
  return (
    <For each={props.items} keyed={false}>
      {(item) => (
        <li class={item().checked === undefined ? undefined : view.cls("task")}>
          <Show when={item().checked !== undefined}>
            <input
              type="checkbox"
              disabled
              checked={item().checked === true}
              aria-label={item().checked === true ? "Done" : "To do"}
            />
          </Show>
          <Blocks blocks={item().blocks} tight={props.tight} refs={props.refs} />
        </li>
      )}
    </For>
  );
}

function List(props: { readonly block: BlockOf<"list">; readonly refs: Refs }): JSX.Element {
  return (
    <Show
      when={props.block.ordered}
      fallback={
        <ul>
          <ListItems items={props.block.items} tight={props.block.tight} refs={props.refs} />
        </ul>
      }
    >
      <ol start={props.block.start}>
        <ListItems items={props.block.items} tight={props.block.tight} refs={props.refs} />
      </ol>
    </Show>
  );
}

function Table(props: { readonly block: BlockOf<"table">; readonly refs: Refs }): JSX.Element {
  const view = useContext(ViewContext);
  const align = (column: number): string => view.cls(`align-${props.block.align[column] ?? "left"}`);
  return (
    <div class={view.cls("table")}>
      <table>
        <thead>
          <tr>
            <For each={props.block.header} keyed={false}>
              {(cell, column) => (
                <th scope="col" class={align(column)}>
                  <InlineText text={cell()} refs={props.refs} />
                </th>
              )}
            </For>
          </tr>
        </thead>
        <tbody>
          <For each={props.block.rows} keyed={false}>
            {(row) => (
              <tr>
                <For each={row()} keyed={false}>
                  {(cell, column) => (
                    <td class={align(column)}>
                      <InlineText text={cell()} refs={props.refs} />
                    </td>
                  )}
                </For>
              </tr>
            )}
          </For>
        </tbody>
      </table>
    </div>
  );
}

const ALERT_TITLES: Readonly<Record<AlertKind, string>> = {
  note: "Note",
  tip: "Tip",
  important: "Important",
  warning: "Warning",
  caution: "Caution",
};

function BlockView(props: { readonly block: MarkdownBlock; readonly tight: boolean; readonly refs: Refs }): JSX.Element {
  const view = useContext(ViewContext);
  return (
    <Switch>
      <Match when={blockOf(props.block, "paragraph")}>
        {(b) => (
          <p
            data-streaming={b().tail === undefined ? undefined : ""}
            class={[view.cls("prose"), props.tight ? view.cls("tight") : ""]}
          >
            <InlineText text={b().text} tail={b().tail} refs={props.refs} />
          </p>
        )}
      </Match>
      <Match when={blockOf(props.block, "heading")}>
        {(b) => (
          <div
            role="heading"
            aria-level={b().level}
            data-streaming={b().tail === undefined ? undefined : ""}
            class={[view.cls("prose"), view.cls("heading")]}
          >
            <InlineText text={b().text} tail={b().tail} refs={props.refs} />
          </div>
        )}
      </Match>
      <Match when={blockOf(props.block, "code")}>{(b) => <CodeBlock block={b()} />}</Match>
      <Match when={blockOf(props.block, "list")}>{(b) => <List block={b()} refs={props.refs} />}</Match>
      <Match when={blockOf(props.block, "table")}>{(b) => <Table block={b()} refs={props.refs} />}</Match>
      <Match when={blockOf(props.block, "blockquote")}>
        {(b) => (
          <blockquote>
            <Blocks blocks={b().blocks} refs={props.refs} />
          </blockquote>
        )}
      </Match>
      <Match when={blockOf(props.block, "alert")}>
        {(b) => (
          <div role="note" data-alert={b().alert} class={view.cls("alert")}>
            <div class={view.cls("alert-title")}>
              <InlineText text={b().title || ALERT_TITLES[b().alert]} refs={props.refs} />
            </div>
            <Blocks blocks={b().blocks} refs={props.refs} />
          </div>
        )}
      </Match>
      <Match when={blockOf(props.block, "details")}>
        {(b) => (
          <details open={b().open}>
            <summary>
              <InlineText text={b().summary || "Details"} refs={props.refs} />
            </summary>
            <Blocks blocks={b().blocks} refs={props.refs} />
          </details>
        )}
      </Match>
      <Match when={props.block.kind === "rule"}>
        <hr />
      </Match>
    </Switch>
  );
}

function Blocks(props: { readonly blocks: readonly MarkdownBlock[]; readonly tight?: boolean; readonly refs: Refs }): JSX.Element {
  return (
    <For each={props.blocks} keyed={(block) => block.id}>
      {(block) => <BlockView block={block()} tight={props.tight === true} refs={props.refs} />}
    </For>
  );
}

export interface MarkdownViewProps {
  readonly text: string;
  /** More text may follow: unfinished syntax at the end is completed or held back. */
  readonly streaming?: boolean | undefined;
  /**
   * The address to link to for one written in the text, or `null` to show the link's text alone.
   * Replaces the default, `sanitizeUrl`, so it decides alone which schemes are safe.
   */
  readonly sanitizeUrl?: ((url: string) => string | null) | undefined;
  /** What every class name starts with, `toshi` by default; the package's stylesheet styles only that one. */
  readonly classPrefix?: string | undefined;
}

/**
 * GitHub-flavoured Markdown for text that may still be streaming. Finished blocks keep their
 * objects and their DOM; only the last one is parsed again, with its open ends healed. Raw HTML
 * is text and images are never fetched.
 */
export function MarkdownView(props: MarkdownViewProps): JSX.Element {
  const splitter = new MarkdownSplitter();
  const split = createMemo(() => splitter.update(props.text, props.streaming === true));
  const refs = createMemo(() => split().refs);
  const view: ViewOptions = {
    cls: (name) => `${props.classPrefix ?? "toshi"}-${name}`,
    safeUrl: (url) => (props.sanitizeUrl ?? sanitizeUrl)(url) ?? undefined,
    streaming: () => props.streaming === true,
  };

  return (
    <ViewContext value={view}>
      <div class={view.cls("markdown")}>
        <Blocks blocks={split().blocks} refs={() => refs()} />
      </div>
    </ViewContext>
  );
}
