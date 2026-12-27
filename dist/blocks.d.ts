import { type MarkdownBlock, type Tail } from "./types.js";
export type BlockKind = MarkdownBlock["kind"] | "definition";
type ScanKind = Exclude<BlockKind, "alert"> | "setext" | "indented";
export interface Extent {
    readonly kind: ScanKind;
    /** The line after the block's last. */
    readonly end: number;
}
export interface BuildContext {
    /** Link definitions found while building, in document order. */
    readonly definitions: (readonly [label: string, href: string])[];
}
/** The block that starts at line `i`, which is not blank. */
export declare function scanBlock(lines: readonly string[], i: number): Extent;
/** A block keeps its id while it grows: it is named after its kind and the line it starts on. */
export declare function blockId(kind: ScanKind, line: number): string;
/** The block `scanBlock` found on `lines`; nothing for link definitions, which only fill `context`. */
export declare function buildBlock(kind: ScanKind, lines: readonly string[], id: string, tail: Tail, depth: number, context: BuildContext): MarkdownBlock | undefined;
export {};
