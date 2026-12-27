import { type HighlightedLine, type LineState, type Token } from "./highlightEngine.js";
/**
 * The language a fence's tag names. An empty or unknown tag, or half of one, has none: its code
 * is not highlighted.
 */
export declare function resolveSupportedLanguage(tag: string | undefined): string | undefined;
/** The tokens of one line and the state to give the next one; nothing for an unknown language. */
export declare function highlightLine(language: string, line: string, state?: LineState): HighlightedLine | undefined;
export type HighlightedCode = readonly (readonly Token[])[];
/**
 * The lines of one code block that grows at its end. A finished line is tokenized once and stays
 * the same array from then on, and each update costs its new lines and the unfinished one.
 */
export declare class CodeHighlighter {
    private readonly grammar;
    /** The finished lines, and the text they were read from. */
    private lines;
    private finished;
    private state;
    /** Lines tokenized so far: the work done, which tests hold to be linear in the code. */
    tokenized: number;
    constructor(language: string | undefined);
    /** The tokens of each line of `code`; nothing for a language without a grammar. */
    update(code: string): HighlightedCode | undefined;
    private read;
}
