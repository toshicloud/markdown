import type { Inline, LinkRefs, Tail } from "./types.js";
/** Emphasis nests this deep; past it the delimiters are text, so walking the result stays shallow. */
export declare const MAX_INLINE_DEPTH = 32;
export declare function normalizeLabel(label: string): string;
/** What a link's address says once its escapes and entities are read. */
export declare function unescapeText(text: string): string;
/** `refs` is only called for text that may refer to a definition. */
export declare function parseInline(text: string, tail?: Tail, refs?: () => LinkRefs): readonly Inline[];
