import { typescript } from "./highlightCode.js";
import { commentMode, embed, exactly, previous, SHORT_STRING, upcoming } from "./highlightCommon.js";
import { closesFence } from "./fences.js";
/** Pages, styles, Markdown and patches. */
const cssComment = commentMode("/*", "*/");
/** Whether a word in a rule's braces belongs to a nested selector: its line opens braces, or goes on. */
function startsNestedRule({ line, at }) {
    const brace = line.indexOf("{", at);
    const end = line.indexOf(";", at);
    if (brace !== -1)
        return end === -1 || brace < end;
    return line.trimEnd().endsWith(",") && !line.includes(": ");
}
/** The rules of a stylesheet, outside any braces or in a rule's. */
function cssRules(nested) {
    const selects = (place) => !/^\s*@/.test(place.line) && (!nested || startsNestedRule(place));
    const inSelector = (scope, otherwise) => (_text, place) => (selects(place) ? scope : otherwise);
    return [
        cssComment.rule,
        // Not the slashes of `url(https://…)`.
        { match: /\/\/.*/, scope: "comment", when: ({ line, at }) => line.charAt(at - 1) !== ":" },
        { match: SHORT_STRING, scope: "string" },
        { match: /@[\w-]+|![a-z]+/, scope: "keyword" },
        { match: /(?:--|\$)[\w-]+/, scope: "variable" },
        { match: /#[\w-]+/, scope: inSelector("type", "constant") },
        { match: /\.[A-Za-z_-][\w-]*/, scope: inSelector("type") },
        { match: /::?[a-z][\w-]*/, scope: "keyword", when: selects },
        { match: /\[[^\]]*\]?/, scope: inSelector("property") },
        {
            match: /-?[A-Za-z_][\w-]*/,
            scope: (_name, place) => {
                if (selects(place))
                    return "tag";
                if (upcoming(place) === "(")
                    return "function";
                return upcoming(place) === ":" && /^[{;(]?$/.test(previous(place)) ? "property" : undefined;
            },
        },
        { match: /[-+]?\.?\d[\d.]*(?:%|[a-z]+)?/, scope: "constant" },
        { match: /\{/, enter: "block" },
    ];
}
export const css = {
    root: { rules: cssRules(false) },
    block: { rules: [{ match: /\}/, leave: true }, ...cssRules(true)] },
    comment: cssComment.mode,
};
/** A tag up to its `>`, after which comes `content`, or whatever the tag stood in. */
const htmlTag = (content) => ({
    rules: [
        { match: /\/?>/, scope: "tag", ...(content === undefined ? { leave: true } : { become: content }) },
        { match: /["']/, scope: "string", enter: "attribute", note: (quote) => quote },
        { match: /[^\s"'<>/=]+/, scope: (_name, place) => (/^[</]$/.test(previous(place)) ? "tag" : "property") },
    ],
});
const closingTag = (name) => ({ match: new RegExp(`</${name}\\s*>`), scope: "tag", leave: true });
const htmlComment = commentMode("<!--", "-->");
export const html = {
    root: {
        rules: [
            htmlComment.rule,
            { match: /<[!?][^>]*>?/, scope: "meta" },
            { match: /<(?=script\b)/, scope: "tag", enter: "scriptTag" },
            { match: /<(?=style\b)/, scope: "tag", enter: "styleTag" },
            { match: /<\/?(?=[A-Za-z])/, scope: "tag", enter: "tag" },
            { match: /&#?\w+;/, scope: "constant" },
        ],
    },
    comment: htmlComment.mode,
    tag: htmlTag(),
    scriptTag: htmlTag("script"),
    styleTag: htmlTag("style"),
    attribute: {
        rules: (quote) => [{ match: new RegExp(exactly(quote)), scope: "string", leave: true }],
        plain: "string",
    },
    ...embed(typescript, "script", [closingTag("script")]),
    ...embed(css, "style", [closingTag("style")]),
};
export const markdown = {
    root: {
        rules: [
            {
                match: /^[\s>]*(?:[-*+]\s+)?(?:~{3,}.*|`{3,}[^`]*$)/,
                scope: "meta",
                enter: "fence",
                note: (text) => /~+|`+/.exec(text)?.[0] ?? "",
            },
            { match: /^ {0,3}#{1,6}(?:\s.*|$)/, scope: "heading" },
            { match: /^ {0,3}(?:[-*_=]\s*){3,}$/, scope: "meta" },
            { match: />+/, scope: "meta", when: (place) => /^>?$/.test(previous(place)) },
            { match: /(?:[-*+]|\d+[.)])(?:\s+\[[ xX]\])?(?=\s)/, scope: "keyword", when: (place) => /^>?$/.test(previous(place)) },
            { match: /`+[^`]+`+/, scope: "string" },
            { match: /\*\*[^\s*].*?\*\*|__[^\s_].*?__/, scope: "strong" },
            { match: /\*[^\s*][^*]*\*|_[^\s_][^_]*_/, scope: "emphasis" },
            { match: /!?\[[^\]]*\]\([^()]*\)|https?:\/\/[^\s<>()]+/, scope: "link" },
            { match: /<\/?[A-Za-z][^<>]*>/, scope: "tag" },
            // Whole words, so the underscores inside one are its own.
            { match: /[A-Za-z0-9]\w*/ },
        ],
    },
    fence: {
        rules: [{ match: /^\s*[`~]+\s*$/, scope: "meta", when: ({ line, note }) => closesFence(line, note), leave: true }],
        plain: "string",
    },
};
const DIFF_HEADER = /^(?:diff|index|similarity|dissimilarity|rename|copy|new file|deleted file|old mode|new mode|Binary files|---|\+\+\+)(?: |$)/;
export const diff = {
    root: {
        rules: [
            {
                match: /.+/,
                scope: (line) => {
                    if (DIFF_HEADER.test(line) || line.startsWith("\\"))
                        return "comment";
                    if (line.startsWith("@@"))
                        return "meta";
                    if (line.startsWith("+"))
                        return "inserted";
                    return line.startsWith("-") ? "deleted" : undefined;
                },
            },
        ],
    },
};
