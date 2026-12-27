/** The named character references that show up in chat answers; any other name stays as written. */
const NAMED = {
    amp: "&",
    lt: "<",
    gt: ">",
    quot: '"',
    apos: "'",
    nbsp: "\u00a0",
    copy: "©",
    reg: "®",
    trade: "™",
    hellip: "…",
    mdash: "—",
    ndash: "–",
    lsquo: "‘",
    rsquo: "’",
    ldquo: "“",
    rdquo: "”",
    laquo: "«",
    raquo: "»",
    bull: "•",
    middot: "·",
    deg: "°",
    plusmn: "±",
    times: "×",
    divide: "÷",
    micro: "µ",
    para: "¶",
    euro: "€",
    pound: "£",
    yen: "¥",
    cent: "¢",
    frac12: "½",
    larr: "←",
    uarr: "↑",
    rarr: "→",
    darr: "↓",
    harr: "↔",
    rArr: "⇒",
    hArr: "⇔",
    le: "≤",
    ge: "≥",
    ne: "≠",
    asymp: "≈",
    infin: "∞",
    sum: "∑",
    radic: "√",
    check: "✓",
    cross: "✗",
    lbrace: "{",
    rbrace: "}",
    lbrack: "[",
    rbrack: "]",
    lpar: "(",
    rpar: ")",
    ast: "*",
    lowbar: "_",
    grave: "`",
    vert: "|",
    bsol: "\\",
    num: "#",
};
const ENTITY_RE = /&(?:#(\d{1,7})|#[xX]([\da-fA-F]{1,6})|([A-Za-z]\w{1,30}));/y;
/** The reference that starts at `at`, decoded, and where it ends. */
export function readEntity(text, at) {
    ENTITY_RE.lastIndex = at;
    const match = ENTITY_RE.exec(text);
    if (match === null)
        return undefined;
    const [, decimal, hex, name] = match;
    let decoded;
    if (name !== undefined) {
        decoded = Object.hasOwn(NAMED, name) ? NAMED[name] : undefined;
    }
    else {
        const code = decimal !== undefined ? Number.parseInt(decimal, 10) : Number.parseInt(hex ?? "0", 16);
        const valid = code > 0 && code <= 0x10ffff && !(code >= 0xd800 && code <= 0xdfff);
        decoded = valid ? String.fromCodePoint(code) : "\ufffd";
    }
    return decoded === undefined ? undefined : { text: decoded, end: ENTITY_RE.lastIndex };
}
