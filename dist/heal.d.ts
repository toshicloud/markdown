/** The marker of the fence that is open after `line`, whatever quote or list item holds it. */
export declare function fenceAfter(open: string | undefined, line: string): string | undefined;
/** `text` (a run of whole top-level blocks), without a last line that is only syntax so far. */
export declare function holdBackTail(text: string): string;
