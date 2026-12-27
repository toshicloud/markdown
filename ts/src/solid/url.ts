/** Controls, soft hyphens, zero-width and bidirectional marks: none belongs in an address, and some hide its scheme. */
const INVISIBLE_RE = /[\u0000-\u001f\u007f-\u009f\u00ad\u061c\u200b-\u200f\u2028-\u202e\u2060-\u206f\ufeff]/g;
const SCHEME_RE = /^[a-z][a-z0-9+.-]*:/i;
const SAFE_SCHEMES: ReadonlySet<string> = new Set(["http:", "https:", "mailto:"]);

/**
 * The address to put in a link's `href`, or `null` when it must not be clickable. Only `http:`,
 * `https:`, `mailto:` and relative addresses pass.
 */
export function sanitizeUrl(url: string): string | null {
  const cleaned = url.replace(INVISIBLE_RE, "").trim();
  if (cleaned.length === 0) return null;
  const scheme = SCHEME_RE.exec(cleaned)?.[0].toLowerCase();
  if (scheme === undefined) return cleaned;
  return SAFE_SCHEMES.has(scheme) && URL.canParse(cleaned) ? new URL(cleaned).href : null;
}
