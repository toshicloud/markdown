/**
 * Streaming Markdown and code highlighting, without a framework: strings in, plain data out.
 * This is the only entry point, and nothing here imports from outside the package.
 */
export { CodeHighlighter, highlightLine, resolveSupportedLanguage } from "./highlight.js";
export { parseInline } from "./inline.js";
export { MarkdownSplitter, splitStreamingMarkdown } from "./splitter.js";
export { parseTree } from "./tree.js";
export { observeCodeBlockVisibility } from "./visibility.js";
