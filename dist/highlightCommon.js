/** What the grammars are built from: questions about a place, vocabularies, and `codeGrammar`. */
/** An expression source that matches exactly `text`. */
export const exactly = (text) => text.replace(/[^\w\s]/g, "\\$&");
const isWordCode = (code) => (code >= 97 && code <= 122) || (code >= 65 && code <= 90) || (code >= 48 && code <= 57) || code === 95 || code === 36;
/** The word or the single mark before a place on its line; nothing at the line's start. */
export function previous({ line, at }) {
    let end = at;
    while (end > 0 && line.charCodeAt(end - 1) <= 32)
        end -= 1;
    let start = end;
    while (start > 0 && isWordCode(line.charCodeAt(start - 1)))
        start -= 1;
    return line.slice(start === end ? Math.max(0, end - 1) : start, end);
}
/** The first mark after a place that is not a space. */
export function upcoming({ line, end }) {
    let at = end;
    while (at < line.length && line.charCodeAt(at) <= 32)
        at += 1;
    return line.charAt(at);
}
export const startsLine = (place) => previous(place) === "";
export const afterSpace = ({ line, at }) => at === 0 || line.charCodeAt(at - 1) <= 32;
/** Looks words up in space-separated lists. */
export function vocabulary(lists, caseless = false) {
    const scopes = new Map();
    let scope;
    for (scope in lists) {
        for (const word of (lists[scope] ?? "").split(" "))
            scopes.set(word, scope);
    }
    return (word) => scopes.get(caseless ? word.toLowerCase() : word);
}
export const ESCAPED = { match: /\\.?/, scope: "constant" };
export const NUMBER = { match: /\d(?:[eEpP][+-]\d|\.(?=\d)|\w)*/, scope: "constant" };
/** A quoted text that never leaves its line; an unfinished one runs to the end of it. */
export const SHORT_STRING = /"(?:\\.|[^\\"])*"?|'(?:\\.|[^\\'])*'?/;
/** The rule that opens a string, and the mode it is read in. */
export function quoteMode(name, quote) {
    return {
        rule: {
            match: new RegExp(quote.open),
            scope: "string",
            enter: name,
            note: quote.close ?? ((opener) => opener),
            ...(quote.when === undefined ? {} : { when: quote.when }),
        },
        mode: {
            rules: (closer) => [
                ...(quote.inner ?? [ESCAPED]),
                { match: new RegExp(exactly(closer)), scope: "string", leave: true },
            ],
            plain: "string",
            ...(quote.tall === true ? {} : { oneLine: true, carry: /\\$/ }),
        },
    };
}
/** A comment that runs to `close`; one that nests counts its openers. */
export function commentMode(open, close, nests = false) {
    const rule = { match: new RegExp(exactly(open)), scope: "comment", enter: "comment" };
    const end = { match: new RegExp(exactly(close)), scope: "comment", leave: true };
    return { rule, mode: { rules: nests ? [end, rule] : [end], plain: "comment" } };
}
/** Double and single quotes with escapes, as most languages have them. */
export const PLAIN_QUOTES = [{ open: '"' }, { open: "'" }];
function nameScope(language) {
    const known = vocabulary(language.words, language.caseless);
    const declared = vocabulary(language.declares ?? {}, language.caseless);
    return (word, place) => {
        const before = previous(place);
        const called = upcoming(place) === "(";
        // A member may be called like a keyword: `promise.catch(…)`, `node.type`.
        if (before === ".")
            return called ? "function" : undefined;
        const scope = known(word) ?? declared(before);
        if (scope !== undefined)
            return scope;
        if (called)
            return "function";
        return language.pascalTypes === true && /^[A-Z]\w*[a-z]/.test(word) ? "type" : undefined;
    };
}
/** A grammar for anything made of words, numbers, strings and comments. */
export function codeGrammar(language) {
    const modes = { ...language.modes };
    const rules = [...(language.special ?? [])];
    rules.push({ match: new RegExp(`${exactly(language.lineComment ?? "//")}.*`), scope: "comment" });
    if (language.blockComment !== false) {
        const { rule, mode } = commentMode("/*", "*/", language.blockComment === "nests");
        rules.push(rule);
        modes["comment"] = mode;
    }
    (language.quotes ?? PLAIN_QUOTES).forEach((quote, index) => {
        const { rule, mode } = quoteMode(`quote${index}`, quote);
        rules.push(rule);
        modes[`quote${index}`] = mode;
    });
    rules.push({ match: new RegExp(language.name ?? "[A-Za-z_]\\w*"), scope: nameScope(language) }, NUMBER);
    return { ...modes, root: { rules } };
}
/**
 * Modes for code inside a string's braces (`${…}`, `#{…}`): `hole` ends at its own closing brace,
 * past any pair opened in it.
 */
export function holeModes(code, first = []) {
    const inside = [{ match: /\{/, enter: "braces" }, ...code];
    return {
        hole: { rules: [...first, { match: /\}/, scope: "keyword", leave: true }, ...inside] },
        braces: { rules: [{ match: /\}/, leave: true }, ...inside] },
    };
}
/** `grammar` with its modes renamed, to be part of another; its root becomes the mode `prefix`. */
export function embed(grammar, prefix, first) {
    const rename = (mode) => (mode === "root" ? prefix : `${prefix}.${mode}`);
    const move = (rule) => ({
        ...rule,
        ...(rule.enter === undefined ? {} : { enter: rename(rule.enter) }),
        ...(rule.become === undefined ? {} : { become: rename(rule.become) }),
    });
    return Object.fromEntries(Object.entries(grammar).map(([name, mode]) => {
        const { rules } = mode;
        const extra = name === "root" ? first : [];
        const moved = typeof rules === "function" ? (note) => rules(note).map(move) : [...extra, ...rules.map(move)];
        return [rename(name), { ...mode, rules: moved, ...(mode.then === undefined ? {} : { then: rename(mode.then) }) }];
    }));
}
