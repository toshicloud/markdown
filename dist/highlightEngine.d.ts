/**
 * Highlights code one line at a time. Every line starts in the frame the line above ended in, so
 * a finished line is read once, however long the block grows, and a comment or string opened far
 * above still colours the line being written.
 *
 * A grammar is a set of modes. A mode's rules are searched as one expression; a rule may also ask
 * about the place it matched at (`when`), which keeps the expressions free of lookbehind.
 */
export type Scope = "comment" | "constant" | "deleted" | "emphasis" | "function" | "heading" | "inserted" | "keyword" | "link" | "meta" | "property" | "string" | "strong" | "tag" | "type" | "variable";
export interface Token {
    readonly text: string;
    readonly scope: Scope | undefined;
}
/** Where a rule matched. */
export interface Place {
    readonly line: string;
    readonly at: number;
    readonly end: number;
    /** What the current mode was entered with: a heredoc's word, a string's quote. */
    readonly note: string;
}
export interface Rule {
    /**
     * Has no flags and no back-references. It is tried from every character of a line, before `when`
     * is asked: one that belongs at the line's start says so with `^`.
     */
    readonly match: RegExp;
    readonly when?: (place: Place) => boolean;
    /** Absent, or giving nothing: the mode's own `plain`. */
    readonly scope?: Scope | ((text: string, place: Place) => Scope | undefined);
    /** The mode after the token: one on top of this one, one in its place, or the one below. */
    readonly enter?: string;
    readonly become?: string;
    readonly leave?: true;
    /** What the mode that is entered is told. */
    readonly note?: (text: string, place: Place) => string;
}
export interface Mode {
    readonly rules: readonly Rule[] | ((note: string) => readonly Rule[]);
    /** The scope of whatever no rule matches. */
    readonly plain?: Scope;
    /** The mode ends with its line, unless the line matches `carry`. */
    readonly oneLine?: true;
    readonly carry?: RegExp;
    /** The mode it turns into at the end of its line. */
    readonly then?: string;
    /** Whether a line lies outside the mode, which is then left before the line is read. */
    readonly outside?: (line: string, note: string) => boolean;
}
export interface Grammar {
    readonly root: Mode;
    readonly [mode: string]: Mode;
}
/** A stack of modes. Frames never change, so the end of any line can be kept and resumed. */
export interface LineState {
    readonly mode: string;
    readonly note: string;
    readonly below: LineState | undefined;
    readonly depth: number;
}
export interface HighlightedLine {
    readonly tokens: readonly Token[];
    readonly endState: LineState;
}
/** Longer lines are minified or data: they are drawn plain and leave the state alone. */
export declare const LONGEST_LINE = 4096;
export declare const START: LineState;
/** `line` comes without its line break; `state` is the `endState` of the line above. */
export declare function tokenizeLine(grammar: Grammar, line: string, state?: LineState): HighlightedLine;
