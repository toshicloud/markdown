/**
 * Streaming Markdown and code highlighting, without a framework: strings in, plain data out.
 * Nothing here imports from outside the package; the optional Solid view is an entry point of its own.
 */
export { CodeHighlighter, highlightLine, resolveSupportedLanguage } from "./highlight.js";
export { parseInline } from "./inline.js";
export { MarkdownSplitter, splitStreamingMarkdown } from "./splitter.js";
export { parseTree } from "./tree.js";
export { observeCodeBlockVisibility } from "./visibility.js";
