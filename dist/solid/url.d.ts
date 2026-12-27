/**
 * The address to put in a link's `href`, or `null` when it must not be clickable. Only `http:`,
 * `https:`, `mailto:` and relative addresses pass.
 */
export declare function sanitizeUrl(url: string): string | null;
