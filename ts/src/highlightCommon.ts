import type { Grammar, Mode, Place, Rule, Scope } from "./highlightEngine.js";

/** What the grammars are built from: questions about a place, vocabularies, and `codeGrammar`. */

/** An expression source that matches exactly `text`. */
export const exactly = (text: string): string => text.replace(/[^\w\s]/g, "\\$&");

const isWordCode = (code: number): boolean =>
  (code >= 97 && code <= 122) || (code >= 65 && code <= 90) || (code >= 48 && code <= 57) || code === 95 || code === 36;

/** The word or the single mark before a place on its line; nothing at the line's start. */
export function previous({ line, at }: Place): string {
  let end = at;
  while (end > 0 && line.charCodeAt(end - 1) <= 32) end -= 1;
  let start = end;
  while (start > 0 && isWordCode(line.charCodeAt(start - 1))) start -= 1;
  return line.slice(start === end ? Math.max(0, end - 1) : start, end);
}

/** The first mark after a place that is not a space. */
export function upcoming({ line, end }: Place): string {
  let at = end;
  while (at < line.length && line.charCodeAt(at) <= 32) at += 1;
  return line.charAt(at);
}

export const startsLine = (place: Place): boolean => previous(place) === "";
export const afterSpace = ({ line, at }: Place): boolean => at === 0 || line.charCodeAt(at - 1) <= 32;

export type Vocabulary = Partial<Record<Scope, string>>;
type Lookup = (word: string) => Scope | undefined;

/** Looks words up in space-separated lists. */
export function vocabulary(lists: Vocabulary, caseless = false): Lookup {
  const scopes = new Map<string, Scope>();
  let scope: keyof Vocabulary;
  for (scope in lists) {
    for (const word of (lists[scope] ?? "").split(" ")) scopes.set(word, scope);
  }
  return (word) => scopes.get(caseless ? word.toLowerCase() : word);
}

export const ESCAPED: Rule = { match: /\\.?/, scope: "constant" };
export const NUMBER: Rule = { match: /\d(?:[eEpP][+-]\d|\.(?=\d)|\w)*/, scope: "constant" };
/** A quoted text that never leaves its line; an unfinished one runs to the end of it. */
export const SHORT_STRING = /"(?:\\.|[^\\"])*"?|'(?:\\.|[^\\'])*'?/;

/** One way to write a string. */
export interface Quote {
  /** The expression source of what opens it. */
  readonly open: string;
  /** What closes it, given its opener; the opener itself when absent. */
  readonly close?: (opener: string) => string;
  readonly when?: (place: Place) => boolean;
  /** May go on over many lines. */
  readonly tall?: true;
  /** Rules for what is not plain text inside: escapes, unless said otherwise, and values. */
  readonly inner?: readonly Rule[];
}

/** The rule that opens a string, and the mode it is read in. */
export function quoteMode(name: string, quote: Quote): { readonly rule: Rule; readonly mode: Mode } {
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
export function commentMode(open: string, close: string, nests = false): { readonly rule: Rule; readonly mode: Mode } {
  const rule: Rule = { match: new RegExp(exactly(open)), scope: "comment", enter: "comment" };
  const end: Rule = { match: new RegExp(exactly(close)), scope: "comment", leave: true };
  return { rule, mode: { rules: nests ? [end, rule] : [end], plain: "comment" } };
}

export interface Language {
  readonly words: Vocabulary;
  readonly caseless?: true;
  /** The expression source of a name. */
  readonly name?: string;
  /** What a name is after a given word: `fn` makes it a function, `struct` a type. */
  readonly declares?: Vocabulary;
  /** Names in PascalCase are types. */
  readonly pascalTypes?: true;
  readonly lineComment?: string;
  readonly blockComment?: false | "nests";
  readonly quotes?: readonly Quote[];
  /** Tried before anything else. */
  readonly special?: readonly Rule[];
  readonly modes?: Readonly<Record<string, Mode>>;
}

/** Double and single quotes with escapes, as most languages have them. */
export const PLAIN_QUOTES: readonly Quote[] = [{ open: '"' }, { open: "'" }];

function nameScope(language: Language): (word: string, place: Place) => Scope | undefined {
  const known = vocabulary(language.words, language.caseless);
  const declared = vocabulary(language.declares ?? {}, language.caseless);
  return (word, place) => {
    const before = previous(place);
    const called = upcoming(place) === "(";
    // A member may be called like a keyword: `promise.catch(…)`, `node.type`.
    if (before === ".") return called ? "function" : undefined;
    const scope = known(word) ?? declared(before);
    if (scope !== undefined) return scope;
    if (called) return "function";
    return language.pascalTypes === true && /^[A-Z]\w*[a-z]/.test(word) ? "type" : undefined;
  };
}

/** A grammar for anything made of words, numbers, strings and comments. */
export function codeGrammar(language: Language): Grammar & { readonly root: { readonly rules: readonly Rule[] } } {
  const modes: Record<string, Mode> = { ...language.modes };
  const rules: Rule[] = [...(language.special ?? [])];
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
export function holeModes(code: readonly Rule[], first: readonly Rule[] = []): { readonly hole: Mode; readonly braces: Mode } {
  const inside = [{ match: /\{/, enter: "braces" }, ...code];
  return {
    hole: { rules: [...first, { match: /\}/, scope: "keyword", leave: true }, ...inside] },
    braces: { rules: [{ match: /\}/, leave: true }, ...inside] },
  };
}

/** `grammar` with its modes renamed, to be part of another; its root becomes the mode `prefix`. */
export function embed(grammar: Grammar, prefix: string, first: readonly Rule[]): Readonly<Record<string, Mode>> {
  const rename = (mode: string): string => (mode === "root" ? prefix : `${prefix}.${mode}`);
  const move = (rule: Rule): Rule => ({
    ...rule,
    ...(rule.enter === undefined ? {} : { enter: rename(rule.enter) }),
    ...(rule.become === undefined ? {} : { become: rename(rule.become) }),
  });
  return Object.fromEntries(
    Object.entries(grammar).map(([name, mode]) => {
      const { rules } = mode;
      const extra = name === "root" ? first : [];
      const moved = typeof rules === "function" ? (note: string) => rules(note).map(move) : [...extra, ...rules.map(move)];
      return [rename(name), { ...mode, rules: moved, ...(mode.then === undefined ? {} : { then: rename(mode.then) }) }];
    }),
  );
}
