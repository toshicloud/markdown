import type { JSX } from "@solidjs/web";
export { sanitizeUrl } from "./url.js";
export interface MarkdownViewProps {
    readonly text: string;
    /** More text may follow: unfinished syntax at the end is completed or held back. */
    readonly streaming?: boolean | undefined;
    /**
     * The address to link to for one written in the text, or `null` to show the link's text alone.
     * Replaces the default, `sanitizeUrl`, so it decides alone which schemes are safe.
     */
    readonly sanitizeUrl?: ((url: string) => string | null) | undefined;
    /** What every class name starts with, `toshi` by default; the package's stylesheet styles only that one. */
    readonly classPrefix?: string | undefined;
}
/**
 * GitHub-flavoured Markdown for text that may still be streaming. Finished blocks keep their
 * objects and their DOM; only the last one is parsed again, with its open ends healed. Raw HTML
 * is text and images are never fetched.
 */
export declare function MarkdownView(props: MarkdownViewProps): JSX.Element;
