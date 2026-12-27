import { createContext, createMemo, createSignal, For, Match, onCleanup, onSettled, Show, Switch, useContext } from "solid-js";
import { CodeHighlighter, MarkdownSplitter, observeCodeBlockVisibility, parseInline, parseTree, } from "../index.js";
import { sanitizeUrl } from "./url.js";
export { sanitizeUrl } from "./url.js";
const ViewContext = createContext();
function inlineOf(node, kind) {
    return node.kind === kind ? node : undefined;
}
function blockOf(block, kind) {
    return block.kind === kind ? block : undefined;
}
function InlineNodes(props) {
    return (<For each={props.nodes} keyed={false}>
      {(node) => <InlineNode node={node()}/>}
    </For>);
}
function InlineNode(props) {
    return (<Switch fallback={inlineOf(props.node, "text")?.text}>
      <Match when={inlineOf(props.node, "code")}>
        {(node) => <code>{node().text}</code>}
      </Match>
      <Match when={inlineOf(props.node, "strong")}>
        {(node) => (<strong>
            <InlineNodes nodes={node().children}/>
          </strong>)}
      </Match>
      <Match when={inlineOf(props.node, "em")}>
        {(node) => (<em>
            <InlineNodes nodes={node().children}/>
          </em>)}
      </Match>
      <Match when={inlineOf(props.node, "del")}>
        {(node) => (<del>
            <InlineNodes nodes={node().children}/>
          </del>)}
      </Match>
      <Match when={inlineOf(props.node, "link")}>
        {(node) => <InlineLink node={node()}/>}
      </Match>
    </Switch>);
}
function InlineLink(props) {
    const view = useContext(ViewContext);
    // An address that is still streaming is styled as a link and leads nowhere yet.
    const href = createMemo(() => (props.node.pending ? undefined : view.safeUrl(props.node.href)));
    return (<Show when={props.node.pending || href() !== undefined} fallback={<InlineNodes nodes={props.node.children}/>}>
      <a href={href()} target="_blank" rel="noopener noreferrer">
        <InlineNodes nodes={props.node.children}/>
      </a>
    </Show>);
}
function InlineText(props) {
    // The block around a text is a new object on every token; the text itself mostly is not.
    const text = createMemo(() => props.text);
    const tail = createMemo(() => props.tail ?? "done");
    const nodes = createMemo(() => parseInline(text(), tail(), () => props.refs()));
    return <InlineNodes nodes={nodes()}/>;
}
const COPIED_LABEL_MS = 2000;
/** Reads `text` only when clicked, so code that streams in never touches the button. */
function CopyButton(props) {
    const view = useContext(ViewContext);
    const [label, setLabel] = createSignal("Copy");
    let timer;
    let disposed = false;
    onCleanup(() => {
        disposed = true;
        clearTimeout(timer);
    });
    const show = (next) => {
        if (disposed)
            return;
        setLabel(next);
        clearTimeout(timer);
        timer = setTimeout(() => setLabel("Copy"), COPIED_LABEL_MS);
    };
    const copy = async () => {
        try {
            await navigator.clipboard.writeText(props.text());
            show("Copied");
        }
        catch {
            show("Copy failed");
        }
    };
    return (<button type="button" onClick={() => void copy()} class={view.cls("code-copy")}>
      {label()}
    </button>);
}
function HighlightedCode(props) {
    let element;
    const [visible, setVisible] = createSignal(false);
    const language = createMemo(() => props.language);
    const highlighter = createMemo(() => new CodeHighlighter(language()));
    const lines = createMemo(() => (visible() ? highlighter().update(props.code) : undefined));
    onSettled(() => {
        if (element === undefined)
            return;
        // onCleanup is forbidden inside onSettled; the returned function is its cleanup.
        return observeCodeBlockVisibility(element, () => {
            setVisible(true);
        });
    });
    return (<code ref={element}>
      <Show when={lines()} fallback={props.code}>
        {(current) => (
        // Keyed by the line itself: a finished line stays the same array, and so the same nodes.
        <For each={current()}>
            {(line, index) => (<>
                {index() > 0 ? "\n" : ""}
                <For each={line}>
                  {(token) => (token.scope === undefined ? token.text : <span data-token={token.scope}>{token.text}</span>)}
                </For>
              </>)}
          </For>)}
      </Show>
    </code>);
}
function FileTree(props) {
    const view = useContext(ViewContext);
    const rows = createMemo(() => parseTree(props.source));
    return (<code data-file-tree="">
      <For each={rows()} keyed={false}>
        {(row, index) => (<>
            {index > 0 ? "\n" : ""}
            <span class={view.cls("tree-guide")}>{row().guide}</span>
            <span class={row().directory ? view.cls("tree-directory") : undefined}>{row().name}</span>
            <span class={view.cls("tree-comment")}>{row().gap + row().comment}</span>
          </>)}
      </For>
    </code>);
}
function CodeBlock(props) {
    const view = useContext(ViewContext);
    return (<div class={view.cls("code-surface")}>
      <div class={view.cls("code-header")}>
        <span class={view.cls("code-language")}>{props.block.language || "text"}</span>
        <Show when={props.block.title}>
          {(title) => (<span data-code-title="" class={view.cls("code-title")}>
              {title()}
            </span>)}
        </Show>
        <div class={view.cls("code-actions")}>
          <Show when={view.streaming() && !props.block.closed}>
            <span class={view.cls("code-status")}>streaming</span>
          </Show>
          <CopyButton text={() => props.block.code}/>
        </div>
      </div>
      <pre>
        <Show when={props.block.language.toLowerCase() === "tree"} fallback={<HighlightedCode code={props.block.code} language={props.block.language}/>}>
          <FileTree source={props.block.code}/>
        </Show>
      </pre>
    </div>);
}
function ListItems(props) {
    const view = useContext(ViewContext);
    return (<For each={props.items} keyed={false}>
      {(item) => (<li class={item().checked === undefined ? undefined : view.cls("task")}>
          <Show when={item().checked !== undefined}>
            <input type="checkbox" disabled checked={item().checked === true} aria-label={item().checked === true ? "Done" : "To do"}/>
          </Show>
          <Blocks blocks={item().blocks} tight={props.tight} refs={props.refs}/>
        </li>)}
    </For>);
}
function List(props) {
    return (<Show when={props.block.ordered} fallback={<ul>
          <ListItems items={props.block.items} tight={props.block.tight} refs={props.refs}/>
        </ul>}>
      <ol start={props.block.start}>
        <ListItems items={props.block.items} tight={props.block.tight} refs={props.refs}/>
      </ol>
    </Show>);
}
function Table(props) {
    const view = useContext(ViewContext);
    const align = (column) => view.cls(`align-${props.block.align[column] ?? "left"}`);
    return (<div class={view.cls("table")}>
      <table>
        <thead>
          <tr>
            <For each={props.block.header} keyed={false}>
              {(cell, column) => (<th scope="col" class={align(column)}>
                  <InlineText text={cell()} refs={props.refs}/>
                </th>)}
            </For>
          </tr>
        </thead>
        <tbody>
          <For each={props.block.rows} keyed={false}>
            {(row) => (<tr>
                <For each={row()} keyed={false}>
                  {(cell, column) => (<td class={align(column)}>
                      <InlineText text={cell()} refs={props.refs}/>
                    </td>)}
                </For>
              </tr>)}
          </For>
        </tbody>
      </table>
    </div>);
}
const ALERT_TITLES = {
    note: "Note",
    tip: "Tip",
    important: "Important",
    warning: "Warning",
    caution: "Caution",
};
function BlockView(props) {
    const view = useContext(ViewContext);
    return (<Switch>
      <Match when={blockOf(props.block, "paragraph")}>
        {(b) => (<p data-streaming={b().tail === undefined ? undefined : ""} class={[view.cls("prose"), props.tight ? view.cls("tight") : ""]}>
            <InlineText text={b().text} tail={b().tail} refs={props.refs}/>
          </p>)}
      </Match>
      <Match when={blockOf(props.block, "heading")}>
        {(b) => (<div role="heading" aria-level={b().level} data-streaming={b().tail === undefined ? undefined : ""} class={[view.cls("prose"), view.cls("heading")]}>
            <InlineText text={b().text} tail={b().tail} refs={props.refs}/>
          </div>)}
      </Match>
      <Match when={blockOf(props.block, "code")}>{(b) => <CodeBlock block={b()}/>}</Match>
      <Match when={blockOf(props.block, "list")}>{(b) => <List block={b()} refs={props.refs}/>}</Match>
      <Match when={blockOf(props.block, "table")}>{(b) => <Table block={b()} refs={props.refs}/>}</Match>
      <Match when={blockOf(props.block, "blockquote")}>
        {(b) => (<blockquote>
            <Blocks blocks={b().blocks} refs={props.refs}/>
          </blockquote>)}
      </Match>
      <Match when={blockOf(props.block, "alert")}>
        {(b) => (<div role="note" data-alert={b().alert} class={view.cls("alert")}>
            <div class={view.cls("alert-title")}>
              <InlineText text={b().title || ALERT_TITLES[b().alert]} refs={props.refs}/>
            </div>
            <Blocks blocks={b().blocks} refs={props.refs}/>
          </div>)}
      </Match>
      <Match when={blockOf(props.block, "details")}>
        {(b) => (<details open={b().open}>
            <summary>
              <InlineText text={b().summary || "Details"} refs={props.refs}/>
            </summary>
            <Blocks blocks={b().blocks} refs={props.refs}/>
          </details>)}
      </Match>
      <Match when={props.block.kind === "rule"}>
        <hr />
      </Match>
    </Switch>);
}
function Blocks(props) {
    return (<For each={props.blocks} keyed={(block) => block.id}>
      {(block) => <BlockView block={block()} tight={props.tight === true} refs={props.refs}/>}
    </For>);
}
/**
 * GitHub-flavoured Markdown for text that may still be streaming. Finished blocks keep their
 * objects and their DOM; only the last one is parsed again, with its open ends healed. Raw HTML
 * is text and images are never fetched.
 */
export function MarkdownView(props) {
    const splitter = new MarkdownSplitter();
    const split = createMemo(() => splitter.update(props.text, props.streaming === true));
    const refs = createMemo(() => split().refs);
    const view = {
        cls: (name) => `${props.classPrefix ?? "toshi"}-${name}`,
        safeUrl: (url) => (props.sanitizeUrl ?? sanitizeUrl)(url) ?? undefined,
        streaming: () => props.streaming === true,
    };
    return (<ViewContext value={view}>
      <div class={view.cls("markdown")}>
        <Blocks blocks={split().blocks} refs={() => refs()}/>
      </div>
    </ViewContext>);
}
