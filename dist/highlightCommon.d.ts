import type { Grammar, Mode, Place, Rule, Scope } from "./highlightEngine.js";
/** What the grammars are built from: questions about a place, vocabularies, and `codeGrammar`. */
/** An expression source that matches exactly `text`. */
export declare const exactly: (text: string) => string;
/** The word or the single mark before a place on its line; nothing at the line's start. */
export declare function previous({ line, at }: Place): string;
/** The first mark after a place that is not a space. */
export declare function upcoming({ line, end }: Place): string;
export declare const startsLine: (place: Place) => boolean;
export declare const afterSpace: ({ line, at }: Place) => boolean;
export type Vocabulary = Partial<Record<Scope, string>>;
type Lookup = (word: string) => Scope | undefined;
/** Looks words up in space-separated lists. */
export declare function vocabulary(lists: Vocabulary, caseless?: boolean): Lookup;
export declare const ESCAPED: Rule;
export declare const NUMBER: Rule;
/** A quoted text that never leaves its line; an unfinished one runs to the end of it. */
export declare const SHORT_STRING: RegExp;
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
export declare function quoteMode(name: string, quote: Quote): {
    readonly rule: Rule;
    readonly mode: Mode;
};
/** A comment that runs to `close`; one that nests counts its openers. */
export declare function commentMode(open: string, close: string, nests?: boolean): {
    readonly rule: Rule;
    readonly mode: Mode;
};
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
export declare const PLAIN_QUOTES: readonly Quote[];
/** A grammar for anything made of words, numbers, strings and comments. */
export declare function codeGrammar(language: Language): Grammar & {
    readonly root: {
        readonly rules: readonly Rule[];
    };
};
/**
 * Modes for code inside a string's braces (`${…}`, `#{…}`): `hole` ends at its own closing brace,
 * past any pair opened in it.
 */
export declare function holeModes(code: readonly Rule[], first?: readonly Rule[]): {
    readonly hole: Mode;
    readonly braces: Mode;
};
/** `grammar` with its modes renamed, to be part of another; its root becomes the mode `prefix`. */
export declare function embed(grammar: Grammar, prefix: string, first: readonly Rule[]): Readonly<Record<string, Mode>>;
export {};
