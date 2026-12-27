import type { LinkRefs, MarkdownBlock } from "./types.js";
export interface PrefixFreezeResult {
    /** Blocks that no longer change, each the same object from one update to the next. */
    readonly committed: readonly MarkdownBlock[];
    /** The block still being written; `undefined` once the text is final. */
    readonly tail: MarkdownBlock | undefined;
}
export interface SplitResult extends PrefixFreezeResult {
    /** The committed blocks and the tail. */
    readonly blocks: readonly MarkdownBlock[];
    /** The document's link definitions: the same map until one is added or changed. */
    readonly refs: LinkRefs;
}
/**
 * Splits a text that grows at its end into blocks. Each update reads the new characters and the
 * last two blocks, never the reply above them; a fence still open costs only its new lines.
 */
export declare class MarkdownSplitter {
    private text;
    private streaming;
    private pieces;
    private fence;
    private definitions;
    private result;
    /** Characters read so far: the work done, which tests hold to be linear in the text. */
    scanned: number;
    update(source: string, streaming: boolean): SplitResult;
    /** The text ended inside a fence and still does: only its code grows. */
    private growFence;
    private split;
    private publish;
}
/**
 * One text split from scratch. Blocks of `previous` (an earlier call's `committed`) that read the
 * same are handed back as the same objects.
 */
export declare function splitStreamingMarkdown(source: string, streaming: boolean, previous?: readonly MarkdownBlock[]): PrefixFreezeResult;
