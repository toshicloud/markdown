import { readEntity } from "./entities.js";
/**
 * Inline Markdown in one left-to-right pass. Delimiter runs and brackets sit in the output as
 * literal text until something closes them, so whatever stays open is already drawn as written.
 *
 * With a `tail` the text is still streaming, and its end is healed: what is open there is closed
 * (`**bo` is bold, `[docs](https://exa` a link that is not clickable yet) and a delimiter with
 * nothing after it is held back. Settled text gets none of this.
 */
/** Emphasis runs open at once; past this a run is text, so a hostile line stays linear. */
const MAX_OPENERS = 64;
const MAX_PAREN_DEPTH = 32;
/** Emphasis nests this deep; past it the delimiters are text, so walking the result stays shallow. */
export const MAX_INLINE_DEPTH = 32;
const NO_REFS = new Map();
const SPECIAL_RE = /[\\`*_~[\]<&]|!\[|https?:\/\/|www\./gi;
const ASCII_PUNCTUATION_RE = /[!-/:-@[-`{-~]/;
const PUNCTUATION_RE = /[\p{P}\p{S}]/u;
const ANGLE_LINK_RE = /<([a-z][a-z\d+.-]{1,31}:[^\s<>]*)>/iy;
const ANGLE_EMAIL_RE = /<([\w.!#$%&'*+/=?^{|}~-]+@[\w-]+(?:\.[\w-]+)+)>/y;
const PARTIAL_ANGLE_RE = /<(https?:\/\/[^\s<>]*)$/iy;
/** Full-width punctuation ends a bare address: a real URL would have it percent-encoded. */
const BARE_LINK_RE = /(?:https?:\/\/|www\.)[^\s<`。，、；：！？（）【】《》「」『』]+/iy;
export function normalizeLabel(label) {
    return label.trim().replace(/\s+/g, " ").toLowerCase();
}
/** What a link's address says once its escapes and entities are read. */
export function unescapeText(text) {
    if (!/[\\&]/.test(text))
        return text;
    let out = "";
    for (let at = 0; at < text.length;) {
        const char = text.charAt(at);
        const next = text.charAt(at + 1);
        const entity = char === "&" ? readEntity(text, at) : undefined;
        if (char === "\\" && ASCII_PUNCTUATION_RE.test(next)) {
            out += next;
            at += 2;
        }
        else if (entity !== undefined) {
            out += entity.text;
            at = entity.end;
        }
        else {
            out += char;
            at += 1;
        }
    }
    return out;
}
/** Joins neighbouring text nodes. */
function merge(nodes) {
    const out = [];
    let text = "";
    const flush = () => {
        if (text.length > 0)
            out.push({ kind: "text", text });
        text = "";
    };
    for (const node of nodes) {
        if (node.kind === "text") {
            text += node.text;
        }
        else {
            flush();
            out.push(node);
        }
    }
    flush();
    return out;
}
/** A link's own words: an address in them is not a link of its own. */
function withoutLinks(nodes) {
    return nodes.flatMap((node) => {
        if (node.kind === "link")
            return node.children;
        if (node.kind === "text" || node.kind === "code")
            return [node];
        return [{ kind: node.kind, children: withoutLinks(node.children) }];
    });
}
function wrap(char, size, children) {
    return { kind: char === "~" ? "del" : size === 2 ? "strong" : "em", children };
}
/**
 * A run with its neighbours that stands for itself: a glob (`*.ts`, `src/**`), a product (`2*3`,
 * `2**8`), a quoted or listed mark (`"*"`, `*,`) or gettext's `_("…")`.
 */
const LITERAL_RUN_RE = /^(?:\/|[^*_~]?[*_~]+[)\]}|,;/]|(["'])[*_~]+\1|\d[*_~]+\d|[^*_~]?[*_][.:!?=]|[^*_~]?_\(|[\p{L}\p{N}][*_](?![*_]))/u;
function standsForItself(text, start, end) {
    return LITERAL_RUN_RE.test(text.slice(Math.max(0, start - 1), end + 1));
}
class InlineParser {
    text;
    refs;
    tail;
    at = 0;
    out = [];
    openers = [];
    brackets = [];
    /** How deep the nodes in `out` nest; text and code, which hold nothing, are not listed. */
    heights = new Map();
    /** Lengths of backtick runs known to have no closer further on. */
    unclosedCode = new Set();
    constructor(text, refs, tail) {
        this.text = text;
        this.refs = refs;
        this.tail = tail;
    }
    parse() {
        const { text } = this;
        while (this.at < text.length) {
            SPECIAL_RE.lastIndex = this.at;
            const found = SPECIAL_RE.exec(text);
            if (found === null) {
                this.literal(text.length);
                break;
            }
            if (found.index > this.at)
                this.literal(found.index);
            this.special(found[0]);
        }
        if (this.tail !== "done")
            this.closeOpenEmphasis();
        return merge(this.out);
    }
    /** The text up to `end`, as written. */
    literal(end) {
        this.out.push({ kind: "text", text: this.text.slice(this.at, end) });
        this.at = end;
    }
    special(token) {
        switch (token) {
            case "\\":
                return this.escape();
            case "`":
                return this.codeSpan();
            case "*":
            case "_":
            case "~":
                return this.delimiterRun(token);
            case "[":
            case "![":
                this.brackets.push({
                    at: this.out.length,
                    source: this.at,
                    image: token === "![",
                    openers: this.openers.length,
                    active: true,
                });
                return this.literal(this.at + token.length);
            case "]":
                return this.closeBracket();
            case "<":
                return this.angle();
            case "&": {
                const entity = readEntity(this.text, this.at);
                if (entity === undefined)
                    return this.literal(this.at + 1);
                this.out.push({ kind: "text", text: entity.text });
                this.at = entity.end;
                return;
            }
            default:
                return this.bareLink(token);
        }
    }
    escape() {
        const next = this.text.charAt(this.at + 1);
        if (next === "") {
            if (this.tail === "partial")
                this.at += 1;
            else
                this.literal(this.at + 1);
        }
        else if (next === "\n") {
            this.at += 1;
        }
        else if (ASCII_PUNCTUATION_RE.test(next)) {
            this.at += 1;
            this.literal(this.at + 1);
        }
        else {
            this.literal(this.at + 1);
        }
    }
    codeSpan() {
        const { text, at: start } = this;
        let from = start;
        while (text.charAt(from) === "`")
            from += 1;
        const run = from - start;
        let close = -1;
        if (!this.unclosedCode.has(run)) {
            const ticks = /`+/g;
            ticks.lastIndex = from;
            let found = ticks.exec(text);
            while (found !== null && found[0].length !== run)
                found = ticks.exec(text);
            close = found?.index ?? -1;
        }
        if (close === -1 && this.tail === "done") {
            this.unclosedCode.add(run);
            return this.literal(from);
        }
        let code = close === -1 ? text.slice(from) : text.slice(from, close);
        // The first backticks of the closing run are not the code's.
        if (close === -1 && this.tail === "partial") {
            let end = code.length;
            while (code.charAt(end - 1) === "`")
                end -= 1;
            code = code.slice(0, end);
        }
        code = code.replace(/\n/g, " ");
        if (code.startsWith(" ") && (close === -1 || code.endsWith(" ")) && code.trim().length > 0) {
            code = code.slice(1, close === -1 ? undefined : -1);
        }
        if (code.length > 0)
            this.out.push({ kind: "code", text: code });
        this.at = close === -1 ? text.length : close + run;
    }
    delimiterRun(char) {
        const { text, at: start } = this;
        let end = start;
        while (text.charAt(end) === char)
            end += 1;
        const run = end - start;
        const atEnd = end === text.length && this.tail === "partial";
        if (char === "~" && run !== 2 && !(atEnd && run === 1))
            return this.literal(end);
        const before = start === 0 ? "\n" : text.charAt(start - 1);
        const after = end === text.length ? "\n" : text.charAt(end);
        const spaceBefore = /\s/.test(before);
        const spaceAfter = /\s/.test(after);
        const markBefore = PUNCTUATION_RE.test(before);
        const markAfter = PUNCTUATION_RE.test(after);
        const left = !spaceAfter && (!markAfter || spaceBefore || markBefore);
        const right = !spaceBefore && (!markBefore || spaceAfter || markAfter);
        const canOpen = left && (char !== "_" || !right || markBefore);
        const canClose = right && (char !== "_" || !left || markAfter);
        if (atEnd) {
            // The run may still be growing: it closes what it matches whole, and shows nothing itself.
            const opener = this.openers.findLast((candidate) => candidate.char === char);
            if (canClose && opener !== undefined && opener.open <= run)
                this.closeRun(char, run, false);
            this.at = end;
            return;
        }
        const rest = canClose ? this.closeRun(char, run, canOpen) : run;
        if (rest > 0) {
            const node = { kind: "text", text: char.repeat(rest) };
            if (canOpen && this.openers.length < MAX_OPENERS) {
                const literal = standsForItself(text, start, end);
                this.openers.push({ node, at: this.out.length, char, run, open: rest, tooDeep: false, canClose, literal });
            }
            this.out.push(node);
        }
        this.at = end;
    }
    /** Closes open emphasis with a run of `char`; how much of the run is left over. */
    closeRun(char, run, canOpen) {
        let left = run;
        for (let i = this.openers.length - 1; i >= 0 && left > 0;) {
            const opener = this.openers[i];
            if (opener === undefined)
                break;
            // The rule of three: `*a**b*` is one emphasis, not two halves of a strong one.
            const odd = (canOpen || opener.canClose) && (opener.run + run) % 3 === 0 && (opener.run % 3 !== 0 || run % 3 !== 0);
            if (opener.tooDeep || opener.char !== char || (char !== "~" && odd)) {
                i -= 1;
                continue;
            }
            const size = Math.min(2, left, opener.open);
            if (!this.wrapFrom(opener, size)) {
                opener.tooDeep = true;
                i -= 1;
                continue;
            }
            left -= size;
            this.openers.length = opener.open > 0 ? i + 1 : i;
            if (opener.open === 0)
                i -= 1;
        }
        return left;
    }
    /** How deep a node that holds everything from `start` on would nest. */
    heightFrom(start) {
        let height = 0;
        for (let i = start; i < this.out.length; i += 1) {
            const node = this.out[i];
            if (node !== undefined)
                height = Math.max(height, this.heights.get(node) ?? 0);
        }
        return height + 1;
    }
    /** Turns everything after `opener` into emphasis of `size` delimiters, unless it nests too deep. */
    wrapFrom(opener, size) {
        const height = this.heightFrom(opener.at + 1);
        if (height > MAX_INLINE_DEPTH)
            return false;
        const children = merge(this.out.splice(opener.at + 1));
        opener.open -= size;
        opener.node.text = opener.char.repeat(opener.open);
        if (opener.open === 0)
            this.out.length = opener.at;
        const node = wrap(opener.char, size, children);
        this.heights.set(node, height);
        this.out.push(node);
        // A bracket opened inside the emphasis cannot close outside it.
        while ((this.brackets.at(-1)?.at ?? -1) > opener.at)
            this.brackets.pop();
        return true;
    }
    closeOpenEmphasis() {
        for (let opener = this.openers.pop(); opener !== undefined; opener = this.openers.pop()) {
            if (opener.literal)
                continue;
            const empty = this.out.slice(opener.at + 1).every((node) => node.kind === "text" && node.text.trim().length === 0);
            if (empty) {
                this.out.splice(opener.at, 1);
                continue;
            }
            while (opener.open > 0) {
                // What is too deep for this opener is too deep for those before it.
                if (!this.wrapFrom(opener, Math.min(2, opener.open)))
                    return;
            }
        }
    }
    closeBracket() {
        const bracket = this.brackets.pop();
        const target = bracket?.active === true ? this.target(bracket) : undefined;
        if (bracket === undefined || target === undefined)
            return this.literal(this.at + 1);
        this.openers.length = Math.min(this.openers.length, bracket.openers);
        this.at = target.end;
        if (bracket.image) {
            // Never an <img>: a remote picture would be fetched on sight, so it stays its own source text.
            this.out.length = bracket.at;
            this.out.push({ kind: "text", text: this.text.slice(bracket.source, target.end) });
            return;
        }
        const height = this.heightFrom(bracket.at + 1);
        const children = withoutLinks(merge(this.out.splice(bracket.at).slice(1)));
        const link = { kind: "link", href: target.href, children, pending: target.pending };
        this.heights.set(link, height);
        this.out.push(link);
        for (const outer of this.brackets) {
            if (!outer.image)
                outer.active = false;
        }
    }
    /** What the `]` at the cursor links to: `(address "title")`, `[label]`, `[]` or its own words. */
    target(bracket) {
        const { text, at } = this;
        if (text.charAt(at + 1) === "(") {
            const inline = this.inlineTarget(at + 2);
            if (inline !== undefined)
                return inline;
        }
        const own = text.slice(bracket.source + (bracket.image ? 2 : 1), at);
        const explicit = /^\[([^[\]]*)\]/.exec(text.slice(at + 1, at + 1002));
        const label = explicit?.[1]?.trim() ? explicit[1] : own;
        const href = this.refs().get(normalizeLabel(label));
        return href === undefined ? undefined : { href, end: at + 1 + (explicit?.[0].length ?? 0), pending: false };
    }
    inlineTarget(from) {
        const { text } = this;
        const skipSpace = (at) => {
            while (at < text.length && /\s/.test(text.charAt(at)))
                at += 1;
            return at;
        };
        // Text that ends inside the address: a link whose address is on its way, or no link at all.
        const unfinished = this.tail === "done" ? undefined : { href: "", end: text.length, pending: true };
        const start = skipSpace(from);
        let at = start;
        let raw;
        if (text.charAt(at) === "<") {
            while (at < text.length && !/[>\n]/.test(text.charAt(at)))
                at += 1;
            if (at === text.length)
                return unfinished;
            if (text.charAt(at) === "\n")
                return undefined;
            raw = text.slice(start + 1, at);
            at += 1;
        }
        else {
            let depth = 0;
            for (; at < text.length && !/\s/.test(text.charAt(at)); at += 1) {
                const char = text.charAt(at);
                if (char === "\\")
                    at += 1;
                else if (char === "(")
                    depth += 1;
                else if (char === ")") {
                    if (depth === 0)
                        break;
                    depth -= 1;
                }
                if (depth > MAX_PAREN_DEPTH)
                    return undefined;
            }
            if (at >= text.length)
                return unfinished;
            if (depth > 0)
                return undefined;
            raw = text.slice(start, at);
        }
        const address = at;
        at = skipSpace(at);
        const quote = text.charAt(at);
        if (at > address && /["'(]/.test(quote)) {
            const closer = quote === "(" ? ")" : quote;
            for (at += 1; at < text.length && text.charAt(at) !== closer; at += 1) {
                if (text.charAt(at) === "\\")
                    at += 1;
            }
            at = skipSpace(at + 1);
        }
        if (at >= text.length)
            return unfinished;
        return text.charAt(at) === ")" ? { href: unescapeText(raw), end: at + 1, pending: false } : undefined;
    }
    link(href, words, end, pending) {
        this.out.push({ kind: "link", href, children: [{ kind: "text", text: words }], pending });
        this.at = end;
    }
    angle() {
        const { text, at } = this;
        for (const [pattern, scheme] of [[ANGLE_LINK_RE, ""], [ANGLE_EMAIL_RE, "mailto:"]]) {
            pattern.lastIndex = at;
            const words = pattern.exec(text)?.[1];
            if (words !== undefined)
                return this.link(scheme + words, words, pattern.lastIndex, false);
        }
        PARTIAL_ANGLE_RE.lastIndex = at;
        const partial = this.tail === "partial" ? PARTIAL_ANGLE_RE.exec(text)?.[1] : undefined;
        if (partial !== undefined)
            return this.link("", partial, text.length, true);
        this.literal(at + 1);
    }
    bareLink(prefix) {
        const { text, at } = this;
        const before = text.charAt(at - 1);
        BARE_LINK_RE.lastIndex = at;
        // An address in quotes or after `=` is an attribute of the raw HTML around it.
        let url = before === "" || /[\s*_~([\u0080-\uffff]/.test(before) ? (BARE_LINK_RE.exec(text)?.[0] ?? "") : "";
        if (this.brackets.length > 0 && url.includes("]"))
            url = url.slice(0, url.indexOf("]"));
        let parens = 0;
        for (const char of url)
            parens += char === "(" ? 1 : char === ")" ? -1 : 0;
        for (;;) {
            if (/[?!.,:;*_~'"]$/.test(url)) {
                url = url.replace(/&\w+;$|.$/, "");
            }
            else if (url.endsWith(")") && parens < 0) {
                url = url.slice(0, -1);
                parens += 1;
            }
            else {
                break;
            }
        }
        const web = prefix.toLowerCase() === "www.";
        if (url.length <= prefix.length || (web && !url.slice(prefix.length).includes("."))) {
            return this.literal(at + prefix.length);
        }
        const end = at + url.length;
        const pending = this.tail === "partial" && end === text.length;
        this.link(web ? `http://${url}` : url, url, end, pending);
    }
}
/** `refs` is only called for text that may refer to a definition. */
export function parseInline(text, tail = "done", refs = () => NO_REFS) {
    return new InlineParser(text, refs, tail).parse();
}
