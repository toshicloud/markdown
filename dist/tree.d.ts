/** Rows of a ` ```tree ` fence: guides, name and comment set apart so each is drawn in its own weight. */
export interface TreeRow {
    /** Indentation and box characters before the name, as written. */
    readonly guide: string;
    readonly name: string;
    readonly directory: boolean;
    /** Spaces that line this row's comment up with the others; empty without a comment. */
    readonly gap: string;
    readonly comment: string;
}
export declare function parseTree(source: string): readonly TreeRow[];
