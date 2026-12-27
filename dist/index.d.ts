/**
 * Streaming Markdown and code highlighting, without a framework: strings in, plain data out.
 * Nothing here imports from outside the package; the optional Solid view is an entry point of its own.
 */
export { CodeHighlighter, highlightLine, resolveSupportedLanguage, type HighlightedCode } from "./highlight.js";
export type { HighlightedLine, LineState, Scope, Token } from "./highlightEngine.js";
export { parseInline } from "./inline.js";
export { MarkdownSplitter, splitStreamingMarkdown, type PrefixFreezeResult, type SplitResult } from "./splitter.js";
export { parseTree, type TreeRow } from "./tree.js";
export type { AlertKind, BlockOf, CellAlign, Inline, LinkRefs, ListItem, MarkdownBlock, Tail } from "./types.js";
export { observeCodeBlockVisibility } from "./visibility.js";
