import { codeGrammar, ESCAPED, exactly, holeModes, PLAIN_QUOTES, previous } from "./highlightCommon.js";
/** Programming languages. */
const SCRIPT_CONTROL = "if else switch case default for while do break continue return throw try catch finally await yield async of in";
const SCRIPT_KEYWORDS = `${SCRIPT_CONTROL} import export from as const let var function class extends static get set new delete typeof instanceof ` +
    "void this super with debugger using";
const TYPE_KEYWORDS = "type interface enum namespace module declare abstract implements private protected public readonly override keyof infer " +
    "is asserts satisfies unique accessor";
/** What an expression can start after: any operator or opening mark, or a word that wants a value. */
const beforeExpression = (place) => /^(?:|[^\w$)\].'"`]|return|typeof|case|default|do|else|in|of|new|delete|void|throw|yield|await)$/.test(previous(place));
const SCRIPT_REGEX = {
    match: /\/(?![/*])(?:\[(?:\\.|[^\\\]])*\]|\\.|[^\\/[])+\/[a-z]*/,
    scope: "string",
    when: beforeExpression,
};
const TAG_OPEN = /<(?=[A-Za-z>])/;
const SCRIPT_HOLE = { match: /\{/, scope: "keyword", enter: "hole" };
/** Prose between two tags does not start like this: the tag was a type argument after all. */
const SCRIPT_LINE = /^\s*(?:[)\]}]|(?:import|export|const|let|var|function|class|interface|type|return)\s[^<]*[;={(])/;
const JSX_MODES = {
    jsxTag: {
        rules: [
            { match: /\/>/, scope: "tag", leave: true },
            { match: />/, scope: "tag", become: "jsxText" },
            SCRIPT_HOLE,
            { match: /"[^"]*"?|'[^']*'?/, scope: "string" },
            { match: /[A-Za-z][\w.:-]*/, scope: (_name, place) => (previous(place) === "<" ? "tag" : "property") },
        ],
    },
    jsxText: {
        rules: [
            { match: /<\//, scope: "tag", become: "jsxClose" },
            { match: TAG_OPEN, scope: "tag", enter: "jsxTag" },
            SCRIPT_HOLE,
        ],
        outside: (line) => SCRIPT_LINE.test(line),
    },
    jsxClose: { rules: [{ match: />/, scope: "tag", leave: true }], plain: "tag" },
};
const JSX_ELEMENT = {
    match: TAG_OPEN,
    scope: "tag",
    enter: "jsxTag",
    // `<T,>(…)`, `<T extends …>` and `<T>(…)` are the type parameters of an arrow function.
    when: (place) => beforeExpression(place) && !/^<\w+(?:\s*,|\s+extends\b|>\()/.test(place.line.slice(place.at, place.at + 80)),
};
function script(typed, jsx) {
    const { root, ...modes } = codeGrammar({
        name: "[A-Za-z_$][\\w$]*",
        words: {
            keyword: typed ? `${SCRIPT_KEYWORDS} ${TYPE_KEYWORDS}` : SCRIPT_KEYWORDS,
            constant: "null undefined true false NaN Infinity",
            ...(typed ? { type: "string number boolean bigint symbol object any unknown never" } : {}),
        },
        declares: { function: "function", type: "class interface enum type extends implements" },
        pascalTypes: true,
        quotes: [...PLAIN_QUOTES, { open: "`", tall: true, inner: [ESCAPED, { match: /\$\{/, scope: "keyword", enter: "hole" }] }],
        special: [...(jsx ? [JSX_ELEMENT] : []), { match: /@[A-Za-z_$][\w$.]*/, scope: "meta" }],
        ...(jsx ? { modes: JSX_MODES } : {}),
    });
    // After the comments, which start with a slash too.
    const rules = [...root.rules, SCRIPT_REGEX];
    return { root: { rules }, ...modes, ...holeModes(rules) };
}
export const typescript = script(true, false);
export const tsx = script(true, true);
export const javascript = script(false, true);
const lowerCase = (opener) => opener.toLowerCase();
/** The note is the string's prefix and quote, in lower case: `rf"""`. */
function pythonString(note) {
    const [, prefix = "", quote = ""] = /^([a-z]*)(.*)$/.exec(note) ?? [];
    const rules = [{ match: new RegExp(quote), scope: "string", leave: true }];
    if (!prefix.includes("r"))
        rules.push(ESCAPED);
    if (prefix.includes("f")) {
        rules.push({ match: /\{\{|\}\}/, scope: "constant" }, { match: /\{/, scope: "keyword", enter: "hole" });
    }
    return rules;
}
function pythonGrammar() {
    const { root } = codeGrammar({
        words: {
            keyword: "def class lambda return yield if elif else for while break continue pass try except finally raise with as import from " +
                "global nonlocal del assert async await match case type and or not is in",
            constant: "None True False Ellipsis NotImplemented",
            variable: "self cls",
        },
        declares: { function: "def", type: "class" },
        pascalTypes: true,
        lineComment: "#",
        blockComment: false,
        quotes: [],
        special: [
            { match: /(?:[bBfFrRuU]{1,2})?(?:"""|''')/, scope: "string", enter: "tallString", note: lowerCase },
            { match: /(?:[bBfFrRuU]{1,2})?["']/, scope: "string", enter: "string", note: lowerCase },
            { match: /^\s*@[A-Za-z_][\w.]*/, scope: "meta" },
        ],
    });
    return {
        root,
        string: { rules: pythonString, plain: "string", oneLine: true, carry: /\\$/ },
        tallString: { rules: pythonString, plain: "string" },
        ...holeModes(root.rules, [
            // `!r` and `:>10.2f` say how the value is written.
            { match: /![ars](?=[:}])/, scope: "constant" },
            { match: /:[^{}[\]()"']*(?=\})/, scope: "constant" },
        ]),
    };
}
export const python = pythonGrammar();
export const rust = codeGrammar({
    words: {
        keyword: "fn let mut const static struct enum union trait impl type mod use pub crate extern where unsafe async await move ref dyn " +
            "if else match for while loop in break continue return as super",
        type: "u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64 bool char str String Vec Option Result Box",
        constant: "true false None Some Ok Err",
        variable: "self Self",
    },
    declares: { function: "fn", type: "struct enum union trait type impl" },
    pascalTypes: true,
    blockComment: "nests",
    quotes: [
        { open: 'b?r#*"', close: (opener) => `"${"#".repeat(opener.split("#").length - 1)}`, inner: [], tall: true },
        { open: 'b?"', close: () => '"', tall: true },
    ],
    special: [
        { match: /b?'(?:\\u\{\w+\}|\\x\w\w|\\.|[^\\'])'/, scope: "string" },
        // A lifetime has no closing quote.
        { match: /'[a-z_]\w*/, scope: "variable" },
        { match: /#!?\[[^\]]*\]?/, scope: "meta" },
        { match: /[a-z_]\w*!(?!=)/, scope: "function" },
    ],
});
export const go = codeGrammar({
    words: {
        keyword: "package import func type struct interface map chan var const if else for range switch select case default fallthrough " +
            "break continue goto return go defer",
        type: "string bool byte rune error any int int8 int16 int32 int64 uint uint8 uint16 uint32 uint64 uintptr float32 float64 " +
            "complex64 complex128 comparable",
        constant: "nil true false iota",
    },
    declares: { function: "func", type: "type" },
    quotes: [...PLAIN_QUOTES, { open: "`", inner: [], tall: true }],
});
const C_KEYWORDS = "if else for while do switch case default break continue return goto struct union enum typedef const volatile static extern " +
    "inline register restrict sizeof auto";
const C_TYPES = "void char short int long float double signed unsigned bool size_t ssize_t int8_t int16_t int32_t int64_t uint8_t uint16_t " +
    "uint32_t uint64_t FILE";
/** `#include <stdio.h>` and its kin: the line is the preprocessor's, with its strings and comments. */
const DIRECTIVE = { match: /^\s*#\s*[a-z]+/, scope: "meta", enter: "directive" };
const DIRECTIVE_MODE = {
    rules: [
        { match: /\/[/*].*/, scope: "comment" },
        { match: /<[\w./+-]+>|"[^"]*"?/, scope: "string" },
    ],
    plain: "meta",
    oneLine: true,
    carry: /\\$/,
};
export const c = codeGrammar({
    words: { keyword: C_KEYWORDS, type: C_TYPES, constant: "NULL true false" },
    declares: { type: "struct union enum" },
    special: [DIRECTIVE],
    modes: { directive: DIRECTIVE_MODE },
});
export const cpp = codeGrammar({
    words: {
        keyword: `${C_KEYWORDS} class public private protected friend virtual override final explicit mutable operator template typename ` +
            "concept requires namespace using new delete this throw try catch noexcept constexpr consteval constinit decltype " +
            "static_cast dynamic_cast const_cast reinterpret_cast static_assert co_await co_return co_yield",
        type: `${C_TYPES} string string_view vector map set optional variant unique_ptr shared_ptr`,
        constant: "nullptr NULL true false",
    },
    declares: { type: "class struct union enum namespace typename concept" },
    quotes: [{ open: 'R"\\w*\\(', close: (opener) => `)${opener.slice(2, -1)}"`, inner: [], tall: true }, ...PLAIN_QUOTES],
    special: [DIRECTIVE],
    modes: { directive: DIRECTIVE_MODE },
});
const ANNOTATION = { match: /@[A-Za-z_]\w*/, scope: "meta" };
export const java = codeGrammar({
    words: {
        keyword: "package import class interface enum record extends implements permits sealed public private protected static final " +
            "abstract native synchronized transient volatile strictfp default if else switch case for while do break continue return " +
            "yield try catch finally throw throws new instanceof this super assert var",
        type: "void boolean byte short char int long float double",
        constant: "null true false",
    },
    declares: { type: "class interface enum record extends implements new" },
    pascalTypes: true,
    quotes: [{ open: '"""', tall: true }, ...PLAIN_QUOTES],
    special: [ANNOTATION],
});
export const csharp = codeGrammar({
    words: {
        keyword: "using namespace class struct record interface enum delegate event public private protected internal static readonly const " +
            "sealed abstract virtual override partial extern unsafe async await new this base if else switch case default when for " +
            "foreach in while do break continue goto return yield try catch finally throw lock fixed checked unchecked is as ref out " +
            "params typeof sizeof nameof operator implicit explicit get set init value required where var with not and or from select " +
            "join group orderby let",
        type: "void bool byte sbyte char short ushort int uint long ulong nint nuint float double decimal string object dynamic",
        constant: "null true false",
    },
    declares: { type: "class struct record interface enum new" },
    pascalTypes: true,
    quotes: [
        // In a verbatim string a doubled quote is a quote, and a backslash is itself.
        { open: '(?:@\\$?|\\$@)"', close: () => '"', inner: [{ match: /""/, scope: "constant" }], tall: true },
        { open: '\\$"', close: () => '"', inner: [ESCAPED, { match: /\{\{|\}\}/ }, { match: /\{[^{}"]*\}/, scope: "variable" }] },
        ...PLAIN_QUOTES,
    ],
    special: [DIRECTIVE],
    modes: { directive: DIRECTIVE_MODE },
});
const PHP_VARIABLE = { match: /\$\w+/, scope: "variable" };
export const php = codeGrammar({
    caseless: true,
    words: {
        keyword: "namespace use function fn class interface trait enum extends implements abstract final public private protected static " +
            "readonly const var new clone if else elseif switch case default match for foreach as while do break continue return yield " +
            "try catch finally throw echo print include include_once require require_once global isset unset empty list array " +
            "instanceof insteadof and or xor goto declare",
        type: "void int float string bool mixed never object iterable callable",
        constant: "null true false",
        variable: "self parent",
    },
    declares: { function: "function", type: "class interface trait enum extends implements new" },
    pascalTypes: true,
    quotes: [
        { open: '"', inner: [ESCAPED, { match: /\{\$[^{}"]*\}/, scope: "variable" }, PHP_VARIABLE], tall: true },
        { open: "'", tall: true },
    ],
    special: [
        { match: /<\?(?:php|=)?|\?>|#\[[^\]]*\]?/, scope: "meta" },
        { match: /#.*/, scope: "comment" },
        PHP_VARIABLE,
    ],
});
const RUBY_HOLE = { match: /#\{/, scope: "keyword", enter: "hole" };
function rubyGrammar() {
    const { root, ...modes } = codeGrammar({
        name: "[A-Za-z_]\\w*[?!]?",
        words: {
            keyword: "def class module end if elsif else unless case when then while until for in do begin rescue ensure retry raise return " +
                "yield break next redo super alias undef and or not defined? require require_relative include extend prepend attr_reader " +
                "attr_writer attr_accessor private protected public",
            constant: "nil true false",
            variable: "self",
        },
        declares: { function: "def", type: "class module" },
        pascalTypes: true,
        lineComment: "#",
        blockComment: false,
        quotes: [{ open: '"', inner: [ESCAPED, RUBY_HOLE], tall: true }, { open: "'", tall: true }],
        special: [
            { match: /^=begin\b.*/, scope: "comment", enter: "manual" },
            { match: /<<[~-]?(?:"\w+"|'\w+'|[A-Z]\w*)/, scope: "string", enter: "opening", note: (text) => text.replace(/^<<[~-]?/, "") },
            { match: /::/ },
            { match: /:(?:"[^"]*"|[A-Za-z_]\w*[?!]?)|[A-Za-z_]\w*:(?!:)/, scope: "constant" },
            { match: /(?:@@?|\$)[A-Za-z_]\w*/, scope: "variable" },
            { match: /\/(?!\s)(?:\\.|[^\\/])+\/[a-z]*/, scope: "string", when: (place) => /^(?:|[(,=~|&{]|if|unless|when|and|or)$/.test(previous(place)) },
        ],
    });
    return {
        root,
        ...modes,
        ...holeModes(root.rules),
        manual: { rules: [{ match: /^=end\b.*/, scope: "comment", leave: true }], plain: "comment" },
        // The rest of the line with `<<~SQL` is still code; the text starts on the next one.
        opening: { rules: root.rules, then: "heredoc" },
        heredoc: {
            rules: (word) => {
                const name = word.replace(/["']/g, "");
                const end = { match: new RegExp(`^\\s*${exactly(name)}$`), scope: "string", leave: true };
                return word.startsWith("'") ? [end] : [end, ESCAPED, RUBY_HOLE];
            },
            plain: "string",
        },
    };
}
export const ruby = rubyGrammar();
