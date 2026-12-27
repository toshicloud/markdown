import { afterSpace, codeGrammar, commentMode, ESCAPED, exactly, previous, quoteMode, SHORT_STRING, startsLine, upcoming, vocabulary, } from "./highlightCommon.js";
/** Shells, configuration, data and SQL. */
const SHELL_WORDS = vocabulary({
    keyword: "if then elif else fi for in do done while until case esac select function return break continue exit export local readonly " +
        "declare typeset set unset shift trap source eval exec time",
    constant: "true false",
});
/** Words the next word is a command after; the capitals are Dockerfile instructions. */
const COMMAND_LEADERS = new Set("if then elif else do while until time exec eval sudo env xargs nohup RUN CMD ENTRYPOINT SHELL".split(" "));
/** Whether a word is a command's name: first on its line, or after an operator, a prompt or a leader. */
function isCommand({ line, at }) {
    let before = line.slice(0, at).trimEnd();
    for (;;) {
        const word = before.slice(Math.max(before.lastIndexOf(" "), before.lastIndexOf("\t")) + 1);
        if (word === "" || /[|&;(`!{]$/.test(word) || /^\S*[$%#❯]$/.test(word))
            return true;
        // `NAME=value` and `--mount=…` stand before a command without being it.
        if (!/^(?:--[\w-]+|[A-Za-z_]\w*)=/.test(word))
            return COMMAND_LEADERS.has(word) || /^[^\s(]+\)$/.test(before.trimStart());
        before = before.slice(0, -word.length).trimEnd();
    }
}
const SHELL_VARIABLE = { match: /\$(?:\{[^{}]*\}|\w+|[@*#?$!-])/, scope: "variable" };
const SHELL_VALUES = [
    { match: /\$\(/, scope: "keyword", enter: "substitution" },
    { match: /`/, scope: "keyword", enter: "backticks" },
    SHELL_VARIABLE,
];
const shellDouble = quoteMode("double", { open: '"', inner: [ESCAPED, ...SHELL_VALUES], tall: true });
const shellSingle = quoteMode("single", { open: "'", inner: [], tall: true });
const shellEscaped = quoteMode("escaped", { open: "\\$'", close: () => "'", tall: true });
const shellRules = [
    { match: /#.*/, scope: "comment", when: (place) => afterSpace(place) || /[;&|()]/.test(place.line.charAt(place.at - 1)) },
    { match: /\\./ },
    { match: /<<</ },
    {
        match: /<<-?\s*\\?(?:"\w+"|'\w+'|[A-Za-z_]\w*)/,
        scope: "string",
        enter: "opening",
        note: (text) => text.replace(/\W/g, ""),
    },
    shellEscaped.rule,
    shellDouble.rule,
    shellSingle.rule,
    ...SHELL_VALUES,
    { match: /\(/, enter: "parens" },
    { match: /--?[A-Za-z][\w-]*/, scope: "property", when: afterSpace },
    { match: /[A-Za-z_]\w*(?=\+?=)/, scope: "variable", when: afterSpace },
    {
        match: /[\w.~/][\w.~/:@%+-]*/,
        scope: (word, place) => {
            if (/^\d+(?:\.\d+)*$/.test(word))
                return afterSpace(place) ? "constant" : undefined;
            // A case's pattern (`linux)`), then a function's name (`build()`).
            const next = place.line.charAt(place.end);
            if (next === ")" && startsLine(place))
                return undefined;
            if (previous(place) === "function" || /^\(\s*\)/.test(place.line.slice(place.end, place.end + 8)))
                return "function";
            return SHELL_WORDS(word) ?? (isCommand(place) ? "function" : undefined);
        },
    },
];
const shellModes = {
    double: shellDouble.mode,
    single: shellSingle.mode,
    escaped: shellEscaped.mode,
    substitution: { rules: [{ match: /\)/, scope: "keyword", leave: true }, ...shellRules] },
    parens: { rules: [{ match: /\)/, leave: true }, ...shellRules] },
    backticks: { rules: [{ match: /`/, scope: "keyword", leave: true }, ...shellRules] },
    // The rest of the line with `<<EOF` is still code; the text starts on the next one.
    opening: { rules: shellRules, then: "heredoc" },
    heredoc: {
        rules: (word) => [
            { match: new RegExp(`^\\s*${exactly(word)}$`), scope: "string", leave: true },
            SHELL_VARIABLE,
        ],
        plain: "string",
    },
};
export const shell = { root: { rules: shellRules }, ...shellModes };
/** A terminal session: a line with a prompt is a command, any other is output. */
export const shellSession = {
    root: {
        rules: [
            {
                match: /^(?:\([^()\s]+\) )?(?:[\w.-]+@[^\s$#%❯]+|[\w./~-]*)[$#%❯](?= )/,
                scope: "meta",
                enter: "command",
            },
        ],
    },
    command: { rules: shellRules, oneLine: true, carry: /\\$/ },
    ...shellModes,
};
const cComment = commentMode("/*", "*/");
export const json = {
    root: {
        rules: [
            { match: /"(?:\\.|[^\\"])*"?/, scope: (_text, place) => (upcoming(place) === ":" ? "property" : "string") },
            { match: /-?\d[\w.+-]*|true|false|null/, scope: "constant" },
            { match: /\/\/.*/, scope: "comment" },
            cComment.rule,
        ],
    },
    comment: cComment.mode,
};
const HASH_COMMENT = { match: /#.*/, scope: "comment", when: afterSpace };
const YAML_CONSTANT = /^(?:~|null|true|false|yes|no|on|off|[-+]?[\d.][\d._]*(?:e[-+]?\d+)?|0[xo][\da-f]+|\d{4}-\d\d-\d\d.*)$/i;
/** How deep the key or dash of a line stands; text deeper than that is its block. */
function yamlIndent(_text, place) {
    const lead = previous(place) === ":" ? /^(?:\s|-(?=\s))*/ : /^\s*/;
    return String(lead.exec(place.line)?.[0].length ?? 0);
}
export const yaml = {
    root: {
        rules: [
            HASH_COMMENT,
            { match: /^(?:---|\.\.\.|%[A-Z]+)(?=\s|$)/, scope: "meta" },
            { match: /-(?=\s|$)/ },
            {
                match: /(?:"(?:\\.|[^\\"])*"|'[^']*'|[\w$./<@](?:[^\s:#{}[\],]|:(?=\S)|[ \t]+(?=[^\s:#]))*)(?=\s*:(?:\s|$))/,
                scope: "property",
                when: (place) => /^[-?{,[]?$/.test(previous(place)),
            },
            {
                match: /[|>][-+\d]*(?=\s*(?:#.*)?$)/,
                scope: "keyword",
                enter: "text",
                note: yamlIndent,
                when: (place) => /^[-:]?$/.test(previous(place)),
            },
            { match: SHORT_STRING, scope: "string" },
            { match: /[&*!][\w!./:-]*/, scope: "type" },
            {
                match: /[^\s#,:[\]{}&*!|>'"%@`](?:[^\s#,:[\]{}]|:(?=\S)|[ \t]+(?=[^\s#])|(?!\s)#)*/,
                scope: (text) => (YAML_CONSTANT.test(text) ? "constant" : "string"),
            },
        ],
    },
    text: {
        rules: [],
        plain: "string",
        outside: (line, indent) => line.trim().length > 0 && line.search(/\S/) <= Number(indent),
    },
};
const tomlBasic = quoteMode("basic", { open: '"""', tall: true });
const tomlLiteral = quoteMode("literal", { open: "'''", inner: [], tall: true });
const SECTION = { match: /^\s*\[.*\]/, scope: "heading" };
/** A TOML key: it has its `=` ahead, or more of a dotted key. */
const isTomlKey = (place) => upcoming(place) === "=" || (upcoming(place) === "." && /^[.{,]?$/.test(previous(place)));
export const toml = {
    root: {
        rules: [
            { match: /#.*/, scope: "comment" },
            SECTION,
            tomlBasic.rule,
            tomlLiteral.rule,
            { match: SHORT_STRING, scope: (_text, place) => (isTomlKey(place) ? "property" : "string") },
            {
                match: /[A-Za-z_][\w-]*|[+-]?\d[\w:.+-]*/,
                scope: (text, place) => {
                    if (isTomlKey(place))
                        return "property";
                    return /^(?:[+-]?\d|(?:true|false|inf|nan)$)/.test(text) ? "constant" : undefined;
                },
            },
        ],
    },
    basic: tomlBasic.mode,
    literal: tomlLiteral.mode,
};
export const ini = {
    root: {
        rules: [
            { match: /[;#].*/, scope: "comment", when: afterSpace },
            SECTION,
            { match: /^\s*export(?=\s)/, scope: "keyword" },
            { match: /[\w.][\w.\s-]*(?=[=:])/, scope: "property", when: (place) => /^(?:|export)$/.test(previous(place)) },
            { match: SHORT_STRING, scope: "string" },
            SHELL_VARIABLE,
            { match: /[\w./-]+/, scope: (text) => (/^(?:-?\d+(?:\.\d+)?|true|false|yes|no|on|off)$/i.test(text) ? "constant" : undefined) },
        ],
    },
};
const DOCKER_WORDS = vocabulary({ keyword: "from arg env label copy add workdir user expose volume healthcheck onbuild stopsignal maintainer" }, true);
export const dockerfile = {
    root: {
        rules: [
            { match: /^\s*#.*/, scope: "comment" },
            {
                match: /^\s*[A-Za-z]+/,
                scope: "keyword",
                enter: "run",
                when: ({ line, end }) => /^\s*(?:run|cmd|entrypoint|shell)$/i.test(line.slice(0, end)),
            },
            { match: SHORT_STRING, scope: "string" },
            SHELL_VARIABLE,
            { match: /--[a-z][\w-]*/, scope: "property", when: afterSpace },
            {
                match: /[\w./:@-]+/,
                scope: (word, place) => {
                    if (startsLine(place))
                        return DOCKER_WORDS(word);
                    if (/^as$/i.test(word) && /^\s*from\s/i.test(place.line))
                        return "keyword";
                    return /^\d+(?:\.\d+)*$/.test(word) ? "constant" : undefined;
                },
            },
        ],
    },
    ...shellModes,
    // `RUN` is followed by shell, over as many lines as end in a backslash.
    run: { rules: shellRules, oneLine: true, carry: /\\\s*$/ },
};
export const sql = codeGrammar({
    caseless: true,
    lineComment: "--",
    words: {
        keyword: "select distinct from where and or not in is like ilike between exists case when then else end as join inner left right full " +
            "outer cross lateral on using group by having order asc desc nulls first last limit offset fetch union intersect except all " +
            "with recursive insert into values update set delete returning conflict do nothing merge create alter drop truncate rename " +
            "table view materialized index unique primary foreign key references constraint check default collate cascade restrict add " +
            "column if replace temporary temp database schema extension sequence trigger function procedure returns language declare " +
            "begin commit rollback savepoint transaction grant revoke to for each row rows over partition window range unbounded " +
            "preceding following current filter within explain analyze vacuum pragma cast interval without generated always identity",
        type: "int integer bigint smallint tinyint serial bigserial decimal numeric real float double boolean bool char varchar nvarchar " +
            "text blob bytea binary varbinary bit date time timestamp timestamptz datetime uuid json jsonb xml money",
        constant: "null true false",
    },
    // `INSERT INTO users (…)` names a table; it does not call one.
    declares: { type: "table into" },
    quotes: [{ open: "'", inner: [{ match: /''/ }], tall: true }],
    special: [
        { match: /"[^"]*"?|`[^`]*`?/, scope: "property" },
        { match: /[$:@]\w+|\?/, scope: "variable" },
        { match: /::/ },
    ],
});
